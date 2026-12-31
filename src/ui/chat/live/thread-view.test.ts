import { describe, expect, it } from "vitest";
import type { StoredMessage } from "../../../core/chat/history";
import { messageStats } from "../logic/message-stats";
import { threadView, withoutResent } from "./thread-view";

const answer = (patch: Partial<StoredMessage>): StoredMessage => ({
  id: "a",
  role: "assistant",
  origin: "model",
  contentJson: '[{"type":"text","text":"ครึ่ง"}]',
  status: "partial",
  createdAt: 0,
  modelLabel: "m",
  turnStatus: "error",
  errorCode: "stream_cut",
  usage: null,
  ...patch,
});
const only = (patch: Partial<StoredMessage>) => {
  const [message] = threadView([answer(patch)], null);
  if (message.kind !== "ai") throw new Error("not an answer");
  return message;
};

describe("FR-UI-06_TC-UI-048_13b_a_stored_answer_says_what_happened_to_it", () => {
  it.each([
    [{}, "stream_dropped", "การเชื่อมต่อหลุด", "ลองต่อ"],
    [{ turnStatus: "cancelled" as const, errorCode: null }, "stopped", "หยุดตามที่คุณสั่ง", null],
    [{ errorCode: "interrupted" }, "stream_dropped", "ปิดระหว่างรับคำตอบ", "ลองต่อ"],
    [{ status: "error" as const, contentJson: "[]", errorCode: "auth" }, "failed", "ปลายทางปฏิเสธคำขอ", "ลองใหม่"],
  ])("%j", (patch, status, words, retry) => {
    const message = only(patch);

    expect(message.status).toBe(status);
    expect(message.notice).toContain(words);
    expect(message.retryLabel).toBe(retry);
    expect(message.notice).not.toContain("undefined");
  });

  it("shows an unknown price as unknown, never as zero", () => {
    const usage = { tokensIn: 10, tokensOut: 5, estimated: false, costUsdMicros: null, ttftMs: null, totalMs: 1000 };

    const stats = messageStats(only({ status: "complete", usage }), { currency: "THB", fxRate: 36 });

    expect(stats.text).toContain("ไม่ทราบราคา");
    expect(stats.text).not.toContain("฿0.00");
    expect(stats.text).not.toContain("TTFT");
  });

  it.each([
    [100, "≈ <฿0.01"],
    [0, "≈ ฿0.00"],
  ])("shows a cost of %i micro US dollars as %s", (costUsdMicros, text) => {
    const usage = { tokensIn: 10, tokensOut: 5, estimated: false, costUsdMicros, ttftMs: null, totalMs: 1000 };

    const stats = messageStats(only({ status: "complete", usage }), { currency: "THB", fxRate: 36 });

    expect(stats.text).toContain(text);
  });
});

describe("FR-TOOL-06_a_call_without_a_result", () => {
  const contentJson = '[{"type":"tool_use","id":"c1","name":"fs_read","input":{"path":"a.txt"}}]';

  it.each([
    ["running", "open"],
    ["done", "lost"],
    ["cancelled", "lost"],
  ] as const)("in a %s turn is %s", (turnStatus, state) => {
    const message = only({ contentJson, turnStatus, status: "complete", errorCode: null });

    expect(message.calls?.map((call) => call.state)).toEqual([state]);
  });
});

describe("FR-EXEC-16_a_stop_before_the_model_was_asked", () => {
  const NOT_SENT = "คุณกดหยุดก่อน ข้อความนี้ยังไม่ได้ส่งให้โมเดล";
  const unsent = { contentJson: "[]", turnStatus: "cancelled" as const, errorCode: null };

  it("says so and offers to send again", () => {
    expect(only(unsent)).toMatchObject({ status: "stopped", notice: NOT_SENT, retryLabel: "ส่งใหม่" });
  });

  it("does not say so of an answer whose request left, which has a usage record", () => {
    const usage = { tokensIn: 1, tokensOut: 0, estimated: true, costUsdMicros: 0, ttftMs: null, totalMs: 1 };

    expect(only({ ...unsent, usage }).kind).toBe("ai");
    expect(only({ ...unsent, usage })).not.toMatchObject({ notice: NOT_SENT });
  });

  const question = (id: string, text: string) =>
    answer({ id, role: "user", origin: "user", contentJson: JSON.stringify([{ type: "text", text }]) });

  it("shows the question once after it was sent again", () => {
    const rows = [question("q1", "หนึ่ง"), answer({ ...unsent, id: "a1" }), question("q2", "หนึ่ง")];

    expect(withoutResent(rows).map((m) => m.id)).toEqual(["q2"]);
    expect(threadView(rows, null).filter((m) => m.kind === "me")).toHaveLength(1);
  });

  it("FR-CTX-03_shows_and_sends_the_question_once_after_a_summary_failed_and_it_was_tried_again", () => {
    const failed = answer({ ...unsent, id: "a1", turnStatus: "error", errorCode: "compaction_failed" });

    expect(withoutResent([question("q1", "หนึ่ง"), failed, question("q2", "หนึ่ง")]).map((m) => m.id)).toEqual(["q2"]);
  });

  it("keeps an unsent question when another one follows it", () => {
    const rows = [question("q1", "หนึ่ง"), answer({ ...unsent, id: "a1" }), question("q2", "สอง")];

    expect(withoutResent(rows)).toHaveLength(3);
  });

  it("FR-CTX-01_a_chat_that_holds_only_a_question_can_be_sent_on", () => {
    expect(withoutResent([question("q1", "หนึ่ง"), question("q2", "หนึ่ง")])).toHaveLength(2);
  });
});

describe("FR-CTX-09_a_question_typed_again_after_a_stop_before_sending", () => {
  const block = { type: "attachment", attachmentId: "f", name: "a.txt", mime: "text/plain", tokens: 1 };
  const words = { type: "text", text: "q" };
  const question = (id: string, blocks: object[]) =>
    answer({ id, role: "user", origin: "user", contentJson: JSON.stringify(blocks) });
  const unsent = answer({ turnStatus: "cancelled", errorCode: null, contentJson: "[]" });
  const idsOf = (rows: StoredMessage[]) => withoutResent(rows).map((m) => m.id);

  it("keeps_the_first_question_when_its_file_is_not_with_the_second", () => {
    expect(idsOf([question("q1", [block, words]), unsent, question("q2", [words])])).toEqual(["q1", "a", "q2"]);
  });

  it("is_there_once_when_the_file_came_along", () => {
    expect(idsOf([question("q1", [block, words]), unsent, question("q2", [block, words])])).toEqual(["q2"]);
  });
});
