import type { PendingDecision, PendingOutcome } from "./models";

const APPROVAL_KINDS = new Set(["command_approval", "write_approval"]);
const OUTCOME_LABEL: Record<PendingOutcome, string> = { allow: "อนุญาต", deny: "ไม่อนุญาต" };

const isOpen = (p: PendingDecision) => p.resolvedAt === null;
const isApproval = (p: PendingDecision) => APPROVAL_KINDS.has(p.kind);

/** FR-STAT-08: every source in one list, longest wait first. */
export function pendingList(decisions: readonly PendingDecision[]): PendingDecision[] {
  return decisions.filter(isOpen).sort((a, b) => a.waitingSince - b.waitingSince);
}

/** D87: one counting rule. Only permission requests count; questions and conflicts do not. */
export function pendingSummary(decisions: readonly PendingDecision[], workItemIds?: readonly string[]) {
  const open = pendingList(decisions)
    .filter(isApproval)
    .filter((p) => !workItemIds || workItemIds.includes(p.workItemId));
  return { count: open.length, oldestWaitingSince: open[0]?.waitingSince ?? null, first: open[0] ?? null };
}

/** FR-STAT-04: the wait counter runs until someone decides. */
export const waitingSeconds = (p: PendingDecision, now: number): number =>
  Math.floor(((p.resolvedAt ?? now) - p.waitingSince) / 1000);

function clock(at: number): string {
  const d = new Date(at);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

export function alreadyDecidedMessage(p: PendingDecision): string {
  return `รายการนี้ตัดสินไปแล้ว (${OUTCOME_LABEL[p.outcome ?? "allow"]} เมื่อ ${clock(p.resolvedAt ?? 0)})`;
}

export type DecideResult = { ok: true; decision: PendingDecision } | { ok: false; message: string };

export function decide(p: PendingDecision, outcome: PendingOutcome, now: number): DecideResult {
  if (!isOpen(p)) return { ok: false, message: alreadyDecidedMessage(p) };
  return { ok: true, decision: { ...p, resolvedAt: now, outcome } };
}

/** FR-STAT-08 batch: risk level 1, no network, no file outside the folder. */
export function batchApprovable(decisions: readonly PendingDecision[]): PendingDecision[] {
  return pendingList(decisions).filter(
    (p) => isApproval(p) && p.risk === 1 && !p.usesNetwork && !p.touchesOutsideFolder,
  );
}

/** One audit entry per batch (FR-OBS-09). Items decided elsewhere meanwhile are skipped with a message; open items outside the batch rule are never approved here. */
export function approveBatch(decisions: readonly PendingDecision[], ids: readonly string[], now: number) {
  const approved: PendingDecision[] = [];
  const alreadyDecided: { id: string; message: string }[] = [];
  const notEligible: string[] = [];
  const eligible = new Set(batchApprovable(decisions).map((p) => p.id));
  for (const p of decisions.filter((d) => ids.includes(d.id))) {
    if (isOpen(p) && !eligible.has(p.id)) {
      notEligible.push(p.id);
      continue;
    }
    const result = decide(p, "allow", now);
    if (result.ok) approved.push(result.decision);
    else alreadyDecided.push({ id: p.id, message: result.message });
  }
  const approvedIds = approved.map((p) => p.id);
  return { approved, alreadyDecided, notEligible, audit: { kind: "batch_approve" as const, approvedIds, at: now } };
}
