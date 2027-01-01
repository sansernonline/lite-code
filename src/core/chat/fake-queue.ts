/** The queue of the fake core: as src-tauri/src/store/queue.rs, which its own tests cover. */
import type { NewQueued, PauseReason, QueueItem } from "./queue";

type Args = any; // eslint-disable-line @typescript-eslint/no-explicit-any
type Kept = Omit<QueueItem, "status"> & { status: string; turnId?: string };
type Turns = {
  titleOf: (chat: string) => string | undefined;
  turnsOf: (chat: string) => { status: string }[];
  statusOf: (turnId: string) => string | undefined;
  begin: (turn: { conversationId: string; contentJson: string; mode: string }) => { turnId: string; messageId: string };
};

export function fakeQueue(core: Turns) {
  const queues: Record<string, { items: Kept[]; reason: PauseReason | null }> = {};
  let made = 0;
  const of = (chat: string) => (queues[chat] ??= { items: [], reason: null });
  const waiting = (chat: string) => of(chat).items.filter((i) => i.status === "queued" || i.status === "sending");
  const hold = (chat: string, reason: PauseReason, isForced = false) => {
    if (waiting(chat).some((i) => i.status === "queued") && (isForced || !of(chat).reason)) of(chat).reason = reason;
  };
  /** What the trigger on a turn's end does. */
  const settle = (chat: string) => {
    for (const item of waiting(chat).filter((i) => i.status === "sending")) {
      const status = core.statusOf(item.turnId!);
      if (status === "running") continue;
      item.status = "done";
      if (status !== "done") hold(chat, "turn_failed");
    }
  };
  const find = (itemId: string) => {
    for (const chat of Object.keys(queues)) {
      settle(chat);
      const item = of(chat).items.find((i) => i.itemId === itemId);
      if (item?.status === "sending") throw "queue_item_locked";
      if (item?.status === "queued") return { chat, item };
    }
    throw "invalid_record";
  };
  const textOf = (text: string) => {
    if (!text.trim()) throw "invalid_record";
    return text.trim();
  };

  const handlers: Record<string, (args: Args) => unknown> = {
    queue_list: ({ conversationId }) => {
      settle(conversationId);
      const { reason } = of(conversationId);
      return structuredClone({ items: waiting(conversationId), paused: !!reason, pauseReason: reason });
    },
    queue_counts: () =>
      Object.keys(queues).flatMap((conversationId) => {
        settle(conversationId);
        const count = waiting(conversationId).filter((i) => i.status === "queued").length;
        const paused = !!of(conversationId).reason;
        return count ? [{ conversationId, title: core.titleOf(conversationId), waiting: count, paused }] : [];
      }),
    queue_add: ({ item }) => {
      const { conversationId: chat, text, ...terms } = item as NewQueued & { conversationId: string };
      const words = textOf(text);
      if (waiting(chat).length >= 20) throw "queue_full";
      const itemId = `queued-${++made}`;
      of(chat).items.push({ ...terms, itemId, text: words, cautionLevel: "balanced", status: "queued", revision: 1 });
      const last = core.turnsOf(chat).at(-1)?.status;
      if (last && last !== "running" && last !== "done") hold(chat, "turn_failed");
      return itemId;
    },
    queue_update: ({ itemId, text }) => {
      const { item } = find(itemId);
      Object.assign(item, { text: textOf(text), revision: item.revision + 1 });
    },
    queue_remove: ({ itemId }) => {
      const { chat, item } = find(itemId);
      item.status = "cancelled";
      if (!waiting(chat).some((i) => i.status === "queued")) of(chat).reason = null;
    },
    queue_reorder: ({ conversationId, itemIds }) => {
      const items = of(conversationId).items;
      if (items.some((i) => i.status === "sending" && itemIds.includes(i.itemId))) throw "queue_item_locked";
      const ordered = (itemIds as string[]).map((id) => items.find((i) => i.itemId === id)!);
      of(conversationId).items = [...items.filter((i) => !ordered.includes(i)), ...ordered];
    },
    queue_pause: ({ conversationId, reason }) =>
      void hold(conversationId, reason, reason === "user" || reason === "user_stopped"),
    queue_resume: ({ conversationId }) => void (of(conversationId).reason = null),
    queue_send: ({ itemId }) => {
      const { chat, item } = find(itemId);
      const isBusy = core.turnsOf(chat).some((t) => t.status === "running");
      if (of(chat).reason || isBusy || waiting(chat)[0] !== item) throw "queue_held";
      const contentJson = JSON.stringify([{ type: "text", text: item.text }]);
      const started = core.begin({ conversationId: chat, contentJson, mode: item.mode });
      Object.assign(item, { status: "sending", turnId: started.turnId });
      return { ...started, text: item.text };
    },
  };

  const holdAll = () => Object.keys(queues).forEach((chat) => hold(chat, "emergency_stop", true));
  return { handlers, holdAll, queues };
}
