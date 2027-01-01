/** What the jobs page and the rail say of each chat, from the same facts. */
import type { QueueCount } from "../../core/chat/queue";
import type { WorkStatus } from "../../core/status/models";
import type { Round } from "../chat/live/chat-store";

export interface Job {
  chatId: string;
  title: string;
  status: WorkStatus;
  /** Left out for a chat that only has a request waiting, and in the preview. */
  round?: Round;
  say: string;
  also?: string;
}

/** Most in need of the user first; a finish already read is `idle` and goes last. */
const ORDER: readonly WorkStatus[] = [
  "awaiting_approval",
  "awaiting_decision",
  "failed",
  "blocked_external",
  "running",
  "brain_processing",
  "queued",
  "done_unseen",
  "done_with_notes",
  "paused",
  "stopped_by_user",
  "idle",
];

export function statusOfRound(isWaiting: boolean, round: Round | undefined): WorkStatus {
  if (isWaiting) return "awaiting_approval";
  if (!round) return "idle";
  if (round.state === "running" && round.isDeciding) return "awaiting_decision";
  if (round.state === "done") return round.isSeen ? "idle" : "done_unseen";
  return ({ running: "running", failed: "failed", stopped: "stopped_by_user" } as const)[round.state];
}

const STILL_WORKS = "ถึงตาคุณ · งานในแชตอื่นไม่ถูกหยุด และแชตนี้ยังเปิดอ่านได้";

function sayDone({ notice, isSeen }: Round) {
  if (notice) return `${notice} — ${isSeen ? "คุณเปิดอ่านแล้ว" : "ถึงตาคุณเปิดอ่าน"}`;
  return isSeen ? "ตอบเสร็จแล้ว คุณเปิดอ่านแล้ว — จะสั่งต่อก็ได้" : "ตอบเสร็จแล้ว — ถึงตาคุณเปิดอ่าน";
}

function sayRound(round: Round): Pick<Job, "say" | "also"> {
  const { state, notice, storeNotice } = round;
  const also = storeNotice || undefined;
  if (state === "running" && round.isDeciding)
    return { say: "Mini Brain ปรับข้อความให้แล้ว — ถึงตาคุณเลือกว่าจะส่งแบบไหน" };
  if (state === "running") {
    const doing = round.isPreparing ? "กำลังเตรียมข้อความ ยังไม่ได้ส่งให้โมเดล" : "โมเดลกำลังตอบ";
    return { say: `${doing} — คุณยังไม่ต้องทำอะไร` };
  }
  if (state === "done") return { say: sayDone(round), also };
  if (state === "stopped") return { say: `${notice || "หยุดตามที่คุณสั่ง"} — เปิดแชตเพื่อสั่งต่อได้`, also };
  const reason = notice || "คำตอบไม่สำเร็จ";
  // Without a code nothing reached the account, so it is not named.
  const say = round.errorCode ? `คำตอบจากบัญชี ${round.account} ไม่สำเร็จ: ${reason}` : reason;
  return { say, also: [storeNotice, STILL_WORKS].filter(Boolean).join(" · ") };
}

function sayOf(requests: readonly string[], round: Round | undefined) {
  if (!requests.length) return sayRound(round!);
  const more = requests.length > 1 ? ` และอีก ${requests.length - 1} คำขอ` : "";
  return { say: `ถึงตาคุณ — มีคำขอ “${requests[0]}”${more} รอให้อนุญาตหรือไม่อนุญาต` };
}

export function jobsOf(
  chats: readonly { id: string; title: string }[],
  rounds: Readonly<Record<string, Round>>,
  requests: readonly { conversationId: string; title: string }[],
): Job[] {
  const jobs = chats.flatMap(({ id, title }) => {
    const waiting = requests.filter((r) => r.conversationId === id).map((r) => r.title);
    const round = rounds[id];
    if (!round && !waiting.length) return [];
    const status = statusOfRound(waiting.length > 0, round);
    return [{ chatId: id, title, status, round, ...sayOf(waiting, round) }];
  });
  return byUrgency(jobs);
}

/**
 * The chats with messages waiting and no job card of their own: after a restart, that is every one.
 * In the order of the list, then those older than it.
 */
export function queuedOnly(
  chats: readonly { id: string; title: string }[],
  jobs: readonly Job[],
  counts: Readonly<Record<string, QueueCount>>,
) {
  const shown = new Set(jobs.map((job) => job.chatId));
  const titles = new Map(chats.map(({ id, title }) => [id, title]));
  const listed = chats.flatMap(({ id }) => (counts[id] ? [id] : []));
  const older = Object.keys(counts).filter((id) => !titles.has(id));
  return [...listed, ...older].flatMap((chatId) => {
    const count = counts[chatId];
    const title = titles.get(chatId) ?? count.title;
    return title === undefined || shown.has(chatId) ? [] : [{ chatId, title, count }];
  });
}

/** Newest first among equals. */
export const byUrgency = (jobs: Job[]) =>
  jobs.sort(
    (a, b) =>
      ORDER.indexOf(a.status) - ORDER.indexOf(b.status) || (b.round?.startedAt ?? 0) - (a.round?.startedAt ?? 0),
  );

/** The preview has no rounds, only the status of each sample chat. */
const SAMPLE_SAYS: Partial<Record<WorkStatus, string>> = {
  awaiting_approval: "ถึงตาคุณ — มีคำขอรอให้อนุญาตหรือไม่อนุญาต",
  awaiting_decision: "ถึงตาคุณ — มีคำถามรอคำตอบ",
  failed: "ทำไม่สำเร็จ — ถึงตาคุณเปิดดู",
  blocked_external: "ติดขัดจากภายนอก — ถึงตาคุณเปิดดู",
  running: "โมเดลกำลังตอบ — คุณยังไม่ต้องทำอะไร",
  brain_processing: "โมเดลกำลังตอบ — คุณยังไม่ต้องทำอะไร",
  queued: "รอคิวอยู่ — คุณยังไม่ต้องทำอะไร",
  done_unseen: "ตอบเสร็จแล้ว — ถึงตาคุณเปิดอ่าน",
  done_with_notes: "ตอบเสร็จแล้ว มีข้อสังเกต — ถึงตาคุณเปิดอ่าน",
  paused: "หยุดชั่วคราว — ถึงตาคุณว่าจะทำต่อหรือไม่",
  stopped_by_user: "หยุดตามที่คุณสั่ง",
};

export function sampleJobs(chats: readonly { id: string; title: string }[], statusOf: (id: string) => WorkStatus) {
  const jobs = chats.flatMap(({ id, title }) => {
    const status = statusOf(id);
    const say = SAMPLE_SAYS[status];
    return say ? [{ chatId: id, title, status, say }] : [];
  });
  return byUrgency(jobs);
}
