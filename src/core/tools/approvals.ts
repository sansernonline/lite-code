/** Where a running turn waits for the user's answer to a request the core holds. */
import type { ApprovalScope, ToolOutcome, Tools } from "./commands";

export const STOPPED_BY_USER = "ผู้ใช้หยุดงานรอบนี้ จึงไม่ได้ทำ";

// An answer can arrive before the turn asks for it; only the latest ones are worth keeping.
const KEEP_EARLY = 100;

export function createApprovals(tools: Pick<Tools, "decide">) {
  const waiting = new Map<string, (outcome: ToolOutcome) => void>();
  const early = new Map<string, ToolOutcome>();
  const approved = new Set<string>();

  function settle(pendingId: string, outcome: ToolOutcome) {
    const resolve = waiting.get(pendingId);
    if (resolve) {
      waiting.delete(pendingId);
      return resolve(outcome);
    }
    early.set(pendingId, outcome);
    if (early.size > KEEP_EARLY) early.delete(early.keys().next().value!);
  }

  return {
    wait(pendingId: string) {
      const outcome = early.get(pendingId);
      if (!outcome) return new Promise<ToolOutcome>((resolve) => waiting.set(pendingId, resolve));
      early.delete(pendingId);
      return Promise.resolve(outcome);
    },
    /** Core approved it itself: the setting it asked under changed. */
    allowed(pendingId: string) {
      approved.add(pendingId);
      if (approved.size > KEEP_EARLY) approved.delete(approved.keys().next().value!);
    },
    /** What core brought back for a request it let go by itself. */
    answered: settle,
    /** Only an approval lets a request run, and this is the one way to give one. */
    isApproved: (pendingId: string) => approved.has(pendingId),
    async decide(pendingId: string, decision: "approve" | "reject", scope: ApprovalScope) {
      if (decision === "approve") this.allowed(pendingId);
      const { outcome } = await tools.decide(pendingId, decision, scope);
      settle(pendingId, outcome);
      return outcome;
    },
    /** The core cancelled it (emergency stop). */
    cancel(pendingId: string) {
      if (!early.has(pendingId)) settle(pendingId, { state: "denied", message: STOPPED_BY_USER });
    },
  };
}
export type Approvals = ReturnType<typeof createApprovals>;
