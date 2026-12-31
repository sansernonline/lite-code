import { describe, expect, it } from "vitest";
import type { ContextPart } from "../../../core/obs/store";
import { threadView } from "./thread-view";
import { setup } from "./tool-rig";

/** About 2,900 tokens about one thing. */
const about = (word: string, tokens = 2_900) => `${word} `.repeat((tokens * 4) / (word.length + 1));
const TOPICS = [
  "database",
  "holidays",
  "football",
  "invoices",
  "painting",
  "sculpture",
  "airplane",
  "keyboard",
  "zucchini",
];
const DOES_NOT_FIT =
  "ใส่รายการนี้กลับไม่ได้: บริบทจะเกินหน้าต่างของโมเดล — สรุปย่อก่อน หรือเลือกโมเดลที่หน้าต่างใหญ่กว่า";

/** A chat of over 24,000 tokens: 9 turns, each about its own thing. */
async function longChat() {
  const rig = setup();
  for (const topic of TOPICS) {
    rig.fake.provider.script.push({ pieces: [about(topic)] });
    await rig.send(`tell me of ${topic}`);
  }
  rig.fake.provider.script = [];
  const last = () => JSON.stringify(rig.bodies().at(-1).messages);
  const sentTopics = () => TOPICS.filter((topic) => last().includes(`${topic} ${topic}`));
  const size = () =>
    rig
      .bodies()
      .at(-1)
      .messages.reduce((n: number, m: { content: string }) => n + m.content.length, 0);
  const items = async (turn = rig.fake.named("turn_begin").length) =>
    (await rig.fake.core.invoke("context_items_get", { turnId: `turn-${turn}` })) as Items;
  return { ...rig, last, sentTopics, size, items };
}
interface Item {
  itemRef: string | null;
  itemType: string;
  name: string;
  tokens: number;
  reason: string | null;
  isRestored: boolean;
}
type Items = { sent: Item[]; dropped: Item[] };
const sum = (items: { tokens: number }[]) => items.reduce((n, i) => n + i.tokens, 0);

describe("FR-CTX-17_only_the_older_turns_that_matter_are_sent", () => {
  it("TC-CTX-019_a_24k_chat_sends_the_first_the_last_3_and_the_related_turns_and_records_the_rest", async () => {
    const { fake, send, sentTopics, items } = await longChat();

    await send("change the holidays list");

    // The one it is about goes also above the 12,000.
    expect(sentTopics()).toEqual(["database", "holidays", "airplane", "keyboard", "zucchini"]);
    await send("holidays");
    // The last 3 are smaller now, which leaves room for the related one.
    expect(sentTopics()).toEqual(["database", "holidays", "keyboard", "zucchini"]);

    const { sent, dropped } = await items();
    expect(dropped.map((i) => i.name)).toEqual(
      ["football", "invoices", "painting", "sculpture", "airplane"].map((t) => `tell me of ${t}`),
    );
    expect(dropped.every((i) => i.reason && i.tokens > 2_800)).toBe(true);
    expect(sum(sent)).toBeLessThan(sum([...sent, ...dropped]) * 0.6);
    const context = fake.named("turn_trace_save").at(-1)!.trace.context as ContextPart[];
    expect(context.find((p) => p.category === "history")!.tokens).toBeLessThan(13_000);
  });

  it("sends everything while the history is within the budget", async () => {
    const rig = setup();
    for (const topic of TOPICS.slice(0, 3)) {
      rig.fake.provider.script.push({ pieces: [about(topic)] });
      await rig.send(`tell me of ${topic}`);
    }

    await rig.send("something else");

    expect(rig.bodies().at(-1).messages).toHaveLength(7);
  });

  it("FR-CTX-20_leaves_every_stored_message_as_it_was", async () => {
    const { fake, send } = await longChat();
    const before = structuredClone(fake.messages["chat-1"]);

    await send("holidays");

    expect(fake.messages["chat-1"].slice(0, before.length)).toEqual(before);
  });

  it("a cut turn's local-only file still keeps the chat off a model elsewhere", async () => {
    const { fake, chats, route, send } = await longChat();
    fake.picks.push({ name: "secret-plan.txt", text: "x", isLocalOnly: true });
    await chats.attach("chat-1", route);
    fake.provider.script = [{ pieces: [about("mountain")] }];
    await send("read it");
    for (const topic of ["one", "two", "three", "four"]) await send(topic);
    expect(JSON.stringify(fake.named("provider_request").at(-1)!.request.body)).not.toContain("mountain mountain");
    const requests = fake.named("provider_request").length;

    fake.provider.remote = ["llama3"];
    await chats.send({ chatId: "chat-1", text: "next", route: { ...route, place: "elsewhere" } }, () => {});

    expect(fake.named("provider_request")).toHaveLength(requests);
    expect(chats.store.get().notices["chat-1"]).toContain("secret-plan.txt");
  });
});

describe("FR-CTX-01_TC-CTX-001_another_model_first_gets_the_whole_chat", () => {
  async function switched() {
    const rig = await longChat();
    const other = { ...rig.route, modelLabel: "other" };
    const ask = (text: string, route = other) =>
      rig.chats.send({ chatId: "chat-1", text, route, summarizer: route }, () => {});
    const lines = () => threadView(rig.thread().rows, null).flatMap((m) => (m.kind === "switch" ? [m.text] : []));
    return { ...rig, other, ask, lines };
  }

  it("sends every turn with the first question, and picks from the next one on", async () => {
    const { chats, other, ask, sentTopics, items, lines } = await switched();
    expect(chats.historyFor("chat-1", "why so", other)).toHaveLength(18);

    await ask("why so");
    expect(sentTopics()).toEqual(TOPICS);
    expect((await items()).dropped).toEqual([]);

    await ask("go on");
    expect(sentTopics()).toEqual(["database", "keyboard", "zucchini"]);
    expect(lines()).toEqual(["สลับจาก llama3 เป็น other · ส่งบทสนทนาเดิมต่อครบ"]);
  });

  it("sends every turn also after a first question the new model did not answer", async () => {
    const { fake, ask, sentTopics } = await switched();
    fake.provider.script = Array.from({ length: 4 }, () => ({ status: 400 }));
    await ask("why so");
    fake.provider.script = [];

    await ask("go on");

    expect(sentTopics()).toEqual(TOPICS);
  });

  it("the summary on request counts what goes to the model that was picked", async () => {
    const { chats, other } = await switched();

    expect(chats.compact.preview("chat-1")!.tokensBefore).toBeLessThan(15_000);
    expect(chats.compact.preview("chat-1", other)!.tokensBefore).toBeGreaterThan(24_000);
  });

  it("does not say all of it is back when turns were left out after a summary was taken away", async () => {
    const { fake, chats, route, send, lines } = await switched();
    fake.provider.pieces = ["the summary"];
    await chats.compact.run("chat-1", route);
    await send("why so");
    await chats.compact.revert("chat-1");

    await send("go on");

    expect(lines().at(-1)).toBe("เลิกใช้บทสรุปแล้ว · ตัดบางรายการออก ดูได้ที่ “รายการที่ส่ง / ที่ตัดออก”");
  });

  it("tells the dialog about the room how many were left out", async () => {
    const { chats, route, send } = await longChat();
    await send("why so");

    const room = chats.roomFor({ chatId: "chat-1", text: "go on", route: { ...route, contextWindow: 8_000 } });

    expect(room?.cutCount).toBe(6);
  });
});

describe("FR-CTX-18_what_was_left_out_can_be_brought_back", () => {
  it("TC-CTX-020_two_turns_brought_back_are_sent_from_then_on_also_after_a_restart", async () => {
    const { chats, send, sentTopics, size, items } = await longChat();
    await send("why so");
    expect(sentTopics()).toEqual(["database", "airplane", "keyboard", "zucchini"]);
    const before = size();
    const { dropped } = await items();
    const picked = dropped.filter((i) => /football|invoices/.test(i.name));

    for (const { itemRef } of picked) expect(await chats.restoreTurn("chat-1", itemRef!, null)).toBeNull();
    expect((await items()).dropped.filter((i) => i.isRestored)).toHaveLength(2);
    await send("go on");

    expect(sentTopics()).toEqual(["database", "football", "invoices", "keyboard", "zucchini"]);
    expect(size()).toBeGreaterThan(before);
    expect((await items()).sent.map((i) => i.itemRef)).toEqual(expect.arrayContaining(picked.map((i) => i.itemRef)));

    await chats.reload();
    await chats.open("chat-1");
    await send("and once more");
    expect(sentTopics()).toEqual(expect.arrayContaining(["football", "invoices"]));
  });

  it("TC-CTX-048_one_that_would_not_fit_the_window_changes_nothing", async () => {
    const { fake, chats, send, sentTopics, size, items } = await longChat();
    await send("why so");
    const before = size();
    const { dropped } = await items();

    // 3 turns of 2,900 tokens go already; 10,500 of 14,000 can be used.
    expect(await chats.restoreTurn("chat-1", dropped[0].itemRef!, 14_000)).toBe(DOES_NOT_FIT);

    expect(fake.named("context_item_restore")).toEqual([]);
    expect((await items()).dropped).toEqual(dropped);
    await send("why so");
    expect(sentTopics()).toEqual(["database", "keyboard", "zucchini"]);
    expect(size()).toBeLessThanOrEqual(before);
  });

  it("names the closest turn that had no room, also after a restart, and not for ordinary cuts", async () => {
    const { fake, chats, route, thread, send } = setup();
    const lines = () => threadView(thread().rows, null).flatMap((m) => (m.kind === "switch" ? [m.text] : []));
    fake.provider.script = [{ pieces: ["hi"] }];
    await send("hello");
    await send(`อ่านเอกสารนี้\n${"เอกสารที่ส่งให้ทีม สรุปขั้นตอนไว้หน่อย ".repeat(600)}`);
    for (const text of ["one", "two", "three"]) await send(text);

    await send("สรุปเอกสารที่ส่งให้หน่อยครับ");
    expect(lines()).toEqual([expect.stringMatching(/^ไม่ได้ส่ง “อ่านเอกสารนี้ .*ดึงกลับ/)]);
    const shown = lines();

    await chats.reload();
    await chats.open("chat-1");
    expect(lines()).toEqual(shown);
    await chats.send({ chatId: "chat-1", text: "xyz", route }, () => {});
    expect(lines()).toEqual([]);
  });

  it("takes no turn back while a message is being prepared, and a cleared chat stays cleared", async () => {
    const { fake, chats, send, items, thread } = await longChat();
    await send("why so");
    const [{ itemRef }] = (await items()).dropped;

    const sending = send("go on");
    expect(thread().isStarting).toBe(true);
    expect(await chats.restoreTurn("chat-1", itemRef!, null)).toContain("รอ");
    expect(fake.named("context_item_restore")).toEqual([]);
    await sending;
    expect(thread().isStarting).toBe(false);

    const restoring = chats.restoreTurn("chat-1", itemRef!, null);
    await chats.reload();
    await restoring;
    expect(chats.store.get().threads["chat-1"]).toBeUndefined();
  });

  it("a summary of what was sent does not hide what it was made without", async () => {
    const { fake, chats, route, send, last, items } = await longChat();
    const small = { ...route, contextWindow: 12_000 };
    const ask = (text: string) => chats.send({ chatId: "chat-1", text, route: small, summarizer: small }, () => {});
    fake.provider.pieces = ["the summary"];
    await ask("why so");
    expect(last()).toContain("the summary");
    const { sent, dropped } = await items();
    expect(sent[0].itemType).toBe("turn_summary");
    const football = dropped.find((i) => i.name.includes("football"))!;

    await ask("go on");
    expect(last()).toContain("the summary");
    expect((await items()).dropped).toContainEqual(expect.objectContaining({ itemRef: football.itemRef }));

    expect(await chats.restoreTurn("chat-1", football.itemRef!, null)).toBeNull();
    await send("and now");
    expect(last()).toContain("football football");
  });

  it("a summary knows what it was made without also when the list of the turn was not kept", async () => {
    const { fake, chats, route } = await longChat();
    const small = { ...route, contextWindow: 12_000 };
    fake.provider.pieces = ["the summary"];

    await chats.send({ chatId: "chat-1", text: "why so", route: small, summarizer: small }, () => {});

    const { compaction } = fake.named("compaction_save").at(-1)!;
    const football = fake.messages["chat-1"].find((m) => m.contentJson.includes("tell me of football"))!;
    expect(compaction.without).toContain(football.id);
  });

  it("the user's own summary is made of every message, also of those left out", async () => {
    const { fake, chats, route, send, bodies, items } = await longChat();
    await send("why so");
    const before = bodies().length;
    const plan = chats.compact.preview("chat-1")!;
    expect(plan.tokensBefore).toBeLessThan(13_000);
    fake.provider.pieces = ["the summary"];

    expect(await chats.compact.run("chat-1", route)).toBeNull();

    expect(JSON.stringify(bodies().slice(before))).toContain("football football");
    await send("next");
    expect((await items()).dropped).toEqual([]);
  });
});
