/** One call of the model, to its result. It always has one, so the stored chat stays sendable. */
import { STOPPED_BY_USER, type Approvals } from "./approvals";
import type { ResultState } from "../schema/content";
import type { ToolCall, ToolOrigin, ToolOutcome, Tools } from "./commands";

export interface CallResult {
  text: string;
  origin: ToolOrigin;
  state: ResultState;
  page?: string;
}

// Part of core's `already_decided` sentence for an approval.
export const APPROVED_ALREADY = "(อนุญาตเมื่อ ";
export const STOPPED_MIDWAY = "ผู้ใช้หยุดงานรอบนี้ระหว่างที่เครื่องมือกำลังทำงาน — อาจทำไปแล้ว ให้ตรวจก่อนสั่งซ้ำ";
const CUT_NOTE = "\n(ผลยาวเกินเพดาน จึงถูกตัด)";

/** A call that was not let run. */
export const refusedCall = (text: string): CallResult => ({ origin: "tool_result", text, state: "refused" });
const failedCall = (text: string): CallResult => ({ origin: "tool_result", text, state: "failed" });
const unknownCall = (text: string): CallResult => ({ origin: "tool_result", text, state: "unknown" });

function resultOf(outcome: ToolOutcome): CallResult {
  if (outcome.state === "denied") {
    const { message, page } = outcome;
    return { ...refusedCall(message), ...(page && { page }) };
  }
  if (outcome.state !== "done") return refusedCall(STOPPED_BY_USER);
  const { origin, content, truncated, isError, unfinished, exitCode, page } = outcome.result;
  const ended = isError || exitCode ? "failed" : "done";
  const state = unfinished ? "unknown" : ended;
  return { origin, text: truncated ? content + CUT_NOTE : content, state, ...(page && { page }) };
}

export async function runCall(
  call: ToolCall,
  { tools, approvals, onWait }: { tools: Tools; approvals: Approvals; onWait?: () => void },
  signal: AbortSignal,
): Promise<CallResult> {
  if (signal.aborted) return refusedCall(STOPPED_BY_USER);
  const reject = (pendingId: string) => approvals.decide(pendingId, "reject", "this_call");
  let pendingId: string | undefined;

  const answered = tools.call(call).then((outcome) => {
    if (outcome.state !== "awaiting_approval") return outcome;
    // Stopped while core was opening the request: nothing may be left waiting.
    if (signal.aborted) return reject(outcome.pendingId);
    pendingId = outcome.pendingId;
    onWait?.();
    return approvals.wait(pendingId);
  });

  let abort = () => {};
  const stopped = new Promise<null>((resolve) => {
    abort = () => resolve(null);
    signal.addEventListener("abort", abort, { once: true });
  });
  try {
    const outcome = await Promise.race([answered, stopped]);
    if (outcome) return resultOf(outcome);
    answered.catch(() => {});
    if (!pendingId) {
      tools.stopLook(call).catch(() => {});
      return unknownCall(STOPPED_MIDWAY);
    }
    // The stop may have cancelled it in core first, which then refuses the reject.
    const held = pendingId;
    const mayHaveRun = await reject(held).then(
      () => false,
      // Core may have let it go before its event got here; its refusal then says "approved".
      (refusal) => approvals.isApproved(held) || String(refusal).includes(APPROVED_ALREADY),
    );
    return mayHaveRun ? unknownCall(STOPPED_MIDWAY) : refusedCall(STOPPED_BY_USER);
  } catch (error) {
    return failedCall(`เรียกเครื่องมือไม่สำเร็จ (${String(error)}) — ลองใหม่`);
  } finally {
    signal.removeEventListener("abort", abort);
  }
}
