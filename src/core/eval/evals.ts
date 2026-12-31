/** Runs of the evaluation sets as the Rust core keeps them (src-tauri/src/store/evals.rs). */
import type { Invoke } from "../secrets";
import type { Suite } from "./datasets";

/** One side of a case. */
export interface EvalAnswer {
  /** The share of the reference facts; `null`: the question failed, which is not a wrong answer. */
  score: number | null;
  errorCode: string | null;
  tokensIn: number;
  tokensOut: number;
  /** `null`: the price is unknown. */
  costUsdMicros: number | null;
  totalMs: number;
  isBrainUsed: boolean;
}
/** `base` is sent raw, or with everything; `tested` with Mini Brain, or with the selected context. */
export interface EvalCase {
  caseId: string;
  base: EvalAnswer;
  tested: EvalAnswer;
}
export interface NewEvalRun {
  suite: Suite;
  datasetVersion: string;
  caseCount: number;
  routeLabel: string;
  modelLabel: string;
}
export interface EvalRun extends NewEvalRun {
  id: string;
  startedAt: number;
  /** `null`: it did not get to the last question. */
  finishedAt: number | null;
  /** In the order they were asked. */
  cases: EvalCase[];
}

export function tauriEvals(invoke: Invoke) {
  return {
    begin: (run: NewEvalRun) => invoke("eval_run_begin", { run }) as Promise<string>,
    /** The id of a turn that Mini Brain can be asked about; it is in none of the user's chats. */
    question: (question: { memory: string[]; before: [string, string][]; text: string }) =>
      invoke("eval_question_begin", { question }) as Promise<string>,
    save: async (runId: string, evalCase: EvalCase) => void (await invoke("eval_case_save", { runId, case: evalCase })),
    end: async (runId: string) => void (await invoke("eval_run_end", { runId })),
    latest: (suite: Suite) => invoke("eval_run_latest", { suite }) as Promise<EvalRun | null>,
  };
}
export type Evals = ReturnType<typeof tauriEvals>;
