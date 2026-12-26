import { describe, expect, it } from "vitest";
import type { StoredMessage } from "../../../core/chat/history";
import { messageStats } from "../logic/message-stats";
import { threadView } from "./thread-view";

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
