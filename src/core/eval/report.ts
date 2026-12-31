/** What a run of an evaluation set showed, and what it is too small to show. */
import { LEAST_CASES } from "./datasets";
import type { EvalAnswer, EvalRun } from "./evals";

export interface Spent {
  tokens: number;
  /** `null`: some price was unknown. */
  costUsdMicros: number | null;
}
/** Of the cases with two scores. */
export interface Side extends Spent {
  /** The average; `null` when there are none. */
  score: number | null;
  totalMs: number;
}

const sum = (numbers: number[]) => numbers.reduce((a, b) => a + b, 0);

function spentOn(answers: EvalAnswer[]): Spent {
  const costs = answers.map((a) => a.costUsdMicros);
  return {
    tokens: sum(answers.map((a) => a.tokensIn + a.tokensOut)),
    costUsdMicros: costs.includes(null) ? null : sum(costs as number[]),
  };
}
const sideOf = (scored: EvalAnswer[]): Side => ({
  ...spentOn(scored),
  score: scored.length ? sum(scored.map((a) => a.score!)) / scored.length : null,
  totalMs: sum(scored.map((a) => a.totalMs)),
});

export function reportOf({ suite, cases }: EvalRun) {
  const scored = cases.filter((c) => c.base.score !== null && c.tested.score !== null);
  const changes = scored.map((c) => c.tested.score! - c.base.score!);
  const base = sideOf(scored.map((c) => c.base));
  const tested = sideOf(scored.map((c) => c.tested));
  return {
    base,
    tested,
    /** By every stored case, also those without a score. */
    spent: spentOn(cases.flatMap((c) => [c.base, c.tested])),
    scoredCount: scored.length,
    failedCount: cases.length - scored.length,
    better: changes.filter((n) => n > 0).length,
    same: changes.filter((n) => n === 0).length,
    worse: changes.filter((n) => n < 0).length,
    /** Percentage points. */
    difference: scored.length ? (tested.score! - base.score!) * 100 : null,
    /** Of the scored ones. */
    brainCount: scored.filter((c) => c.tested.isBrainUsed).length,
    isEnough: scored.length >= LEAST_CASES[suite],
  };
}

export const unfinishedText = ({ cases, caseCount }: EvalRun) =>
  `รันชุดประเมินไม่จบ (ทำได้ ${cases.length} จาก ${caseCount} ข้อ) — ลองรันใหม่ ผลบางส่วนถูกเก็บไว้แล้ว`;

export const tooFewText = ({ suite }: EvalRun, scoredCount: number) =>
  `ยังสรุปผลไม่ได้ — ชุดนี้ต้องมีผลอย่างน้อย ${LEAST_CASES[suite]} ข้อ ตอนนี้มีคะแนนครบทั้งสองแบบ ${scoredCount} ข้อ`;
