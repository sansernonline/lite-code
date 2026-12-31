import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { withSummary, type Compaction } from "../context/compaction/plan";
import type { CanonicalMessage } from "../schema/content";
import { CLOSEST_NO_ROOM } from "../context/select/select";
import { assemble } from "./assemble";

const words = [
  ...["database", "holidays", "football", "invoices", "painting", "sculpture", "airplane", "keyboard"],
  ...["zucchini", "mountain", "elephant", "umbrella", "gigantic", "velocity", "pumpkin", "quartz"],
];
const said = (id: string, role: "user" | "assistant", text: string): CanonicalMessage => ({
  id,
  role,
  origin: role === "user" ? "user" : "model",
  blocks: [{ type: "text", text }],
});
/** Turns 1 to `turns`, each of `tokens` about its own word, and a question. */
const chat = (turns: number, tokens: number, question = "why so") => [
  ...words
    .slice(0, turns)
    .flatMap((word, i) => [
      said(`q${i + 1}`, "user", `ask ${word}`),
      said(`a${i + 1}`, "assistant", `${word} `.repeat((tokens * 4) / (word.length + 1))),
    ]),
  said("q", "user", question),
];
const summary = (id: string, throughMessageId: string, isByUser: boolean): Compaction => ({
  id,
  throughMessageId,
  messageCount: 12,
  summary: `summary ${id}`,
  isByUser,
  without: [],
});
const put = (messages: CanonicalMessage[], contextWindow: number | null, compactions: Compaction[] = []) => {
  const question = messages
    .at(-1)!
    .blocks.map((b) => (b.type === "text" ? b.text : ""))
    .join("");
  return assemble(messages, { contextWindow, question, compactions, keep: [] });
};
const questions = (messages: readonly CanonicalMessage[]) => messages.filter((m) => m.role === "user").map((m) => m.id);
const NOTHING_SHARED = "ไม่มีเนื้อหาตรงกับคำถาม";
const NO_ROOM = "ใส่ไม่พอ: รวมกับรายการที่ส่งแล้วเกิน 12,000 โทเค็น";

describe("FR-CTX-14_17_a_saved_summary_stays_in_use_when_the_turns_after_it_outgrow_the_window", () => {
  it.each([true, false])("goes with the turns picked after it (by the user: %s)", (isByUser) => {
    const { messages, plan, dropped } = put(chat(16, 2_500), 32_000, [summary("S", "a6", isByUser)]);

    expect(plan?.saved?.id).toBe("S");
    const sent = withSummary(messages, plan!.count, plan!.saved!.summary);
    expect(questions(sent)).toEqual(["summary", "q14", "q15", "q16", "q"]);
    expect(dropped.map((t) => t.id)).toEqual(["q7", "q8", "q9", "q10", "q11", "q12", "q13"]);
  });

  it("is what a new summary starts from in a window of 8,000", () => {
    const { plan, messages } = put(chat(12, 2_000), 8_000, [summary("S", "a6", true)]);

    expect(plan?.saved).toBeUndefined();
    expect(plan?.base?.id).toBe("S");
    expect(messages.slice(0, 12).map((m) => m.id)).toEqual(
      chat(6, 1)
        .slice(0, 12)
        .map((m) => m.id),
    );
  });
});

describe("FR-CTX-17_18_the_most_related_turn_goes_and_the_reasons_are_true", () => {
  it("TC-CTX-019_sends_the_turn_the_question_is_about_also_above_the_budget", () => {
    const { messages, dropped } = put(chat(9, 2_900, "change the holidays list"), null);

    expect(questions(messages)).toEqual(["q1", "q2", "q7", "q8", "q9", "q"]);
    expect(dropped.map((t) => t.reason)).toEqual([NOTHING_SHARED, NOTHING_SHARED, NOTHING_SHARED, NOTHING_SHARED]);
  });

  it("says of a related turn left out that it did not fit beside the rest", () => {
    // As close to both, so the newer one goes.
    const { messages, dropped } = put(chat(9, 2_900, "holidays football"), null);

    expect(questions(messages)).toContain("q3");
    expect(dropped.find((t) => t.id === "q2")?.reason).toBe(NO_ROOM);
  });
});

describe("FR-CTX-17_a_long_turn_does_not_win_by_its_length", () => {
  const log =
    "the function returns another value when this step fails so please continue and thanks for what it should print ";
  const thaiLog = "ระบบนี้ทำงานต่อได้เลยครับ แก้ไขไฟล์แล้วขอบคุณมาก ช่วยตรวจส่วนถัดไปด้วยนะครับ ";
  /** A log of over 30,000 tokens, a short turn on invoices, and three more. */
  const withLog = (line: string, question: string) => [
    ...[said("q1", "user", "hello"), said("a1", "assistant", "hi")],
    ...[said("log", "user", "read the build log"), said("a-log", "assistant", line.repeat(1_300))],
    ...[said("invoice", "user", "fix the invoice total"), said("a-invoice", "assistant", "invoice total ".repeat(200))],
    ...["x", "y", "z"].flatMap((id) => [said(id, "user", `topic ${id}`), said(`a-${id}`, "assistant", "report")]),
    said("q", "user", question),
  ];

  it("sends the short turn the question is about and not the log beside it", () => {
    const { messages, dropped } = put(withLog(log, "what does the invoice total print when this fails"), 200_000);

    expect(questions(messages)).toEqual(["q1", "invoice", "x", "y", "z", "q"]);
    expect(dropped.map((t) => [t.id, t.reason])).toEqual([["log", NO_ROOM]]);
  });

  it("does not call the log the closest when a turn that was sent matches the question better", () => {
    const { messages, dropped } = put(withLog(log, "what does topic x print"), 200_000);

    expect(questions(messages)).toContain("x");
    expect(dropped.find((t) => t.id === "log")?.reason).toBe(NO_ROOM);
  });

  it("gives the closest turn left out the reason the core looks for", () => {
    const rust = readFileSync(new URL("../../../src-tauri/src/store/working_context.rs", import.meta.url), "utf8");

    expect(rust).toContain(`"${CLOSEST_NO_ROOM}"`);
  });

  it.each([
    ["thanks, please continue", log],
    ["ขอบคุณครับ ทำต่อได้เลย", thaiLog],
  ])("does not send the log for small talk: %s", (question, line) => {
    const { messages, dropped } = put(withLog(line, question), 200_000);

    expect(questions(messages)).not.toContain("log");
    expect(dropped.find((t) => t.id === "log")?.reason).toBe(CLOSEST_NO_ROOM);
  });
});
