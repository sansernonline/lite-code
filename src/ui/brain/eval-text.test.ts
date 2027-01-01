import { expect, test } from "vitest";
import type { EvalAnswer, EvalRun } from "../../core/eval/evals";
import { reportOf } from "../../core/eval/report";
import {
  answerText,
  ASSUMED,
  isBrainPicking,
  lookedText,
  noBrainText,
  offFunctionsText,
  pickedText,
  resultText,
} from "./eval-text";

const answer = (score: number | null, isBrainUsed = false): EvalAnswer => ({
  score,
  errorCode: score === null ? "rate_limited" : null,
  tokensIn: 1,
  tokensOut: 1,
  costUsdMicros: 1,
  totalMs: 1,
  isBrainUsed,
});
const reportWith = (isBrainUsed: boolean) =>
  reportOf({
    suite: "brain",
    cases: [{ caseId: "a", base: answer(0), tested: answer(1, isBrainUsed) }],
  } as unknown as EvalRun);

test("FR-BRAIN-14_a_run_that_mini_brain_never_looked_at_concludes_nothing", () => {
  const text = resultText("brain", reportWith(false));

  expect(text).toContain("ยังสรุปไม่ได้");
  expect(text).not.toMatch(/ดีขึ้น|แย่ลง|จุดเปอร์เซ็นต์/);
  expect(resultText("brain", reportWith(true))).toContain("ดีขึ้น 1 ข้อ");
  // Mini Brain has no part in the other set.
  expect(resultText("context", reportWith(false))).toContain("ดีขึ้น 1 ข้อ");
});

test("FR-BRAIN-14_a_failed_question_is_told_in_plain_words", () => {
  expect(answerText(answer(null))).toBe("ถามไม่สำเร็จ (ปลายทางจำกัดความถี่)");
  expect(answerText({ ...answer(null), errorCode: "something_new" })).toBe("ถามไม่สำเร็จ (สาเหตุอื่น)");
});

test("FR-BRAIN-14_only_questions_that_were_not_looked_at_are_said_to_go_as_they_were", () => {
  expect(lookedText(2, 3)).toContain("ข้อที่เหลือ");
  expect(lookedText(3, 3)).not.toContain("ข้อที่เหลือ");
  expect(lookedText(3, 3)).toContain("อาจปรับคำถามก่อนส่ง");
  expect(lookedText(0, 3)).not.toContain("อาจปรับ");
});

test("FR-BRAIN-14_without_a_usable_model_the_page_says_what_to_do", () => {
  expect(noBrainText("found", false)).toBeNull();
  expect(noBrainText("none", false)).toContain("เลือกโมเดล");
  expect(noBrainText("looking", false)).toContain("กำลังอ่าน");
  expect(noBrainText("found", true)).toContain("กุญแจ");
});

test("FR-BRAIN-03_14_a_comparison_needs_the_functions_that_look_at_a_question", () => {
  const on = { intent: true, rewrite: true, route: true, memory: true, risk: true, context: false };

  expect(offFunctionsText(on)).toBeNull();
  expect(offFunctionsText({ ...on, rewrite: false, route: false })).toContain("ปิด “เกลาคำถาม” และ “เลือกเส้นทาง” ไว้");
  expect(offFunctionsText({ ...on, intent: false })).toContain("ปิด “แยกแยะเจตนา” ไว้");
  // The questions of the set run no command, and no notes are taken from them.
  expect(offFunctionsText({ ...on, memory: false, risk: false })).toBeNull();
});

test("FR-BRAIN-14_the_estimate_says_that_a_question_may_be_asked_twice", () => {
  expect(ASSUMED).toContain("ถามซ้ำอีกหนึ่งครั้ง");
});

test("FR-BRAIN-03_FR-CTX-19_the_page_says_whether_mini_brain_had_a_part_in_the_selection", () => {
  expect(pickedText(0, 35)).toContain("ระบบคัดเองทั้งหมด");
  expect(pickedText(30, 35)).toContain("30 จาก 35 ข้อ");
  const functions = { intent: true, rewrite: true, route: true, memory: true, risk: true, context: true };
  expect(isBrainPicking({ enabled: true, functions })).toBe(true);
  expect(isBrainPicking({ enabled: false, functions })).toBe(false);
  expect(isBrainPicking({ enabled: true, functions: { ...functions, intent: false } })).toBe(false);
  expect(isBrainPicking({ enabled: true, functions: { ...functions, context: false } })).toBe(false);
});
