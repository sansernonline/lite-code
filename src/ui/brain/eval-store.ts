/** The run of an evaluation set that is going on. It goes on when its page is left. */
import type { Brain } from "../../core/brain/brain";
import { tauriEvals } from "../../core/eval/evals";
import { runEval, STOPPED, type EvalDeps, type EvalInput } from "../../core/eval/run";
import type { Suite } from "../../core/eval/datasets";
import type { Invoke } from "../../core/secrets";
import { appLog } from "../app-log";
import { createStore } from "../store";

export interface EvalState {
  running: { suite: Suite; count: number; total: number; isStopping?: boolean } | null;
  /** By set: why its last run ended early. */
  notices: Partial<Record<Suite, string>>;
}
const BROKEN = "รันชุดประเมินต่อไม่ได้ เพราะบันทึกผลลงเครื่องไม่สำเร็จ — ลองรันใหม่";
const NO_CASE = "รอบนี้หยุดก่อนจบข้อแรก จึงไม่มีผล — ถ้ามีผลแสดงอยู่ เป็นของรอบก่อน";

export function createEvalStore(invoke: Invoke, brain: Brain, deps: Omit<EvalDeps, "evals" | "brain" | "log">) {
  const evals = tauriEvals(invoke);
  const store = createStore<EvalState>({ running: null, notices: {} });
  let current: { controller: AbortController; ended: Promise<void> } | undefined;

  const run = async (input: EvalInput) => {
    const { suite, dataset } = input;
    let count = 0;
    const show = () => store.set({ running: { suite, count, total: dataset.cases.length } });
    const onCase = () => {
      count++;
      if (!input.signal.aborted) show();
    };
    store.set((s) => ({ notices: { ...s.notices, [suite]: "" } }));
    show();
    let notice: string | null;
    try {
      notice = await runEval(input, { ...deps, evals, brain, log: appLog }, onCase);
    } catch (error) {
      appLog.error("evaluation not kept", { code: String(error) });
      notice = BROKEN;
    }
    current = undefined;
    // The result itself says that a stopped run is not finished.
    const words = [notice !== STOPPED && notice, notice && !count && NO_CASE].filter(Boolean).join(" · ");
    store.set((s) => ({ running: null, notices: { ...s.notices, [suite]: words } }));
  };

  return {
    store,
    latest: evals.latest,
    /** One run at a time. */
    start(input: Omit<EvalInput, "signal">) {
      if (current) return;
      const controller = new AbortController();
      current = { controller, ended: Promise.resolve() };
      current.ended = run({ ...input, signal: controller.signal });
    },
    /** Resolves when its last write is done. */
    async stop() {
      if (!current) return;
      current.controller.abort();
      store.set((s) => ({ running: s.running && { ...s.running, isStopping: true } }));
      await current.ended;
    },
  };
}
