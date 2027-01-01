import { describe, expect, it, vi } from "vitest";
import { appLog } from "../../app-log";
import { about, longChat, TOPICS } from "./long-chat-rig";
import { setup } from "./tool-rig";

const BY_BRAIN = "Mini Brain เห็นว่าคำถามนี้ใช้ช่วงนี้";
const SENT_BY_CODE = ["database", "airplane", "keyboard", "zucchini"];

/** A long chat with Mini Brain on; `named`: what it answers of the topics left behind. */
async function rigOf({ named = [] as string[] | null, reason = null as string | null } = {}) {
  const rig = await longChat();
  const { fake } = rig;
  fake.brain.outcome = {
    state: reason ? "skipped" : "ran",
    isNoticeDue: false,
    isKeyUnreadable: false,
    decision: { reason, intent: "code_edit" },
  };
  const idOf = (topic: string) =>
    fake.messages["chat-1"].find((m) => m.contentJson.includes(`tell me of ${topic}`))?.id ?? topic;
  fake.brain.context = named && named.map(idOf);
  return { ...rig, idOf, asked: () => fake.named("brain_context") };
}

describe("FR-BRAIN-03_FR-CTX-17_mini_brain_adds_back_turns_the_code_left_behind", () => {
  it("sends the turn it named besides all that the code chose", async () => {
    const { send, sentTopics, asked, idOf } = await rigOf({ named: ["football"] });

    await send("why so");

    expect(sentTopics()).toEqual(["database", "football", "airplane", "keyboard", "zucchini"]);
    const [{ offer }] = asked();
    expect(offer.budget).toBe(4_000);
    expect(offer.turns.map((t: { id: string }) => t.id)).toEqual(
      ["sculpture", "painting", "invoices", "football", "holidays"].map(idOf),
    );
    // First words only, and nothing of the answers.
    expect(offer.turns[0].words).toBe("tell me of sculpture");
  });

  it("FR-CTX-18_lists_it_as_sent_with_the_reason_and_the_rest_as_left_behind", async () => {
    const { chats, send, items, sentTopics } = await rigOf({ named: ["football"] });
    await send("why so");

    const { sent, dropped } = await items();

    expect(sent.filter((i) => i.reason).map((i) => [i.name, i.reason])).toEqual([["tell me of football", BY_BRAIN]]);
    expect(dropped.map((i) => i.name)).toEqual(
      ["holidays", "invoices", "painting", "sculpture"].map((t) => `tell me of ${t}`),
    );
    expect(await chats.restoreTurn("chat-1", dropped[0].itemRef!, null)).toBeNull();
    await send("go on");
    expect(sentTopics()).toContain("holidays");
  });

  it("FR-CTX-20_changes_no_stored_message", async () => {
    const { fake, send } = await rigOf({ named: ["football"] });
    const before = structuredClone(fake.messages["chat-1"]);

    await send("why so");

    expect(fake.messages["chat-1"].slice(0, before.length)).toEqual(before);
  });

  it.each([
    ["no answer", null],
    ["none needed", []],
    ["more than the budget", ["football", "invoices"]],
    ["an id that was not offered", ["q-of-another-chat"]],
  ])("the code's choice stands on %s", async (_, named) => {
    const { send, sentTopics, items } = await rigOf({ named });

    await send("why so");

    expect(sentTopics()).toEqual(SENT_BY_CODE);
    expect((await items()).sent.every((i) => i.reason === null)).toBe(true);
  });

  it("the code's choice stands, without a notice, when the core fails", async () => {
    const { fake, chats, send, sentTopics } = await rigOf();
    fake.fail.brain_context = "database";

    await send("why so");

    expect(sentTopics()).toEqual(SENT_BY_CODE);
    expect(chats.store.get().notices["chat-1"] ?? "").toBe("");
  });

  it("asks nothing when no turn is left behind", async () => {
    const { fake, chats, route, asked } = await rigOf({ named: ["football"] });
    const before = fake.named("brain_run").length;

    await chats.send({ chatId: null, text: "hello", route }, () => {});

    expect(fake.named("brain_run")).toHaveLength(before + 1);
    expect(asked()).toEqual([]);
  });

  it("is not asked when it did not answer the step before", async () => {
    const { send, sentTopics, asked } = await rigOf({ named: ["football"], reason: "timeout" });

    await send("why so");

    expect(asked()).toEqual([]);
    expect(sentTopics()).toEqual(SENT_BY_CODE);
  });

  it("sends the words the user chose together with the turn added back", async () => {
    const { fake, chats, route, last, sentTopics } = await rigOf({ named: ["football"] });
    fake.brain.proposal = { original: "why so", rewritten: "why so, about the match", isAuto: true };

    await chats.send({ chatId: "chat-1", text: "why so", route }, () => {});

    expect(last()).toContain("why so, about the match");
    expect(sentTopics()).toContain("football");
  });

  /** The turn about football has a file and is left behind; also, if asked, one file is behind a summary and one goes. */
  async function withFile(isBehindSummary = false) {
    const rig = setup();
    const { fake, chats, route, send } = rig;
    const file = { name: "salary-somchai.txt", text: "ของในไฟล์", isHeld: false };
    const attach = async () => {
      fake.picks.push(file);
      await chats.attach("chat-1", route);
    };
    if (isBehindSummary) {
      fake.provider.script = [{ pieces: ["hello"] }, { pieces: [about("weather")] }, { pieces: ["ok"] }];
      await send("hi");
      await attach();
      await send("tell me of weather");
      await send("thanks");
      fake.provider.pieces = ["the summary"];
      expect(await chats.compact.run("chat-1", route)).toBeNull();
    }
    for (const topic of TOPICS) {
      if (topic === "football" || (isBehindSummary && topic === "zucchini")) await attach();
      fake.provider.script.push({ pieces: [about(topic)] });
      await send(`tell me of ${topic}`);
    }
    fake.provider.pieces = ["the answer"];
    fake.brain.outcome = { state: "ran", isNoticeDue: false, isKeyUnreadable: false, decision: { reason: null } };
    fake.brain.context = [fake.messages["chat-1"].find((m) => m.contentJson.includes("tell me of football"))!.id];
    const lastSent = () => JSON.stringify(rig.bodies().at(-1).messages);
    return { ...rig, file, lastSent, reads: () => fake.named("attachment_content").length };
  }

  it("FR-CTX-09_reads_the_files_of_the_turn_added_back_and_none_behind_a_summary", async () => {
    const added = await withFile();
    await added.send("why so");
    expect(added.lastSent()).toContain("ของในไฟล์");

    const behind = await withFile(true);
    const idsRead = () => behind.fake.named("attachment_content").map(({ wanted }) => wanted.attachmentId);
    const before = idsRead();
    await behind.send("why so");

    expect(behind.lastSent()).toContain("the summary");
    expect(behind.lastSent()).toContain("football football");
    const fileOf = (topic: string) => {
      const asked = behind.fake.messages["chat-1"].find((m) => m.contentJson.includes(`tell me of ${topic}`))!;
      return JSON.parse(asked.contentJson).find((b: { type: string }) => b.type === "attachment").attachmentId;
    };
    const readNow = idsRead().slice(before.length);
    expect(new Set(readNow)).toEqual(new Set([fileOf("football"), fileOf("zucchini")]));
  });

  it("FR-EXEC-16_a_stop_does_not_wait_for_the_files_of_the_turn_added_back", async () => {
    const { file, reads, send, stop, bodies, thread } = await withFile();
    file.isHeld = true;
    const [readBefore, sentBefore] = [reads(), bodies().length];

    const sending = send("why so");
    await vi.waitFor(() => expect(reads()).toBe(readBefore + 1));
    stop();
    await sending;

    expect(bodies()).toHaveLength(sentBefore);
    expect(thread().live).toBeFalsy();
  });

  it("TC-NFR-048_the_log_of_a_file_that_cannot_be_read_has_the_code_and_not_the_name", async () => {
    const error = vi.spyOn(appLog, "error").mockImplementation(() => {});
    const { fake, send, lastSent } = await withFile();
    fake.fail.attachment_content = "attachment_missing";

    await send("why so");

    expect(lastSent()).not.toContain("football football");
    const lines = error.mock.calls.filter(([message]) => message.includes("older turns"));
    expect(lines).toEqual([["older turns not looked at", { code: "attachment_missing" }]]);
    error.mockRestore();
  });

  it("sends nothing after a stop during the question", async () => {
    const { fake, send, stop, bodies } = await rigOf({ named: ["football"] });
    fake.fail.brain_context = () => {
      stop();
      return undefined;
    };
    const before = bodies().length;

    await send("why so");

    expect(fake.named("brain_cancel")).toHaveLength(1);
    expect(bodies()).toHaveLength(before);
  });
});
