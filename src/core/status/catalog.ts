import type { WorkStatus } from "./models";

export interface StatusDef {
  name: WorkStatus;
  /** Name of a custom property in src/styles/tokens.css, without the leading `--`. */
  colorToken: string;
  shape: string;
  label: string;
  animated: boolean;
}

const def = (name: WorkStatus, colorToken: string, shape: string, label: string, animated = false): StatusDef => ({
  name,
  colorToken,
  shape,
  label,
  animated,
});

/** FR-STAT-01: the one catalog every screen reads. FR-STAT-03: only work the system is doing moves. */
export const STATUS_CATALOG: Record<WorkStatus, StatusDef> = {
  idle: def("idle", "ink-3", "circle-outline", "ว่าง"),
  queued: def("queued", "ink-2", "clock", "รอคิว"),
  brain_processing: def("brain_processing", "c-info", "brain", "Mini Brain กำลังประมวลผล", true),
  running: def("running", "c-info", "spinner", "กำลังทำงาน", true),
  awaiting_decision: def("awaiting_decision", "c-warn-ink", "question", "รอการตัดสินใจ"),
  awaiting_approval: def("awaiting_approval", "c-warn-ink", "hand", "รออนุมัติคำสั่ง"),
  blocked_external: def("blocked_external", "c-err-ink", "link-broken", "ติดขัดจากภายนอก"),
  done_unseen: def("done_unseen", "c-ok-ink", "dot-solid", "เสร็จ ยังไม่ได้เปิดดู"),
  done_with_notes: def("done_with_notes", "c-ok-ink", "check-note", "เสร็จ มีข้อสังเกต"),
  failed: def("failed", "c-err-ink", "cross-octagon", "ล้มเหลว"),
  stopped_by_user: def("stopped_by_user", "ink-2", "square-stop", "หยุดโดยผู้ใช้"),
  paused: def("paused", "ink-3", "pause-bars", "หยุดชั่วคราว"),
};

/** FR-STAT-10 / NFR-USE-05: reduced motion drops movement only; shape and label still tell statuses apart. */
export function statusDisplay(status: WorkStatus, options: { reducedMotion: boolean }): StatusDef {
  const def = STATUS_CATALOG[status];
  return { ...def, animated: def.animated && !options.reducedMotion };
}
