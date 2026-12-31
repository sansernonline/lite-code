/** Stored messages and the arriving answer, as the thread shows them. */
import { attachmentsOf } from "../../../core/chat/attachments";
import { blocksOf, RESUME_TEXT, textOf, type PlanDoc, type StoredMessage } from "../../../core/chat/history";
import { readPlan } from "../../../core/plan/plan";
import { callsOf } from "../../../core/tools/calls";
import { READ_TOOLS } from "../../../core/tools/commands";
import { COMPACTION_FAILED } from "../../../core/obs/turn";
import { errorEvent, isErrorClass } from "../../../core/providers/stream/errors";
import type { ChatMessage } from "../Message";
import type { PlanCardView } from "../plan/PlanCard";
import type { LiveAnswer } from "./chat-store";

type Answer = Extract<ChatMessage, { kind: "ai" }>;

const NO_NAME = "โมเดล";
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

// As many as the core gives (src-tauri/src/store/chat.rs).
const MAX_ROWS = 1000;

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
const isUnsent = (m: StoredMessage | undefined) =>
  m?.role === "assistant" && m.turnStatus === "cancelled" && !m.usage && blocksOf(m).length === 0;

/** The summary that had to go first failed, so the question never left either. */
const isHeldBack = (m: StoredMessage | undefined) => m?.role === "assistant" && m.errorCode === "compaction_failed";

/** Every file of `question` is also with `again`. */
function bringsFilesOf(question: StoredMessage, again: StoredMessage) {
  const brought = attachmentsOf(blocksOf(again)).map((a) => a.attachmentId);
  return attachmentsOf(blocksOf(question)).every((a) => brought.includes(a.attachmentId));
}

/** Without the unsent tries of a question that was then asked again, so it is there once. */
export const withoutResent = (rows: readonly StoredMessage[]) =>
  rows.reduce<StoredMessage[]>((kept, message) => {
    const [question, stopped] = kept.slice(-2);
    const isAgain =
      message.role === "user" &&
      question?.role === "user" &&
      (isUnsent(stopped) || isHeldBack(stopped)) &&
      textOf(question) === textOf(message) &&
      bringsFilesOf(question, message);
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

function cardOf(doc: PlanDoc | undefined): PlanCardView | undefined {
  const plan = doc && readPlan(doc.bodyMd);
  if (!plan) return undefined;
  const { id, rev, bodyMd, comments } = doc;
  const state = doc.status === "approved" ? "approved" : doc.isLatest ? "open" : "old";
  const { title, goal, stepCount, fileCount } = plan;
  return { id, rev, state, title, goal, stepCount, fileCount, chars: bodyMd.length, commentCount: comments.length };
}

/** Nothing the chat called could have changed a file; a chat too long to be read whole says nothing. */
export const hasOnlyRead = (rows: readonly StoredMessage[]) =>
  rows.length < MAX_ROWS &&
  callsOf(rows.flatMap(blocksOf)).every((call) => call.state === "refused" || READ_TOOLS.includes(call.name));

/** A turn's answers and tool results show as one bubble, which speaks for its last answer. */
function answer(turn: readonly StoredMessage[], isLast: boolean, doc?: PlanDoc): Answer {
  const answers = turn.filter((m) => m.role === "assistant");
  let message = answers.at(-1) ?? turn[0];
  // The app closed between a tool's result and the model's next words.
  if (turn.at(-1)!.role === "tool" && message.turnStatus !== "running") message = { ...message, status: "partial" };
  const { usage } = message;
  const text = textOfTurn(turn);
  const plan = cardOf(doc);
  const ending = outcome(message, text, isLast, hasSomethingToKeep(turn));
  // Half a plan makes no card, so a planning round is asked for the whole of it again.
  if (doc && ending.retryLabel) ending.retryLabel = isUnsent(message) ? ending.retryLabel : "ลองใหม่";
  return {
    id: message.id,
    kind: "ai",
    time: clock(message.createdAt),
    // The card stands for the plan's own words; what was said on the way to it stays.
    text: plan ? textOfTurn(turn.filter((m) => m !== answers.at(-1))) : text,
    ...(plan && { plan }),
    calls: callsOf(turn.flatMap(blocksOf)).map((call) =>
      (call.state === "open" || call.state === "queued") && message.turnStatus !== "running"
        ? { ...call, state: "lost" as const }
        : call,
    ),
    modelLabel: message.modelLabel ?? NO_NAME,
    ...(message.brainAnswer && { brainAnswer: message.brainAnswer }),
    usage:
      usage && usage.tokensIn !== null && usage.tokensOut !== null
        ? { ...usage, tokensIn: usage.tokensIn, tokensOut: usage.tokensOut, totalMs: usage.totalMs ?? 0 }
        : undefined,
    ...ending,
  };
}

/** `waiting` holds the ids of the calls the user has not answered. */
export function liveMessage(
  { text, calls = [], modelLabel, startedAt, isAwaited }: LiveAnswer,
  waiting: ReadonlySet<string> = new Set(),
): ChatMessage {
  const shown = calls.map((c) =>
    c.state === "open" && waiting.has(c.callId) ? { ...c, state: "waiting" as const } : c,
  );
  const time = clock(startedAt);
  return { id: "live", kind: "ai", time, text, calls: shown, modelLabel, status: "streaming", isAwaited };
}

const UNANSWERED = "unanswered-";
export const isUnanswered = (id: string) => id.startsWith(UNANSWERED);
const unanswered = ({ id, createdAt }: StoredMessage): ChatMessage => ({
  id: `${UNANSWERED}${id}`,
  kind: "ai",
  time: clock(createdAt),
  text: "",
  modelLabel: NO_NAME,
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

/** The question of an answer that can be made again, or that has others beside it (FR-CTX-13). */
function againOf(question: StoredMessage | undefined, turn: readonly StoredMessage[], plans: readonly PlanDoc[]) {
  if (question?.role !== "user") return undefined;
  const { id, branch } = question;
  // A plan is revised, and an approved one is worked on once.
  const isOfPlan = plans.some((plan) => plan.questionId === id || plan.runQuestionId === id);
  const canAsk = !isOfPlan && textOf(question) !== RESUME_TEXT && hasSomethingToKeep(turn);
  return canAsk || branch ? { questionId: id, canAsk, branch: branch ?? undefined } : undefined;
}

const line = (id: string, ...parts: (string | false)[]): ChatMessage => ({
  id: `switch-${id}`,
  kind: "switch",
  text: parts.filter(Boolean).join(" · "),
});
const switched = (from: string, to: string) => `สลับจาก ${from} เป็น ${to}`;
const WHOLE = "ส่งบทสนทนาเดิมต่อครบ";
const WHOLE_AGAIN = "กลับมาใช้ต้นฉบับครบแล้ว";
const SEE_CUT = "ตัดบางรายการออก ดูได้ที่ “รายการที่ส่ง / ที่ตัดออก”";
const PICKED = "ส่งเฉพาะบางส่วนของบทสนทนาเดิม";
const PICKED_AGAIN = "เลิกใช้บทสรุปแล้ว";
const summarized = (count: number) => `สรุปย่อข้อความเก่าสุด ${count} ข้อความ · ฉบับเต็มอยู่ในประวัติ`;
/** With turns left out, those it stands for are not simply the oldest. */
const SUMMARIZED_SOME = "สรุปย่อข้อความเก่าแล้ว · ฉบับเต็มอยู่ในประวัติ";

const MAX_NAME_CHARS = 40;
function closestCutText({ closestCut }: StoredMessage, rows: readonly StoredMessage[]) {
  if (!closestCut || rows.some((m) => m.id === closestCut.itemRef && m.isRestored)) return false;
  const letters = [...closestCut.name.replace(/\s+/g, " ").trim()];
  const name = letters.slice(0, MAX_NAME_CHARS).join("") + (letters.length > MAX_NAME_CHARS ? "…" : "");
  return `ไม่ได้ส่ง “${name || "ข้อความที่ไม่มีชื่อ"}” ที่ตรงกับคำถามที่สุด เพราะรวมกับรายการที่ส่งแล้วเกินที่ใส่ได้ · กด “ดึงกลับ” ได้ที่ “รายการที่ส่ง / ที่ตัดออก” ในแผงภาพรวม`;
}

const authorOf = (turn: readonly StoredMessage[]) => turn.find((m) => m.modelLabel)?.modelLabel ?? null;
const isFinished = (turn: readonly StoredMessage[]) => turn.some((m) => m.turnStatus === "done");

/** The model that finished an answer last; Mini Brain answers beside the model of the chat, which stays the same. */
export const lastAuthor = (rows: readonly StoredMessage[]) =>
  turnsOf(rows)
    .filter((turn) => turn[0].role !== "user" && isFinished(turn) && !turn.some((m) => m.brainAnswer))
    .map(authorOf)
    .at(-1) ?? null;

/**
 * With a line before each question that another model than the one before answered (FR-MDL-06), or
 * that was sent with a new summary or again without one (FR-CTX-03, 04). Only the latest one points to the list
 * of what was left out, which shows that one's, and names the closest turn that had no room (FR-CTX-18).
 */
function withSwitches(shown: readonly ChatMessage[], turns: readonly StoredMessage[][]) {
  let author: string | null = null;
  let before: StoredMessage["compaction"];
  let switchBefore: string | false = false;
  const latest = turns.map(([first]) => first.role).lastIndexOf("user");
  return shown.reduce<ChatMessage[]>((all, message, i) => {
    const label = authorOf(turns[i]);
    if (message.kind === "ai" && !message.brainAnswer) {
      const at = shown[i - 1]?.kind === "me" ? all.length - 1 : all.length;
      const isReceived = isFinished(turns[i]);
      const question = turns[i - 1]?.[0];
      const { compaction: summary, hasCut } = question ?? {};
      const isSwitched = !!author && !!label && author !== label;
      const switchText = isSwitched && switched(author!, label!);
      // A model that keeps failing is not a new switch each time.
      const isNewSwitch = !!switchText && switchText !== switchBefore;
      const sent = summary
        ? (isNewSwitch || summary.id !== before?.id) && (hasCut ? SUMMARIZED_SOME : summarized(summary.messageCount))
        : isReceived && (before ? (hasCut ? PICKED_AGAIN : WHOLE_AGAIN) : isSwitched && (hasCut ? PICKED : WHOLE));
      const isLatest = !!question && i - 1 === latest;
      const closest = isLatest && isReceived && closestCutText(question, turns.flat());
      const seeCut = closest || (!!sent && !!hasCut && isLatest && SEE_CUT);
      if (isNewSwitch || sent || seeCut) all.splice(at, 0, line(message.id, isNewSwitch && switchText, sent, seeCut));
      if (isReceived) author = label;
      before = summary;
      switchBefore = switchText;
    }
    return [...all, message];
  }, []);
}

/** The same line for a model that has not answered yet: picked just now, or answering the last question. */
export function withSwitchTo(shown: ChatMessage[], modelLabel: string | undefined) {
  const answers = shown.filter((m) => m.kind === "ai").filter((m) => !isUnanswered(m.id) && !m.brainAnswer);
  const last = answers.filter((m) => m.status === "complete").at(-1);
  // An answer it did not finish has its line already.
  const known = [last?.modelLabel, answers.at(-1)?.modelLabel];
  if (!last || !modelLabel || known.includes(modelLabel) || last.modelLabel === NO_NAME) return shown;
  const at = shown.at(-1)!.kind === "me" ? shown.length - 1 : shown.length;
  return [...shown.slice(0, at), line("next", switched(last.modelLabel, modelLabel)), ...shown.slice(at)];
}

export function threadView(
  rows: readonly StoredMessage[],
  live: LiveAnswer | null,
  plans: readonly PlanDoc[] = [],
): ChatMessage[] {
  const turns = turnsOf(withoutResent(rows));
  const stored = turns.map((turn, i): ChatMessage => {
    const [first] = turn;
    if (first.role === "user") {
      const { id, createdAt, sentText } = first;
      const files = attachmentsOf(blocksOf(first)).map((a) => a.name);
      const question = { id, kind: "me", time: clock(createdAt), text: textOf(first) } as const;
      return { ...question, ...(files.length && { files }), ...(sentText && { sentText }) };
    }
    const doc = plans.find((plan) => plan.questionId === turns[i - 1]?.[0].id);
    const shown = answer(turn, !live && i === turns.length - 1, doc);
    const again = againOf(turns[i - 1]?.[0], turn, plans);
    return again ? { ...shown, again } : shown;
  });
  const marked = withSwitches(stored, turns);
  if (live) return [...marked, liveMessage(live)];
  const last = rows.at(-1);
  return last?.role === "user" ? [...marked, unanswered(last)] : marked;
}
