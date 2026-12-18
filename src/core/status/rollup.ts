import type { WorkStatus } from "./models";

/** FR-STAT-06, most urgent first. The first five are the documented order; approval ranks with decision. */
const URGENCY: readonly WorkStatus[] = [
  "awaiting_approval",
  "awaiting_decision",
  "failed",
  "blocked_external",
  "running",
  "brain_processing",
  "done_unseen",
  "done_with_notes",
  "paused",
  "queued",
  "stopped_by_user",
  "idle",
];

export function rollUp(children: readonly WorkStatus[]): WorkStatus {
  return URGENCY.find((status) => children.includes(status)) ?? "idle";
}

/** D88: one word per chat row. Statuses outside the four show nothing. */
export function rowStatusText(status: WorkStatus): string | null {
  switch (status) {
    case "running":
    case "brain_processing":
      return "กำลังทำ";
    case "awaiting_approval":
      return "รออนุมัติ";
    case "awaiting_decision":
      return "รอคุณตอบ";
    case "done_unseen":
      return "เสร็จ ยังไม่ได้ดู";
    case "failed":
      return "ล้มเหลว";
    default:
      return null;
  }
}
