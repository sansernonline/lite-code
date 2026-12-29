/** Stored messages and the arriving answer, as the thread shows them. */
import { blocksOf, textOf, type StoredMessage } from "../../../core/chat/history";
import { callsOf } from "../../../core/tools/calls";
import { COMPACTION_FAILED } from "../../../core/obs/turn";
import { errorEvent, isErrorClass } from "../../../core/providers/stream/errors";
import type { ChatMessage } from "../Message";
import type { LiveAnswer } from "./chat-store";

type Answer = Extract<ChatMessage, { kind: "ai" }>;

const STOPPED = "หยุดตามที่คุณสั่ง — เก็บส่วนที่ได้ไว้ให้";
const NOT_SENT = "คุณกดหยุดก่อน ข้อความนี้ยังไม่ได้ส่งให้โมเดล";
const INTERRUPTED = "แอปปิดระหว่างรับคำตอบ — เก็บส่วนที่ได้ไว้ให้";
const FAILED = "คำตอบไม่สำเร็จ — ลองใหม่ หรือเลือกโมเดลอื่น";

const EMPTY_ANSWER = "โมเดลตอบกลับมาว่างเปล่า — ลองใหม่ หรือเลือกโมเดลอื่น";
const NO_ANSWER = "ยังไม่ได้รับคำตอบของคำถามนี้";
const LONGER = "เริ่มแชตใหม่ หรือเลือกโมเดลที่รับได้ยาวกว่า";
const CUT_SHORT: Record<string, string> = {
  max_tokens: "คำตอบยาวถึงความยาวสูงสุดแล้ว จึงหยุดก่อนจบ",
  context_full: `บริบทเต็ม คำตอบจึงหยุดก่อนจบ — ${LONGER}`,
  refusal: "โมเดลปฏิเสธ หรือผู้ให้บริการกรองคำตอบ — ลองถามใหม่ด้วยคำอื่น หรือเลือกโมเดลอื่น",
  tool_limit: "โมเดลเรียกเครื่องมือครบจำนวนรอบสูงสุดของคำถามเดียวแล้ว จึงหยุด — พิมพ์ให้ทำต่อ หรือแบ่งงานให้เล็กลง",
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

/** A request that left has a usage record, so a stopped turn with nothing at all never reached the model. */
const isUnsent = (m: StoredMessage) =>
  m.role === "assistant" && m.turnStatus === "cancelled" && !m.usage && blocksOf(m).length === 0;

/** Without the unsent tries of a question that was then asked again, so it is there once. */
export const withoutResent = (rows: readonly StoredMessage[]) =>
  rows.reduce<StoredMessage[]>((kept, message) => {
    const [question, stopped] = kept.slice(-2);
    const isAgain =
      message.role === "user" && question?.role === "user" && isUnsent(stopped) && textOf(question) === textOf(message);
    return [...(isAgain ? kept.slice(0, -2) : kept), message];
  }, []);

function outcome(
  message: StoredMessage,
  text: string,
  isLast: boolean,
  canGoOn: boolean,
): Pick<Answer, "status" | "notice" | "retryLabel"> {
  // Only the end of the chat can be asked again.
  const retry = isLast ? (canGoOn ? "ลองต่อ" : "ลองใหม่") : null;
  if (message.status === "complete") {
    const isEmpty = !text && !blocksOf(message).some((block) => block.type === "tool_use");
    const notice = CUT_SHORT[message.errorCode ?? ""] ?? (isEmpty ? EMPTY_ANSWER : undefined);
    if (!notice) return { status: "complete" };
    return { status: "complete", notice, retryLabel: isEmpty ? retry : null };
  }
  if (message.turnStatus === "cancelled") {
    // Not after a tool ran: those turns did reach the model.
    if (isUnsent(message) && !canGoOn)
      return { status: "stopped", notice: NOT_SENT, retryLabel: isLast ? "ส่งใหม่" : null };
    return { status: "stopped", notice: STOPPED, retryLabel: null };
  }
  if (!text) return { status: "failed", notice: reason(message, false), retryLabel: retry };
  return { status: "stream_dropped", notice: reason(message, true), retryLabel: retry };
}

const textOfTurn = (turn: readonly StoredMessage[]) =>
  turn
    .filter((m) => m.role === "assistant")
    .map(textOf)
    .filter(Boolean)
    .join("\n\n");

/** Words or results already there: a retry goes on from them, so no call runs a second time. */
export const hasSomethingToKeep = (turn: readonly StoredMessage[]) =>
  !!textOfTurn(turn) || turn.some((m) => m.role === "tool");

/** A turn's answers and tool results show as one bubble, which speaks for its last answer. */
function answer(turn: readonly StoredMessage[], isLast: boolean): Answer {
  const answers = turn.filter((m) => m.role === "assistant");
  let message = answers.at(-1) ?? turn[0];
  // The app closed between a tool's result and the model's next words.
  if (turn.at(-1)!.role === "tool" && message.turnStatus !== "running") message = { ...message, status: "partial" };
  const { usage } = message;
  const text = textOfTurn(turn);
  return {
    id: message.id,
    kind: "ai",
    time: clock(message.createdAt),
    text,
    calls: callsOf(turn.flatMap(blocksOf)).map((call) =>
      (call.state === "open" || call.state === "queued") && message.turnStatus !== "running"
        ? { ...call, state: "lost" as const }
        : call,
    ),
    modelLabel: message.modelLabel ?? "โมเดล",
    usage:
      usage && usage.tokensIn !== null && usage.tokensOut !== null
        ? { ...usage, tokensIn: usage.tokensIn, tokensOut: usage.tokensOut, totalMs: usage.totalMs ?? 0 }
        : undefined,
    ...outcome(message, text, isLast, hasSomethingToKeep(turn)),
  };
}

/** `waiting` holds the ids of the calls the user has not answered. */
export function liveMessage(
  { text, calls = [], modelLabel, startedAt }: LiveAnswer,
  waiting: ReadonlySet<string> = new Set(),
): ChatMessage {
  const shown = calls.map((c) =>
    c.state === "open" && waiting.has(c.callId) ? { ...c, state: "waiting" as const } : c,
  );
  return { id: "live", kind: "ai", time: clock(startedAt), text, calls: shown, modelLabel, status: "streaming" };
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

/** A result, and what follows a call or its result, belong to the same bubble. */
const goesOn = (before: StoredMessage, next: StoredMessage) =>
  next.role !== "user" &&
  (next.role === "tool" || before.role === "tool" || blocksOf(before).some((block) => block.type === "tool_use"));

/** Each user message alone, and each answer with everything that belongs to it. */
export function turnsOf(rows: readonly StoredMessage[]) {
  const turns: StoredMessage[][] = [];
  for (const message of rows) {
    const open = turns.at(-1);
    if (open && goesOn(open.at(-1)!, message)) open.push(message);
    else turns.push([message]);
  }
  return turns;
}

export function threadView(rows: readonly StoredMessage[], live: LiveAnswer | null): ChatMessage[] {
  const turns = turnsOf(withoutResent(rows));
  const stored = turns.map((turn, i): ChatMessage => {
    const [first] = turn;
    if (first.role === "user") return { id: first.id, kind: "me", time: clock(first.createdAt), text: textOf(first) };
    return answer(turn, !live && i === turns.length - 1);
  });
  if (live) return [...stored, liveMessage(live)];
  const last = rows.at(-1);
  return last?.role === "user" ? [...stored, unanswered(last)] : stored;
}
