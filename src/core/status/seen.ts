import type { StatusEvent, WorkItem } from "./models";

/** FR-STAT-05: a finish seen while the item is open never shows the dot. */
export function applyStatusEvent(item: WorkItem, event: StatusEvent, isOpen: boolean): WorkItem {
  if (event.status === "done_unseen" && isOpen) return { ...item, status: "idle", seenAt: event.at };
  return { ...item, status: event.status };
}

export function markSeen(item: WorkItem, now: number): WorkItem {
  if (item.status !== "done_unseen") return item;
  return { ...item, status: "idle", seenAt: now };
}

export const countUnseen = (items: readonly WorkItem[]): number =>
  items.filter((item) => item.status === "done_unseen").length;

/** FR-STAT-01: resuming a paused item whose folder grant expired keeps the status and explains why. */
export function resumeItem(item: WorkItem, expiredFolder: string | null): { item: WorkItem; message: string | null } {
  if (expiredFolder === null) return { item: { ...item, status: "running" }, message: null };
  return {
    item,
    message: `ทำต่อไม่ได้ทันที: สิทธิ์โฟลเดอร์ ${expiredFolder} หมดอายุ — ให้สิทธิ์ใหม่ที่หน้า “โฟลเดอร์และสิทธิ์ไฟล์” แล้วกดทำต่อ`,
  };
}
