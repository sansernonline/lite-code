/** Stored messages and the arriving answer, as the thread shows them. */
import { blocksOf, textOf, type StoredMessage } from "../../../core/chat/history";
import { COMPACTION_FAILED } from "../../../core/obs/turn";
import { errorEvent, isErrorClass } from "../../../core/providers/stream/errors";
import type { ChatMessage } from "../Message";
import type { LiveAnswer } from "./chat-store";

type Answer = Extract<ChatMessage, { kind: "ai" }>;

const STOPPED = "หยุดตามที่คุณสั่ง — เก็บส่วนที่ได้ไว้ให้";
const INTERRUPTED = "แอปปิดระหว่างรับคำตอบ — เก็บส่วนที่ได้ไว้ให้";
const FAILED = "คำตอบไม่สำเร็จ — ลองใหม่ หรือเลือกโมเดลอื่น";

const EMPTY_ANSWER = "โมเดลตอบกลับมาว่างเปล่า — ลองใหม่ หรือเลือกโมเดลอื่น";
const NO_ANSWER = "ยังไม่ได้รับคำตอบของคำถามนี้";
const LONGER = "เริ่มแชตใหม่ หรือเลือกโมเดลที่รับได้ยาวกว่า";
const CUT_SHORT: Record<string, string> = {
  max_tokens: "คำตอบยาวถึงความยาวสูงสุดแล้ว จึงหยุดก่อนจบ",
  context_full: `บริบทเต็ม คำตอบจึงหยุดก่อนจบ — ${LONGER}`,
  refusal: "โมเดลปฏิเสธ หรือผู้ให้บริการกรองคำตอบ — ลองถามใหม่ด้วยคำอื่น หรือเลือกโมเดลอื่น",
};

const clock = (ms: number) => new Date(ms).toLocaleTimeString("th-TH", { hour: "2-digit", minute: "2-digit" });

function reason({ errorCode }: StoredMessage, hasText: boolean): string {
  // The stream's own words name actions this page may not offer.
  if (errorCode === "context_too_long") return `บทสนทนายาวเกินที่โมเดลรับได้ — ${LONGER}`;
  if (errorCode === "stream_cut") {
    const kept = hasText ? "เก็บส่วนที่ได้แล้วไว้ให้" : "ยังไม่ได้คำตอบ";
    return `การเชื่อมต่อหลุดระหว่างรับคำตอบ — ${kept}`;
  }
  if (errorCode === "interrupted") return INTERRUPTED;
  if (errorCode === "compaction_failed") return COMPACTION_FAILED;
  if (errorCode && isErrorClass(errorCode)) {
    const event = errorEvent(errorCode);
    if (event.type === "error") return event.message;
  }
  return FAILED;
}

function outcome(
  message: StoredMessage,
  text: string,
  isLast: boolean,
): Pick<Answer, "status" | "notice" | "retryLabel"> {
  // Only the end of the chat can be asked again.
  const retry = (label: string) => (isLast ? label : null);
  if (message.status === "complete") {
    const isEmpty = !text && !blocksOf(message).some((block) => block.type === "tool_use");
    const notice = CUT_SHORT[message.errorCode ?? ""] ?? (isEmpty ? EMPTY_ANSWER : undefined);
    if (!notice) return { status: "complete" };
    return { status: "complete", notice, retryLabel: isEmpty ? retry("ลองใหม่") : null };
  }
  if (message.turnStatus === "cancelled") return { status: "stopped", notice: STOPPED, retryLabel: null };
  if (!text) return { status: "failed", notice: reason(message, false), retryLabel: retry("ลองใหม่") };
  return { status: "stream_dropped", notice: reason(message, true), retryLabel: retry("ลองต่อ") };
}

function answer(message: StoredMessage, isLast: boolean): Answer {
  const { usage } = message;
  const text = textOf(message);
  return {
    id: message.id,
    kind: "ai",
    time: clock(message.createdAt),
    text,
    modelLabel: message.modelLabel ?? "โมเดล",
    usage:
      usage && usage.tokensIn !== null && usage.tokensOut !== null
        ? { ...usage, tokensIn: usage.tokensIn, tokensOut: usage.tokensOut, totalMs: usage.totalMs ?? 0 }
        : undefined,
    ...outcome(message, text, isLast),
  };
}

export function liveMessage({ text, modelLabel, startedAt }: LiveAnswer): ChatMessage {
  return { id: "live", kind: "ai", time: clock(startedAt), text, modelLabel, status: "streaming" };
}

const unanswered = ({ id, createdAt }: StoredMessage): ChatMessage => ({
  id: `unanswered-${id}`,
  kind: "ai",
  time: clock(createdAt),
  text: "",
  modelLabel: "โมเดล",
  status: "failed",
  notice: NO_ANSWER,
  retryLabel: "ลองใหม่",
});

export function threadView(rows: readonly StoredMessage[], live: LiveAnswer | null): ChatMessage[] {
  const stored = rows.map((message, i): ChatMessage => {
    if (message.role === "user")
      return { id: message.id, kind: "me", time: clock(message.createdAt), text: textOf(message) };
    return answer(message, !live && i === rows.length - 1);
  });
  if (live) return [...stored, liveMessage(live)];
  const last = rows.at(-1);
  return last?.role === "user" ? [...stored, unanswered(last)] : stored;
}
