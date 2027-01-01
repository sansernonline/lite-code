/** The queue of each chat, and sending the next item once a turn has ended well. */
import {
  tauriQueue,
  type NewQueued,
  type PauseReason,
  type Queue,
  type QueueCount,
  type QueueItem,
} from "../../../core/chat/queue";
import type { ModelChoice } from "../../../core/chat/models";
import type { ChatRoute } from "../../../core/chat/turn";
import type { Invoke } from "../../../core/secrets";
import { createStore } from "../../store";

const ADD_REFUSED: Record<string, string> = {
  queue_full: "คิวเต็ม (สูงสุด 20 รายการ) — รอให้ส่งไปบ้าง หรือลบรายการที่ไม่ใช้ก่อน ข้อความยังอยู่ในช่องพิมพ์",
  queue_text_too_long: "ข้อความยาวเกิน 100,000 ตัวอักษร จึงยังไม่เข้าคิว ข้อความยังอยู่ในช่องพิมพ์",
};
const NOT_ADDED = "เข้าคิวไม่สำเร็จ ข้อความยังอยู่ในช่องพิมพ์ — ลองอีกครั้ง";
const NOT_CHANGED: Record<string, string> = {
  queue_text_too_long: "ข้อความยาวเกิน 100,000 ตัวอักษร จึงยังไม่ได้แก้",
  queue_item_locked: "รายการนี้กำลังส่ง แก้ ลบ หรือย้ายไม่ได้",
};
const CHANGE_FAILED = "ทำกับคิวไม่สำเร็จ — ลองอีกครั้ง";

export interface QueueDeps {
  choiceOf: (modelChoiceId: string) => ModelChoice | undefined;
  /** Resolves when another chat has opened its turn; none while no other is doing so. */
  otherStart: (chatId: string) => Promise<void> | undefined;
  /** "ส่งดิบ" is pressed for the words in the box. */
  isRaw: (chatId: string) => boolean;
  usedRaw: (chatId: string) => void;
  /** The chat is answering, opening or summing up, or nothing may be sent at all. */
  isBusy: (chatId: string) => boolean;
  /** Why the chat may not go to this model; the chat is told too. */
  refusalOf: (chatId: string, route: ChatRoute) => Promise<string | null>;
  needsSummary: (chatId: string, text: string, route: ChatRoute) => boolean;
  send: (chatId: string, item: QueueItem, route: ChatRoute, summarizer?: ChatRoute) => Promise<void>;
  onError: (error: unknown) => void;
}

export function createQueueStore(invoke: Invoke, deps: QueueDeps) {
  const core = tauriQueue(invoke);
  /**
   * `going`: the next item is on its way, so no hold is to be shown. `counts`: of every chat with
   * waiting items, opened or not; the chat header and the jobs page both read it. `countsLoad`:
   * until it is `ready`, a chat missing from `counts` may still have a queue. `titles`: as core read
   * them, kept once the queue is empty, for the chats older than the list.
   */
  const store = createStore<{
    byChat: Record<string, Queue | undefined>;
    going: Record<string, boolean>;
    counts: Record<string, QueueCount>;
    countsLoad: "loading" | "ready" | "failed";
    titles: Record<string, string>;
  }>({ byChat: {}, going: {}, counts: {}, countsLoad: "loading", titles: {} });
  /** Chats whose next item is being looked at, with the model the user agreed may sum up: two looks must not both send it. */
  const looking = new Map<string, ChatRoute | undefined>();
  const adding = new Set<string>();
  const setGoing = (chatId: string, isGoing: boolean) =>
    store.set((s) => ({ going: { ...s.going, [chatId]: isGoing } }));

  function keep(chatId: string, queue: Queue) {
    const waiting = queue.items.filter((i) => i.status === "queued").length;
    store.set((s) => {
      // Written in place: a key taken out and put back would move the chat to the end.
      const counts = { ...s.counts };
      if (waiting) counts[chatId] = { ...counts[chatId], waiting, paused: queue.paused };
      else delete counts[chatId];
      return { byChat: { ...s.byChat, [chatId]: queue }, counts };
    });
  }

  async function loadCounts() {
    const before = store.get().byChat;
    try {
      const found = (await core.counts()) ?? [];
      store.set((s) => {
        const counts: Record<string, QueueCount> = Object.fromEntries(
          found.map(({ conversationId, ...count }) => [conversationId, count]),
        );
        // A queue read while this was on its way is the newer one.
        for (const [chatId, queue] of Object.entries(s.byChat)) {
          if (queue === before[chatId]) continue;
          if (s.counts[chatId]) counts[chatId] = { ...counts[chatId], ...s.counts[chatId] };
          else delete counts[chatId];
        }
        const named = found.flatMap((c) => (c.title ? [[c.conversationId, c.title]] : []));
        return { counts, countsLoad: "ready", titles: { ...s.titles, ...Object.fromEntries(named) } };
      });
    } catch (error) {
      deps.onError(error);
      store.set({ countsLoad: "failed" });
    }
  }

  async function load(chatId: string) {
    try {
      const queue = await core.list(chatId);
      if (queue) keep(chatId, queue);
      return queue;
    } catch (error) {
      deps.onError(error);
      return null;
    }
  }

  /** Runs a change and reads the queue again; the reason in plain words when it was refused. */
  async function changing(chatId: string, change: () => Promise<void>, refused = NOT_CHANGED, other = CHANGE_FAILED) {
    try {
      await change();
      return null;
    } catch (error) {
      deps.onError(error);
      return refused[String(error)] ?? other;
    } finally {
      await load(chatId);
    }
  }

  async function pause(chatId: string, reason: PauseReason) {
    const refused = await changing(chatId, () => core.pause(chatId, reason));
    setGoing(chatId, false);
    return refused;
  }

  /** Why the first item may not go now; `null` when it may. */
  async function holdFor(chatId: string, item: QueueItem, summarizer?: ChatRoute) {
    const route = deps.choiceOf(item.modelChoiceId)?.route;
    // A model that ran here and now answers from a server is not the same terms.
    const isMoved = item.isLocal && route?.dataRoute !== "on_device";
    if (!route || isMoved || (await deps.refusalOf(chatId, route))) return { reason: "route_unavailable" as const };
    if (!summarizer && deps.needsSummary(chatId, item.text, route)) return { reason: "needs_compaction" as const };
    return { reason: null, route };
  }

  /** The first item once it may go, and the send of it; `null` when none goes now. */
  async function dispatch(chatId: string) {
    let checked: { head: QueueItem; route: ChatRoute } | undefined;
    for (;;) {
      const queue = await load(chatId);
      const head = queue?.items[0];
      if (!head || queue!.paused || head.status !== "queued") return null;
      const other = deps.otherStart(chatId);
      if (other) {
        await other;
        continue;
      }
      if (deps.isBusy(chatId)) return null;
      const summarizer = looking.get(chatId);
      // Something may have changed while the model was being asked about: look again before it goes.
      if (checked?.head.itemId === head.itemId && checked.head.revision === head.revision)
        return { head, sending: deps.send(chatId, head, checked.route, summarizer) };
      const { reason, route } = await holdFor(chatId, head, summarizer);
      if (reason) {
        await pause(chatId, reason);
        return null;
      }
      checked = { head, route };
    }
  }

  /** Sends the first item of a queue that is not held. Called only after an event the user can see. */
  async function next(chatId: string, summarizer?: ChatRoute) {
    const isLooking = looking.has(chatId);
    if (!isLooking || summarizer) looking.set(chatId, summarizer);
    if (isLooking) return;
    setGoing(chatId, true);
    let sent: Awaited<ReturnType<typeof dispatch>>;
    try {
      sent = await dispatch(chatId);
    } finally {
      looking.delete(chatId);
      setGoing(chatId, false);
    }
    if (!sent) return;
    await sent.sending;
    const after = await load(chatId);
    const first = after?.items[0];
    if (first?.itemId === sent.head.itemId && first.status === "queued" && !after!.paused)
      await pause(chatId, "not_sent");
  }

  const itemsOf = (chatId: string) => store.get().byChat[chatId]?.items ?? [];

  return {
    store,
    send: core.send,
    load,
    loadCounts,
    next,
    pause,
    itemsOf,
    /** A turn has come back and the next item is about to be looked at. */
    expect: (chatId: string) => setGoing(chatId, true),
    /** `null` when it joined the queue; `undefined` for a second press while the first is on its way. */
    async add(chatId: string, item: Omit<NewQueued, "isRaw">) {
      if (adding.has(chatId)) return;
      adding.add(chatId);
      setGoing(chatId, true);
      // The raw press is this message's, and is used up once it is kept.
      const isRaw = deps.isRaw(chatId);
      const refused = await changing(chatId, () => core.add(chatId, { ...item, isRaw }), ADD_REFUSED, NOT_ADDED);
      adding.delete(chatId);
      if (refused) {
        setGoing(chatId, false);
        return refused;
      }
      deps.usedRaw(chatId);
      // The turn it waited for may be over already.
      void next(chatId);
      return null;
    },
    update: (chatId: string, { itemId, revision }: QueueItem, text: string) =>
      changing(chatId, () => core.update(itemId, text, revision)),
    remove: (chatId: string, itemId: string) => changing(chatId, () => core.remove(itemId)),
    /** Puts the item at `to`, counted among the items that wait. */
    move(chatId: string, itemId: string, to: number) {
      const ids = itemsOf(chatId).flatMap((i) => (i.status === "queued" ? [i.itemId] : []));
      const order = ids.filter((id) => id !== itemId);
      order.splice(Math.max(0, Math.min(to, order.length)), 0, itemId);
      return changing(chatId, () => core.reorder(chatId, order));
    },
    /** "ทำต่อคิว". */
    async resume(chatId: string, summarizer?: ChatRoute) {
      setGoing(chatId, true);
      const refused = await changing(chatId, () => core.resume(chatId));
      if (refused) setGoing(chatId, false);
      else void next(chatId, summarizer);
      return refused;
    },
    /** Core holds every queue on an emergency stop; an import replaces them. */
    reloadAll: () => Promise.all([loadCounts(), ...Object.keys(store.get().byChat).map(load)]),
    clear: () => store.set({ byChat: {}, going: {}, counts: {}, countsLoad: "loading", titles: {} }),
  };
}
export type QueueStore = ReturnType<typeof createQueueStore>;
