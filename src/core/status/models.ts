/** FR-STAT-01. Wire names match DATA-DICTIONARY `work_status` and API-SPEC `WorkStatus`. */
export const WORK_STATUSES = [
  "idle",
  "queued",
  "brain_processing",
  "running",
  "awaiting_decision",
  "awaiting_approval",
  "blocked_external",
  "done_unseen",
  "done_with_notes",
  "failed",
  "stopped_by_user",
  "paused",
] as const;
export type WorkStatus = (typeof WORK_STATUSES)[number];

/** DATA-DICTIONARY `pending_kind`. */
export const PENDING_KINDS = ["command_approval", "write_approval", "question", "conflict"] as const;
export type PendingKind = (typeof PENDING_KINDS)[number];

export const PENDING_SOURCES = ["chat", "loop", "swarm"] as const;
export type PendingSource = (typeof PENDING_SOURCES)[number];

export type PendingOutcome = "allow" | "deny";

/** Times are Unix epoch milliseconds (DATA-DICTIONARY section on time). */
export interface WorkItem {
  id: string;
  parentId: string | null;
  status: WorkStatus;
  seenAt: number | null;
}

export interface StatusEvent {
  workItemId: string;
  status: WorkStatus;
  at: number;
}

export interface PendingDecision {
  id: string;
  workItemId: string;
  source: PendingSource;
  kind: PendingKind;
  /** FR-EXEC-04 risk level, 0 to 3. */
  risk: number;
  usesNetwork: boolean;
  touchesOutsideFolder: boolean;
  waitingSince: number;
  resolvedAt: number | null;
  outcome: PendingOutcome | null;
}
