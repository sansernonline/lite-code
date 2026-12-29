import { describe, expect, it } from "vitest";
import { fakeCore } from "../../../core/chat/fake-core";
import { modelChoices } from "../../../core/chat/models";
import { storedConnection } from "../../../core/providers/connections/stored";
import { runsHere } from "../../../core/providers/connections/test-helpers";
import { createChats } from "./chat-store";
import { summarizerOf } from "./model-choice";
import { threadView } from "./thread-view";

const connection = storedConnection(
  {
    id: "conn-1",
    name: "Ollama",
    dialect: "openai_compat",
    baseUrl: "http://localhost:11434/v1",
    presetId: null,
    dataRoute: "on_device",
    status: "ready",
    hasSecret: false,
    secretHint: null,
  },
  [],
);
connection.modelWindows = new Map([["small", 8000]]);
const routeOf = (model: string) => modelChoices([connection], { [connection.id]: runsHere(model) })[0].route;
const [big, small] = [routeOf("big"), routeOf("small")];
/** About 3,000 tokens. */
const long = (name: string) => `${name} ${"word ".repeat(2400)}`;
const FAILED =
  "สรุปบริบทไม่สำเร็จ จึงยังไม่ได้ส่ง — ข้อความทั้งหมดยังอยู่ครบ ลองใหม่ หรือเลือกโมเดลที่หน้าต่างบริบทใหญ่กว่า";

async function setup() {
  const fake = fakeCore();
  const chats = createChats(fake.core);
  let id: string | null = null;
  const send = (text: string, route = big, summarizer?: typeof big) =>
    chats.send({ chatId: id, text, route, summarizer }, (made) => (id = made));
  const thread = () => chats.store.get().threads["chat-1"];
  const lines = () =>
    threadView(thread().rows, null, thread().plans).flatMap((m) => (m.kind === "switch" ? [m.text] : []));
  const requests = () => fake.named("provider_request").map((a) => JSON.parse(a.request.body));
  fake.provider.script = ["one", "two", "three"].map((name) => ({ pieces: [long(name)] }));
  for (const q of ["q1", "q2", "q3"]) await send(q);
  const before = structuredClone(thread().rows);
  const sentBefore = requests().length;
  return { fake, chats, send, thread, lines, before, later: () => requests().slice(sentBefore) };
}

describe("FR-CTX-03_04_17c_a_smaller_window_gets_a_summary_of_the_oldest_turns", () => {
  it("TC-CTX-003_warns_first_and_then_sums_up_only_the_oldest", async () => {
    const { fake, chats, send, thread, lines, before, later } = await setup();
    expect(chats.roomFor({ chatId: "chat-1", text: "q4", route: small })).toMatchObject({ messageCount: 4 });
    expect(chats.roomFor({ chatId: "chat-1", text: "q4", route: big })).toBeNull();

    // Not agreed to: nothing leaves, and nothing is cut.
    await send("q4", small);
    expect(later()).toEqual([]);
    expect(chats.store.get().notices["chat-1"]).toContain("ยาวเกินที่โมเดลนี้รับได้");

    fake.provider.script = [{ pieces: ["the summary"] }, { pieces: ["answer"] }];
    await send("q4", small, big);

    const [summing, asking] = later();
    expect([summing.model, asking.model]).toEqual(["big", "small"]);
    const sent = JSON.stringify(asking.messages);
    expect(sent).toMatch(/the summary.*q3.*three.*q4/s);
    expect(sent).not.toMatch(/q1|one word|q2|two word/);
    expect(thread().rows.slice(0, before.length)).toEqual(before);
    expect(lines()).toEqual(["สลับจาก big เป็น small · สรุปย่อข้อความเก่าสุด 4 ข้อความ · ฉบับเต็มอยู่ในประวัติ"]);
    expect(fake.named("usage_record_add").map((a) => a.record.kind)).toContain("summary");

    // The next question reuses it, and nothing is asked or summed up again.
    expect(chats.roomFor({ chatId: "chat-1", text: "q5", route: small })?.saved).toBeDefined();
    fake.provider.script = [{ pieces: ["again"] }];
    await send("q5", small);
    expect(later()).toHaveLength(3);
    expect(lines()).toHaveLength(1);
  });

  it("TC-CTX-004_TC-CTX-032_the_larger_model_gets_every_word_again", async () => {
    const { fake, send, thread, lines, before, later } = await setup();
    fake.provider.script = [{ pieces: ["the summary"] }, { pieces: ["answer"] }, { pieces: ["whole"] }];
    await send("q4", small, big);

    await send("q5", big);

    const sent = JSON.stringify(later().at(-1).messages);
    expect(sent).toMatch(/q1.*one word.*q2.*two word.*q3.*q5/s);
    expect(sent).not.toContain("the summary");
    expect(lines().at(-1)).toBe("สลับจาก small เป็น big · กลับมาใช้ต้นฉบับครบแล้ว");

    fake.provider.script = Array.from({ length: 4 }, () => ({ status: 500 }));
    await send("q6", big);
    expect(thread().rows.slice(0, before.length)).toEqual(before);
  });

  it("TC-CTX-031_a_failed_summary_sends_nothing_to_the_small_model", async () => {
    const { fake, send, thread, before, later } = await setup();
    fake.provider.script = Array.from({ length: 6 }, () => ({ status: 400 }));

    await send("q4", small, big);

    expect(later().filter((r) => r.model === "small")).toEqual([]);
    expect(thread().rows.slice(0, before.length)).toEqual(before);
    expect(thread().rows.at(-1)).toMatchObject({ status: "error", errorCode: "compaction_failed" });
    const last = threadView(thread().rows, null, []).at(-1);
    expect(last).toMatchObject({ kind: "ai", status: "failed", notice: FAILED });

    fake.provider.script = [{ pieces: ["the summary"] }, { pieces: ["answer"] }];
    await send("q4", small, big);
    expect(thread().rows.at(-1)).toMatchObject({ status: "complete" });
  });

  it("FR-CTX-03_a_stop_while_summing_up_ends_the_turn_and_sends_nothing", async () => {
    const { fake, chats, send, thread, later } = await setup();
    fake.provider.isHeld = true;
    const sending = send("q4", small, big);
    await expect.poll(() => later().length).toBe(1);
    expect(thread().notice).toContain("กำลังสรุปย่อ");
    chats.stop("chat-1", Date.now() + 1000);
    await sending;
    expect(later()).toHaveLength(1);
    expect(thread().live).toBeNull();
    expect(thread().rows.at(-1)).toMatchObject({ role: "assistant", status: "partial" });
    const trace = fake.named("turn_trace_save").at(-1)!.trace;
    expect(trace).toMatchObject({ status: "cancelled", destinations: ["localhost:11434 · Ollama"] });
  });

  it("FR-CONN-07_a_chat_kept_on_this_machine_is_not_summed_up_elsewhere", async () => {
    const { fake, send, later } = await setup();
    fake.provider.isLocalOnly = true;
    const cloud = { ...big, model: "cloud", dataRoute: "third_party" as const };
    fake.provider.script = [{ pieces: ["part"] }, { pieces: ["the summary"] }, { pieces: ["answer"] }];
    await send("q4", small, cloud);
    expect(later().map((r) => r.model)).toEqual(["small", "small", "small"]);
  });

  it("FR-CTX-03_an_approved_plan_goes_whole_and_the_summary_ends_at_a_stored_message", async () => {
    const { fake, chats, send, thread, later } = await setup();
    const parts = ["เป้าหมาย", "ไฟล์ที่จะแก้", "ขั้นตอน", "วิธีตรวจว่าเสร็จ", "ความเสี่ยง"];
    const plan = parts.map((part) => `## ${part}\n\n1. first step ${"plan ".repeat(300)}`).join("\n\n");
    fake.provider.script = [{ pieces: [plan] }, { pieces: [long("aside")] }];
    await chats.send({ chatId: "chat-1", text: "make a plan", route: big, job: { kind: "plan" } }, () => {});
    await send("aside?");
    const [doc] = thread().plans;
    const job = { kind: "approve", planId: doc.id } as const;
    expect(chats.roomFor({ chatId: "chat-1", text: "", route: small, job })).toMatchObject({ messageCount: 10 });

    fake.provider.script = [{ pieces: ["the summary"] }, { pieces: ["working"] }];
    await chats.approvePlan({ chatId: "chat-1", planId: doc.id, route: small, summarizer: big });

    expect(later().map((r) => r.model)).toEqual(["big", "big", "big", "small"]);
    const sent = JSON.stringify(later().at(-1).messages);
    expect(sent).toMatch(/the summary.*first step.*ดำเนินการต่อตามแผน/s);
    const { throughMessageId } = fake.named("compaction_save").at(-1)!.compaction;
    expect(thread().rows.map((m) => m.id)).toContain(throughMessageId);
    expect(thread().rows.at(-1)).toMatchObject({ status: "complete" });
  });

  it("FR-CTX-13_an_answer_made_again_says_that_the_summary_failed", async () => {
    const { fake, chats, thread, before } = await setup();
    fake.provider.script = Array.from({ length: 6 }, () => ({ status: 400 }));
    const questionId = before[4].id;
    const job = { kind: "regenerate", questionId } as const;
    await chats.send({ chatId: "chat-1", text: "", route: small, summarizer: big, job }, () => {});
    expect(thread().notice).toBe(FAILED);
    expect(thread().rows).toEqual(before);
  });

  it("FR-CTX-03_the_model_that_read_the_chat_sums_it_up_and_not_one_that_was_only_picked", async () => {
    const { fake, send, thread } = await setup();
    const choices = modelChoices([connection], { [connection.id]: runsHere("big", "small", "other") });
    const other = choices.find((c) => c.route.model === "other")!;
    fake.provider.script = Array.from({ length: 6 }, () => ({ status: 400 }));
    await send("q4", other.route);
    expect(thread().rows.at(-1)).toMatchObject({ modelLabel: "other", status: "error" });

    expect(summarizerOf(thread().rows, choices)?.route.model).toBe("big");
    const twin = { ...choices.find((c) => c.route.model === "big")!, id: "another account" };
    expect(summarizerOf(thread().rows, [...choices, twin])).toBeUndefined();
    expect(summarizerOf([], choices)).toBeUndefined();
  });
});
