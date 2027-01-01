import { describe, expect, it, vi } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import type { NewQueued } from "../../../core/chat/queue";
import { runsHere } from "../../../core/providers/connections/test-helpers";
import { storedConnection } from "../../../core/providers/connections/stored";
import { appLog } from "../../app-log";
import { createChats } from "../live/chat-store";
import { createQueueStore } from "./queue-store";

const summary = {
  id: "conn-1",
  name: "Ollama",
  dialect: "openai_compat" as const,
  baseUrl: "http://localhost:11434/v1",
  presetId: "ollama",
  dataRoute: "on_device" as const,
  status: "ready" as const,
  hasSecret: false,
  secretHint: null,
};
type Terms = Omit<NewQueued, "isRaw">;
const CHAT = "chat-1";
const LATER = 1000;

function setup(wrap: (fake: ReturnType<typeof fakeCore>) => void = () => {}) {
  const fake = fakeCore();
  wrap(fake);
  const listed = [...runsHere("llama3"), ...runsHere("qwen")];
  let choices = modelChoices([storedConnection(summary, [])], { "conn-1": listed });
  const choiceOf = (id: string) => choices.find((c) => c.id === id);
  const chats = createChats(fake.core, undefined, undefined, choiceOf);
  const terms = (text: string, model = "llama3", patch: Partial<Terms> = {}): Terms => {
    const { id, route } = choices.find((c) => c.route.model === model)!;
    const named = { modelChoiceId: id, modelLabel: route.modelLabel, isLocal: true };
    return { ...named, text, mode: "chat", permission: "ask", ...patch };
  };
  /** Round A, held open until `fake.release()`. */
  const begin = async () => {
    fake.provider.isHeld = true;
    const { route } = choices[0];
    void chats.send({ chatId: null, text: "ข้อ A", route }, () => {});
    await vi.waitFor(() => expect(requests()).toHaveLength(1));
    fake.provider.isHeld = false;
  };
  const add = (text: string, model?: string, patch?: Partial<Terms>) =>
    chats.queue.add(CHAT, terms(text, model, patch));
  const requests = () => fake.named("provider_request").map((a) => JSON.parse(a.request.body));
  const asked = () => requests().map((body) => body.messages.filter((m: any) => m.role === "user").at(-1).content);
  const queue = () => chats.queue.store.get().byChat[CHAT]!;
  const texts = () => queue().items.map((i) => i.text);
  const held = (reason: string) => vi.waitFor(() => expect(queue().pauseReason).toBe(reason));
  const sent = (...words: string[]) => vi.waitFor(() => expect(asked()).toEqual(words));
  const quiet = () => new Promise((done) => setTimeout(done, 20));
  const forget = () => void (choices = choices.filter((c) => c.route.model !== "qwen"));
  const stop = () => chats.stop(CHAT, Date.now() + LATER);
  return { fake, chats, terms, begin, add, requests, asked, queue, texts, held, sent, quiet, forget, stop };
}

describe("FR-QUEUE-01 a message typed while a turn runs", () => {
  it("TC-QUEUE-001_003 waits in order and leaves the running round alone", async () => {
    const q = setup();
    await q.begin();

    await q.add("ข้อ B");
    await q.add("ข้อ C");
    const empty = await q.add("   ");

    expect(q.texts()).toEqual(["ข้อ B", "ข้อ C"]);
    expect(empty).toContain("ไม่สำเร็จ");
    expect(q.fake.named("provider_cancel")).toHaveLength(0);
    expect(JSON.stringify(q.requests()[0])).not.toContain("ข้อ B");
  });

  it("TC-QUEUE-018 the 21st is refused with why", async () => {
    const q = setup();
    await q.begin();
    for (let n = 1; n <= 20; n++) await q.add(`${n}`);

    const refused = await q.add("21");

    expect(refused).toContain("คิวเต็ม (สูงสุด 20 รายการ)");
    expect(q.texts()).toHaveLength(20);
  });
});

describe("FR-QUEUE-02 the next item goes after a turn that ended well", () => {
  it("TC-QUEUE-004 first in first out, each round seeing the one before", async () => {
    const q = setup();
    await q.begin();
    await q.add("ข้อ B");
    await q.add("ข้อ C");

    q.fake.release();

    await q.sent("ข้อ A", "ข้อ B", "ข้อ C");
    expect(JSON.stringify(q.requests()[1])).toContain("สวัสดีครับ");
    await vi.waitFor(() => expect(q.texts()).toEqual([]));
  });

  it("TC-QUEUE-005 each item goes with the model and mode it was queued with", async () => {
    const q = setup();
    await q.begin();
    await q.add("ข้อ B", "qwen");
    await q.add("ข้อ C", "llama3", { mode: "agent" });

    q.fake.release();

    await vi.waitFor(() => expect(q.requests()).toHaveLength(3));
    expect(q.requests().map((body) => body.model)).toEqual(["llama3", "qwen", "llama3"]);
    expect(q.fake.named("plan_begin")).toHaveLength(0);
    await vi.waitFor(() => expect(q.fake.plans).toHaveLength(1));
  });

  it("TC-QUEUE-006 a request waiting for a yes holds nothing; the item goes once the round ends", async () => {
    const q = setup();
    q.fake.tools.list = {
      toolSchemaTokens: 10,
      tools: [
        {
          toolKey: "builtin:fs",
          enabled: true,
          schemaTokens: 10,
          functions: [
            {
              name: "fs_write",
              description: "w",
              parameters: { type: "object" },
              toolKey: "builtin:fs",
              policy: "ask_every",
              changes: true,
            },
          ],
        },
      ],
    };
    q.fake.tools.call = (call: any) => {
      q.fake.tools.pending.push({ pendingId: "p1", callId: call.callId, conversationId: CHAT } as never);
      return { state: "awaiting_approval", pendingId: "p1" };
    };
    q.fake.provider.script = [{ calls: [["c1", "fs_write", "{}"]] }];
    const { route } = modelChoices([storedConnection(summary, [])], { "conn-1": runsHere("llama3") })[0];
    void q.chats.send({ chatId: null, text: "ข้อ A", route }, () => {});
    await vi.waitFor(() => expect(q.fake.tools.pending).toHaveLength(1));

    await q.add("ข้อ B");
    await q.quiet();

    expect(q.queue()).toMatchObject({ paused: false, items: [{ status: "queued" }] });
    expect(q.requests()).toHaveLength(1);
    await q.chats.tools.approve("p1", "this_call");
    await vi.waitFor(() => expect(q.asked()).toContain("ข้อ B"));
  });
});

describe("FR-QUEUE-03 the items can be changed and the queue held", () => {
  it("TC-QUEUE-007_008 edited, removed, moved and held items go as they stand on resume", async () => {
    const q = setup();
    await q.begin();
    for (const text of ["ข้อ B", "ข้อ C", "ข้อ D"]) await q.add(text);
    const [b, c, d] = q.queue().items;

    await q.chats.queue.update(CHAT, b, "ข้อ B ใหม่");
    await q.chats.queue.remove(CHAT, c.itemId);
    await q.chats.queue.move(CHAT, d.itemId, 0);
    await q.chats.queue.pause(CHAT, "user");
    q.fake.release();
    await q.quiet();

    expect(q.requests()).toHaveLength(1);
    expect(q.texts()).toEqual(["ข้อ D", "ข้อ B ใหม่"]);
    await q.chats.queue.resume(CHAT);
    await q.sent("ข้อ A", "ข้อ D", "ข้อ B ใหม่");
  });

  it("TC-QUEUE-009 the item being sent is locked with why", async () => {
    const q = setup();
    await q.begin();
    await q.add("ข้อ B");
    q.fake.provider.isHeld = true;
    q.fake.release();
    await vi.waitFor(() => expect(q.queue().items[0].status).toBe("sending"));
    const [b] = q.queue().items;

    const edited = await q.chats.queue.update(CHAT, b, "ใหม่");
    const removed = await q.chats.queue.remove(CHAT, b.itemId);

    expect([edited, removed]).toEqual(Array(2).fill("รายการนี้กำลังส่ง แก้ ลบ หรือย้ายไม่ได้"));
    expect(q.texts()).toEqual(["ข้อ B"]);
  });
});

describe("FR-QUEUE-04 nothing goes by itself after a turn that did not end well", () => {
  async function queuedBehind(round: object) {
    const q = setup();
    q.fake.provider.script = [round];
    await q.begin();
    await q.add("ข้อ B");
    await q.add("ข้อ C");
    return q;
  }

  it("TC-QUEUE-022 after the stop button, resume goes on in order", async () => {
    const q = setup();
    await q.begin();
    await q.add("ข้อ B");
    await q.add("ข้อ C");

    q.fake.provider.status = 500;
    q.stop();
    await q.held("user_stopped");
    q.fake.provider.status = 200;
    await q.chats.queue.resume(CHAT);

    await q.sent("ข้อ A", "ข้อ B", "ข้อ C");
  });

  it("TC-QUEUE-010_022 a provider error holds the queue", async () => {
    const q = setup();
    q.fake.provider.status = 500;
    const { route } = modelChoices([storedConnection(summary, [])], { "conn-1": runsHere("llama3") })[0];
    q.fake.fail.message_save = () => undefined;
    q.fake.provider.isHeld = false;
    const round = q.chats.send({ chatId: null, text: "ข้อ A", route }, () => {});
    await vi.waitFor(() => expect(q.fake.conversations).toHaveLength(1));
    await q.add("ข้อ B");

    await round;
    await q.held("turn_failed");
    await q.quiet();

    expect(q.asked().filter((words) => words === "ข้อ B")).toHaveLength(0);
    expect(q.texts()).toEqual(["ข้อ B"]);
  });

  it("FR-QUEUE-04 an answer cut short holds the queue", async () => {
    const q = await queuedBehind({ pieces: ["ครึ่ง"], finishReason: "length" });

    q.fake.release();

    await q.held("turn_failed");
    expect(q.requests()).toHaveLength(1);
  });

  it("TC-QUEUE-011 the stop button holds the queue and keeps its items", async () => {
    const q = await queuedBehind({});

    q.stop();

    await q.held("user_stopped");
    await q.quiet();
    expect(q.requests()).toHaveLength(1);
    expect(q.texts()).toEqual(["ข้อ B", "ข้อ C"]);
  });

  it("TC-QUEUE-011 stop all holds the queue", async () => {
    const q = await queuedBehind({});

    q.chats.stopEverything();

    await q.held("emergency_stop");
    await q.quiet();
    expect(q.requests()).toHaveLength(1);
  });

  it("TC-QUEUE-012 a model that is gone holds the queue, with no other model in its place", async () => {
    const q = setup();
    await q.begin();
    await q.add("ข้อ B", "qwen");
    q.forget();

    q.fake.release();

    await q.held("route_unavailable");
    expect(q.requests()).toHaveLength(1);
  });

  it("TC-QUEUE-012 a model that moved off this machine holds the queue", async () => {
    const q = setup();
    await q.begin();
    await q.add("ข้อ B");
    q.fake.provider.remote = ["llama3"];

    q.fake.release();

    await q.held("route_unavailable");
    expect(q.requests()).toHaveLength(1);
  });

  it("TC-QUEUE-013 an app opened again sends nothing when the chat is opened", async () => {
    const q = setup();
    await q.begin();
    await q.add("ข้อ B");
    await q.chats.queue.pause(CHAT, "user");
    q.fake.release();
    await q.quiet();

    const again = createChats(q.fake.core);
    await again.open(CHAT);
    await again.queue.load(CHAT);
    await q.quiet();

    expect(q.requests()).toHaveLength(1);
    expect(again.queue.itemsOf(CHAT).map((i) => i.text)).toEqual(["ข้อ B"]);
  });

  it("FR-QUEUE-01 no queued text is written to a log", async () => {
    const written: unknown[] = [];
    const spies = (["error", "warn", "info"] as const).flatMap((level) =>
      level in appLog
        ? [vi.spyOn(appLog, level).mockImplementation((...args: unknown[]) => void written.push(args))]
        : [],
    );
    const q = setup();
    await q.begin();
    q.fake.fail.queue_add = "db_failed";
    await q.add("ข้อความลับ");
    delete q.fake.fail.queue_add;
    await q.add("ข้อความลับ");
    q.fake.fail.queue_send = "db_failed";

    q.fake.release();

    await q.held("not_sent");
    expect(written.length).toBeGreaterThan(0);
    expect(JSON.stringify(written)).not.toContain("ลับ");
    spies.forEach((spy) => spy.mockRestore());
  });
});

describe("FR-QUEUE-04 a round that waits for an answer holds what is queued", () => {
  it("TC-QUEUE-006 a choice of words: nothing queued goes while it waits", async () => {
    const q = setup();
    q.fake.brain.outcome = { state: "ran", isNoticeDue: false, isKeyUnreadable: false, decision: { reason: null } };
    q.fake.brain.proposal = { original: "ข้อ A", rewritten: "ข้อ A ให้ละเอียด", isAuto: false };
    const { route } = modelChoices([storedConnection(summary, [])], { "conn-1": runsHere("llama3") })[0];
    void q.chats.send({ chatId: null, text: "ข้อ A", route }, () => {});
    await vi.waitFor(() => expect(q.chats.store.get().threads[CHAT]?.rewrite).toBeTruthy());

    await q.add("ข้อ B");
    await q.quiet();

    expect(q.requests()).toHaveLength(0);
    expect(q.queue().items).toMatchObject([{ status: "queued" }]);
  });

  it("FR-QUEUE-04 an item too big for its model waits for the summary answer", async () => {
    const q = setup();
    const connection = storedConnection(summary, []);
    connection.modelWindows = new Map([["small", 8000]]);
    const listed = [...runsHere("big"), ...runsHere("small")];
    const [big, small] = modelChoices([connection], { "conn-1": listed });
    const chats = createChats(q.fake.core, undefined, undefined, (id) => (id === small.id ? small : big));
    q.fake.provider.script = [1, 2, 3].map(() => ({ pieces: ["word ".repeat(2400)] }));
    let chatId: string | null = null;
    for (const text of ["q1", "q2", "q3"])
      await chats.send({ chatId, text, route: big.route }, (made) => (chatId = made));

    const { id: modelChoiceId, route } = small;
    const terms = { modelChoiceId, modelLabel: route.modelLabel, isLocal: true };
    await chats.queue.add(CHAT, { ...terms, text: "q4", mode: "chat", permission: "ask" });

    await vi.waitFor(() => expect(chats.queue.store.get().byChat[CHAT]?.pauseReason).toBe("needs_compaction"));
    expect(q.requests()).toHaveLength(3);
  });
});

describe("FR-QUEUE review round 1", () => {
  const brainRuns = (q: ReturnType<typeof setup>) =>
    (q.fake.brain.outcome = { state: "ran", isNoticeDue: false, isKeyUnreadable: false, decision: { reason: null } });

  it("TC-QUEUE-011 stopping the round of the only queued item leaves nothing held", async () => {
    const q = setup();
    await q.begin();
    await q.add("ข้อ B");
    q.fake.provider.isHeld = true;
    q.fake.release();
    await q.sent("ข้อ A", "ข้อ B");
    q.fake.provider.isHeld = false;

    q.stop();
    await vi.waitFor(() => expect(q.chats.store.get().threads[CHAT].live).toBeNull());
    await q.quiet();

    expect(q.queue()).toMatchObject({ items: [], paused: false });
  });

  it("FR-QUEUE-01 two presses at once queue the words once", async () => {
    const q = setup();
    await q.begin();

    await Promise.all([q.add("ข้อ B"), q.add("ข้อ B")]);

    expect(q.texts()).toEqual(["ข้อ B"]);
  });

  it("FR-QUEUE-01 the raw press goes with the message it was made for", async () => {
    const q = setup();
    brainRuns(q);
    await q.begin();
    await q.chats.brain.choose(CHAT, "raw");

    await q.add("ข้อ B");
    const isStillPressed = !!q.chats.brain.store.get().raw[CHAT];
    await q.chats.brain.choose(CHAT, "raw");
    const asked = q.fake.named("brain_rewrite").length;
    q.fake.release();
    await q.sent("ข้อ A", "ข้อ B");
    await q.quiet();

    expect(isStillPressed).toBe(false);
    // The box's own press is still there, and the queued message went without the step.
    expect(q.chats.brain.store.get().raw[CHAT]).toBe(true);
    expect(q.fake.named("brain_rewrite")).toHaveLength(asked);
  });

  it("TC-QUEUE-004 another chat opening a turn delays the item and holds nothing", async () => {
    let openGate = () => {};
    let isGated = false;
    const q = setup((fake) => {
      const invoke = fake.core.invoke;
      fake.core.invoke = async (command, args) => {
        if (command === "turn_begin" && isGated) {
          isGated = false;
          await new Promise<void>((open) => (openGate = open));
        }
        return invoke(command, args);
      };
    });
    await q.begin();
    await q.add("ข้อ B");
    isGated = true;
    const { route } = modelChoices([storedConnection(summary, [])], { "conn-1": runsHere("llama3") })[0];
    void q.chats.send({ chatId: null, text: "แชตอื่น", route }, () => {});
    await vi.waitFor(() => expect(isGated).toBe(false));

    q.fake.release();
    await q.quiet();
    const isHeld = q.queue().paused;
    openGate();

    await vi.waitFor(() => expect(q.asked()).toContain("ข้อ B"));
    expect(isHeld).toBe(false);
  });

  it("FR-QUEUE-04 a summary agreed to while another chat opens its turn is not asked about again", async () => {
    const item = { itemId: "q1", status: "queued", text: "ข้อ B", modelChoiceId: "m", revision: 1, isLocal: true };
    const list = { items: [item], paused: false, pauseReason: null };
    const invoke = vi.fn(async (command: string) => (command === "queue_list" ? list : null));
    const route = { ...modelChoices([storedConnection(summary, [])], { "conn-1": runsHere("llama3") })[0].route };
    let openGate = () => {};
    const gate = new Promise<void>((open) => (openGate = open));
    const otherStart = vi.fn().mockReturnValueOnce(gate).mockReturnValue(undefined);
    const send = vi.fn(async () => {});
    const queue = createQueueStore(invoke as never, {
      choiceOf: () => ({ id: "m", route }) as never,
      otherStart,
      isRaw: () => false,
      usedRaw: () => {},
      isBusy: () => false,
      refusalOf: async () => null,
      needsSummary: () => true,
      send,
      onError: () => {},
    });
    void queue.next(CHAT);
    await vi.waitFor(() => expect(otherStart).toHaveBeenCalled());

    await queue.resume(CHAT, route);
    openGate();

    await vi.waitFor(() => expect(send).toHaveBeenCalledWith(CHAT, item, route, route));
  });

  it("FR-QUEUE-02 a queued message gets the chat's take-every-adjusted-message as a typed one does", async () => {
    const q = setup();
    brainRuns(q);
    await q.begin();
    await q.add("ข้อ B");
    q.fake.brain.proposal = { original: "ข้อ B", rewritten: "ข้อ B ให้ละเอียด", isAuto: true };

    q.fake.release();

    await q.sent("ข้อ A", "ข้อ B ให้ละเอียด");
  });

  it("FR-QUEUE-04 an open wording choice on a queued message sends nothing and the queue waits", async () => {
    const q = setup();
    brainRuns(q);
    await q.begin();
    await q.add("ข้อ B");
    await q.add("ข้อ C");
    q.fake.brain.proposal = { original: "ข้อ B", rewritten: "ข้อ B ให้ละเอียด", isAuto: false };

    q.fake.release();
    await vi.waitFor(() => expect(q.chats.store.get().threads[CHAT].rewrite).toBeTruthy());
    await q.quiet();

    expect(q.requests()).toHaveLength(1);
    expect(q.texts()).toEqual(["ข้อ B", "ข้อ C"]);
    expect(q.queue().paused).toBe(false);
    q.fake.brain.proposal = null;
    await q.chats.chooseWords(CHAT, "accept");
    await q.sent("ข้อ A", "ข้อ B ให้ละเอียด", "ข้อ C");
  });
});

describe("FR-QUEUE-07 the number queued in each chat", () => {
  const counts = (q: ReturnType<typeof setup>) => q.chats.queue.store.get().counts;

  it("TC-QUEUE-019 follows an add, a removal and a send, and is gone at 0", async () => {
    const q = setup();
    await q.begin();
    await q.add("ข้อ B");
    await q.add("ข้อ C");
    const two = counts(q)[CHAT];

    await q.chats.queue.remove(CHAT, q.queue().items[1].itemId);
    const one = counts(q)[CHAT];
    q.fake.release();
    await q.sent("ข้อ A", "ข้อ B");

    expect(two).toEqual({ waiting: 2, paused: false });
    expect(one).toEqual({ waiting: 1, paused: false });
    await vi.waitFor(() => expect(counts(q)).toEqual({}));
  });

  it("TC-QUEUE-019 knows the held queue of a chat not opened, without its words", async () => {
    const q = setup();
    await q.begin();
    await q.add("ข้อ B");
    await q.chats.queue.pause(CHAT, "user");
    const fresh = createQueueStore(q.fake.core.invoke, {} as never);

    await fresh.loadCounts();

    expect(fresh.store.get().counts).toEqual({ [CHAT]: { title: "ข้อ A", waiting: 1, paused: true } });
    expect(fresh.store.get().byChat).toEqual({});
  });
});

describe("FR-QUEUE-07 what a chat older than the list is called", () => {
  it("TC-QUEUE-019 keeps the order core gave when one of them is read again", async () => {
    const held = ["old-1", "old-2"].map((conversationId) => ({ conversationId, title: conversationId, waiting: 1 }));
    const invoke = async (command: string) =>
      command === "queue_counts"
        ? held.map((h) => ({ ...h, paused: true }))
        : { items: [{ status: "queued" }], paused: true, pauseReason: "user" };
    const queue = createQueueStore(invoke, {} as never);
    await queue.loadCounts();

    await queue.load("old-1");

    expect(Object.keys(queue.store.get().counts)).toEqual(["old-1", "old-2"]);
  });

  it("TC-QUEUE-019 knows its title after the last item has gone", async () => {
    const invoke = async (command: string) =>
      command === "queue_counts"
        ? [{ conversationId: "old", title: "แชตเก่า", waiting: 1, paused: true }]
        : { items: [], paused: false, pauseReason: null };
    const queue = createQueueStore(invoke, {} as never);
    await queue.loadCounts();

    await queue.load("old");

    expect(queue.store.get().counts).toEqual({});
    expect(queue.store.get().titles).toEqual({ old: "แชตเก่า" });
  });
});

describe("FR-QUEUE-07 the counts stay true", () => {
  const OTHER = "chat-2";
  /** A message waiting in a chat that is not open. */
  const queueElsewhere = (q: ReturnType<typeof setup>) =>
    q.fake.core.invoke("queue_add", { item: { ...q.terms("ข้อ Z"), conversationId: OTHER } });

  it("TC-QUEUE-019 the emergency stop reads them again", async () => {
    const q = setup();
    await queueElsewhere(q);
    await q.chats.queue.loadCounts();

    q.chats.stopEverything();

    await vi.waitFor(() => expect(q.chats.queue.store.get().counts[OTHER]?.paused).toBe(true));
  });

  it("TC-QUEUE-019 the reload after an import reads them again", async () => {
    const q = setup();
    await queueElsewhere(q);

    await q.chats.reload();

    expect(q.chats.queue.store.get().counts[OTHER]?.waiting).toBe(1);
  });

  it("TC-QUEUE-019 a failed read is kept as failed until one works", async () => {
    const q = setup();
    let isBroken = true;
    const invoke = async (command: string, args?: Record<string, unknown>) => {
      if (isBroken) throw "db_failed";
      return q.fake.core.invoke(command, args!);
    };
    const queue = createQueueStore(invoke, { onError: () => {} } as never);

    await queue.loadCounts();
    const failed = queue.store.get().countsLoad;
    isBroken = false;
    await queue.loadCounts();

    expect([failed, queue.store.get().countsLoad]).toEqual(["failed", "ready"]);
  });

  it("TC-QUEUE-019 a slow read does not overwrite a number written while it was on its way", async () => {
    const q = setup();
    await queueElsewhere(q);
    let arrive = () => {};
    const invoke = async (command: string, args?: Record<string, unknown>) => {
      const answer = await q.fake.core.invoke(command, args!);
      if (command === "queue_counts") await new Promise<void>((done) => (arrive = done));
      return answer;
    };
    const queue = createQueueStore(invoke, { onError: () => {} } as never);

    const slow = queue.loadCounts();
    await queueElsewhere(q);
    await queue.load(OTHER);
    await vi.waitFor(() => expect(queue.store.get().counts[OTHER].waiting).toBe(2));
    arrive();
    await slow;

    expect(queue.store.get().counts[OTHER].waiting).toBe(2);
  });
});
