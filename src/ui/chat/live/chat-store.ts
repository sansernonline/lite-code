/** The app's chats: what is stored, and what is arriving right now. */
import { CUT_SHORT } from "../../../core/obs/turn";
import type { ModelChoice } from "../../../core/chat/models";
import { choicesOf } from "./model-choice";
import { createQueueStore } from "../queue/queue-store";
import {
  attachmentsOf,
  contentsOf,
  filled,
  isImage,
  noVision,
  refusalText,
  tauriAttachments,
  type AttachmentBlock,
  type Content,
} from "../../../core/chat/attachments";
import { offerOf } from "../../../core/chat/add-back";
import { assemble, type Assembled } from "../../../core/chat/assemble";
import { blocksOf, RESUME_TEXT, tauriHistory, textOf, toCanonical } from "../../../core/chat/history";
import type { Conversation, PlanComment, PlanDoc, StoredMessage } from "../../../core/chat/history";
import { runTurn, type ChatRoute, type Chooser, type Wider } from "../../../core/chat/turn";
import type { Step } from "../../../core/chat/turn-log";
import type { ContextOffer, LargeModel, RewriteChoice, RewriteProposal } from "../../../core/brain/brain";
import { readPlan } from "../../../core/plan/plan";
import { COMPACTION_FAILED } from "../../../core/obs/turn";
import { tauriObs } from "../../../core/obs/store";
import { tauriClient, type TauriCore } from "../../../core/providers/connections/tauri-client";
import { askPlaces, isLocalPlace } from "../../../core/providers/connections/place";
import { placeLabel } from "../../../core/providers/connections/view";
import { gateRoute } from "../../../core/providers/registry/local-only";
import { callsOf, type CallView } from "../../../core/tools/calls";
import type { CanonicalMessage, ContentBlock } from "../../../core/schema/content";
import { appLog } from "../../app-log";
import { createCompactNow, type NextRoute } from "./compact-now";
import { createBrainStore } from "../../brain/brain-store";
import { createEvalStore } from "../../brain/eval-store";
import { liveCore } from "../../app-source";
import { appConnections } from "../../connections/connections-store";
import { createStore } from "../../store";
import { readBefore, withSummary, type Compaction, type CompactionPlan } from "../../../core/context/compaction/plan";
import type { Mode } from "../logic/composer";
import { hasSomethingToKeep, lastAuthor, threadView, turnsOf, withoutResent } from "./thread-view";
import { createToolStore } from "./tool-store";
import { tauriMemory } from "../../../core/memory/memory";

export interface LiveAnswer {
  text: string;
  calls?: CallView[];
  modelLabel: string;
  startedAt: number;
  /** Nothing is sent before the user has chosen the words. */
  isAwaited?: boolean;
}
export interface Thread {
  load: "loading" | "ready" | "failed";
  rows: StoredMessage[];
  /** Every revision, oldest first. */
  plans: PlanDoc[];
  /** Summaries made of its oldest messages. */
  compactions: Compaction[];
  live: LiveAnswer | null;
  notice: string;
  /** The user's own summary is being written or taken back; nothing is sent meanwhile. */
  isCompacting?: boolean;
  /** What a message takes along is being read, so nothing can be brought back for it any more. */
  isStarting?: boolean;
  /** Mini Brain's words for the question, waiting for the user's choice. */
  rewrite?: Rewrite | null;
}
export interface Rewrite {
  original: string;
  rewritten: string;
  /** The words are in the message box, and sending them is the choice. */
  isEditing: boolean;
}
/** How the last answer a chat asked for since the app opened is going, or went. */
export interface Round {
  state: "running" | "done" | "failed" | "stopped";
  /** No tool was offered, so asking again offers none either. */
  isToolless?: boolean;
  /** Running, and the model has nothing yet: Mini Brain still has the message. */
  isPreparing: boolean;
  /** Running, and the user has yet to choose between the message and Mini Brain's words for it. */
  isDeciding?: boolean;
  /** The words the chat shows under the answer; "" when there are none. */
  notice: string;
  /** What could not be saved or read back, apart from how the answer ended; "" when nothing. */
  storeNotice: string;
  /** Why a request that left failed; `null` otherwise. */
  errorCode: string | null;
  /** What the chat offers under the answer, such as "ลองใหม่". */
  retryLabel: string | null;
  modelLabel: string;
  account: string;
  startedAt: number;
  endedAt: number | null;
  /** The user has had the chat on screen since it ended. */
  isSeen: boolean;
}
type Ending = Pick<Round, "state" | "notice" | "storeNotice" | "errorCode" | "retryLabel">;
/** A turn's messages the database does not have yet: kept, and shown, until it does. */
export interface Unsaved {
  chatId: string;
  turnId: string;
  questionId: string;
  rows: StoredMessage[];
  /** Writes what is left; `false` when it still cannot. */
  save: () => Promise<boolean>;
}
export interface ChatsState {
  unsaved: Unsaved[];
  list: { load: "loading" | "ready" | "failed"; items: Conversation[] };
  threads: Record<string, Thread>;
  /** Unsent text, by `keyOf` the chat. */
  drafts: Record<string, string>;
  /** Files waiting in the message box, by `keyOf` the chat. */
  attachments: Record<string, AttachmentBlock[]>;
  /** The way of working picked in the message box, by `keyOf` the chat; left out, it is "ถามตอบ". */
  modes: Record<string, Mode>;
  /** Why the last send of a chat did not happen, by `keyOf` the chat. */
  notices: Record<string, string>;
  /** By chat id. */
  rounds: Record<string, Round>;
}

/** What does not fit the model, and how many messages a summary would stand for. */
export type Room = CompactionPlan & {
  messageCount: number;
  /** Turns that go neither as they are nor in the summary. */
  cutCount: number;
};

/** What a message starts, when it is not an ordinary round. */
export type Job =
  | { kind: "plan" }
  | { kind: "revise"; planId: string; commentIds: string[] }
  | { kind: "approve"; planId: string }
  /** The work of an approved plan broke off and goes on. */
  | { kind: "continue"; planId: string }
  /** The question answered again, beside the answers it has. */
  | { kind: "regenerate"; questionId: string };
/** What a round is sent as, or why it cannot be. */
type Terms = { text: string; isResume?: boolean; job?: Job; refusal?: string };
/** A plan to go on with, and the model to do it. */
export interface PlanInput {
  chatId: string;
  planId: string;
  route: ChatRoute;
  chosenBy?: Chooser;
  summarizer?: ChatRoute;
}

export interface SendInput {
  chatId: string | null;
  /** The waiting item of the queue this turn is. */
  queued?: { itemId: string; isRaw: boolean };
  text: string;
  route: ChatRoute;
  chosenBy?: Chooser;
  /** Continue the cut answer at the end of the chat. */
  isResume?: boolean;
  /** "ส่งดิบ" for this message. */
  isDirect?: boolean;
  /** A message from another screen than the chat: its words about not being sent go under this key. */
  noticeKey?: string;
  /** The model is offered no tool in this round. */
  isToolless?: boolean;
  /** "ลองใหม่" or "ลองต่อ": the chat's last round asked again, on its terms. */
  isRetry?: boolean;
  job?: Job;
  /** The user was told that the oldest messages do not fit, and agreed; this model writes the summary. */
  summarizer?: ChatRoute;
}

const NOT_SENT = "บันทึกข้อความลงเครื่องไม่สำเร็จ จึงยังไม่ได้ส่ง — ลองอีกครั้ง";
const NOT_SENT_TYPED = `${NOT_SENT} ข้อความยังอยู่ในช่องพิมพ์`;
const NOT_STARTED = "บันทึกลงเครื่องไม่สำเร็จ จึงยังไม่ได้ส่งให้โมเดล — ลองใหม่";
const PLACE_UNKNOWN =
  "ยืนยันไม่ได้แล้วว่าโมเดลนี้รันในเครื่อง จึงยังไม่ได้ส่ง — ตรวจว่าตัวรันโมเดลเปิดอยู่ แล้วลองอีกครั้ง";
const PLACE_LOST =
  "ยืนยันไม่ได้ว่าตอนนี้โมเดลนี้รันที่ไหน จึงยังไม่ได้ส่ง — ตรวจว่าตัวรันโมเดลเปิดอยู่ แล้วลองอีกครั้ง";
const placeMoved = (label: string) =>
  `โมเดลนี้ไม่ได้รันที่เดิมแล้ว ตอนนี้: ${label} จึงยังไม่ได้ส่ง — ส่งอีกครั้งถ้ายอมรับ หรือเลือกโมเดลอื่น`;
const placeFound = (label: string) =>
  `ตอนนี้ทราบแล้วว่าโมเดลนี้รันที่: ${label} ข้อความยังไม่ได้ส่ง — ส่งอีกครั้งถ้ายอมรับ หรือเลือกโมเดลอื่น`;
const STOPPED = "หยุดแล้ว ข้อความนี้ยังไม่ได้ส่ง";
const CHECKING_OTHER = "กำลังตรวจโมเดลของอีกข้อความ ข้อความนี้จึงยังไม่ได้ส่ง — รอสักครู่แล้วส่งอีกครั้ง";
const NOT_REMADE = "สร้างคำตอบใหม่ไม่สำเร็จ — คำตอบเดิมยังอยู่ ลองอีกครั้ง หรือเลือกโมเดลอื่น";
const REMAKE_NOT_CLOSED =
  "สร้างคำตอบใหม่ไม่สำเร็จ และบันทึกลงเครื่องไม่ได้ — คำตอบเดิมยังเก็บอยู่ ปิดแล้วเปิดแอปใหม่เพื่อกลับไปที่คำตอบเดิม";
const ANOTHER_BRANCH = "แชตเปลี่ยนไปอีกคำตอบแล้ว จึงยังไม่ได้สร้างคำตอบใหม่ — กด “ลองใหม่” ใต้คำตอบที่ต้องการ";
const REMAKE_STOPPED = "หยุดแล้ว ยังไม่ได้คำตอบใหม่ — คำตอบเดิมยังอยู่";
const BRANCH_NOT_SHOWN = "เปลี่ยนไปคำตอบนั้นไม่สำเร็จ — ลองอีกครั้ง";
const SWITCHING = "กำลังเปิดอีกคำตอบ จึงยังไม่ได้ส่ง — รอสักครู่แล้วส่งอีกครั้ง";
const LOCAL_ONLY_NOT_READ = "อ่านไม่ได้ว่าแชตนี้ให้ใช้เฉพาะโมเดลในเครื่องหรือไม่ จึงยังไม่ได้ส่ง — ลองอีกครั้ง";
const NOT_READ = "บันทึกคำตอบแล้ว แต่อ่านจากเครื่องกลับมาไม่ได้ — เปิดแชตนี้อีกครั้ง";
const IMPORTING = "กำลังนำเข้าข้อมูล — รอให้เสร็จก่อนส่ง";
// The stop button takes the send button's place; a second press of a double press is not a stop.
const STOP_GUARD_MS = 400;
const NOT_SAVED = "บันทึกคำตอบลงเครื่องไม่สำเร็จ — คัดลอกเก็บไว้ก่อนปิดแอป";
const SUMMARIZING = "กำลังสรุปย่อข้อความเก่าให้พอกับโมเดลนี้ — กดหยุดเพื่อยกเลิก";
const COMPACTING = "กำลังย่อบริบทของแชตนี้ จึงยังไม่ได้ส่ง — รอสักครู่ หรือกดยกเลิกการย่อก่อน";
const COMPACTING_BRANCH = "กำลังย่อบริบทของแชตนี้ จึงยังเปลี่ยนคำตอบไม่ได้ — รอสักครู่ หรือกดยกเลิกการย่อก่อน";
const CHAT_BUSY = "แชตนี้กำลังตอบหรือกำลังเปิดอยู่ จึงยังย่อไม่ได้ — รอให้เสร็จก่อน";
const TOO_LONG =
  "บทสนทนายาวเกินที่โมเดลนี้รับได้ จึงยังไม่ได้ส่ง — เปิดแชตนั้นแล้วส่งอีกครั้งเพื่อเลือกสรุปย่อ หรือเลือกโมเดลอื่น";
const WAITING = "โมเดลขอใช้เครื่องมือและกำลังรออนุมัติ — กดหยุดเพื่อยกเลิก";
export const NO_COMMENT = "ยังไม่มีความเห็น — เลือกข้อความในแผน หรือกด “แสดงความเห็น” ที่หัวข้อก่อน";
export const UNSETTLED = "แผนนี้ยังไม่ได้ปรับตามความเห็นของคุณ — ส่งความเห็นให้ปรับแผน หรือลบความเห็นก่อน";
const NOT_ATTACHED = "แนบไฟล์ไม่สำเร็จ — ปิดหน้าต่างเลือกไฟล์ที่เปิดค้างอยู่ แล้วลองใหม่";
const NOT_FITTING =
  "ใส่รายการนี้กลับไม่ได้: บริบทจะเกินหน้าต่างของโมเดล — สรุปย่อก่อน หรือเลือกโมเดลที่หน้าต่างใหญ่กว่า";
const NOT_NOW = "แชตนี้กำลังส่งข้อความ — รอให้เสร็จก่อน แล้วดึงกลับอีกครั้ง";
const NOT_RESTORED = "ดึงรายการนี้กลับไม่สำเร็จ — ลองอีกครั้ง";
const TITLE_CHARS = 80;
export const MAX_ROUNDS = 100;
const EMPTY: Thread = { load: "ready", rows: [], plans: [], compactions: [], live: null, notice: "" };

/** `new` for the chat not created yet. */
export const keyOf = (chatId: string | null) => chatId ?? "new";
const keyFor = ({ chatId, noticeKey }: SendInput) => noticeKey ?? keyOf(chatId);
const titleOf = (text: string) => [...text.split("\n")[0]].slice(0, TITLE_CHARS).join("");
const row = (patch: Pick<StoredMessage, "id" | "role" | "contentJson"> & Partial<StoredMessage>): StoredMessage => ({
  origin: patch.role === "user" ? "user" : "model",
  status: "complete",
  createdAt: Date.now(),
  modelLabel: null,
  turnStatus: null,
  errorCode: null,
  usage: null,
  ...patch,
});

const callsTools = (message: StoredMessage) => blocksOf(message).some((block) => block.type === "tool_use");

/**
 * The last answer with text: what follows it can only be failed tries to go on. Not past a tool's
 * result, which the history must keep.
 */
function cutAt(rows: readonly StoredMessage[]) {
  for (let i = rows.length - 1; i >= 0 && rows[i].role !== "tool"; i--)
    if (rows[i].role === "assistant" && textOf(rows[i]) && !callsTools(rows[i])) return i;
  return -1;
}

/** The turn of this question ended with a whole answer that reads as a plan. */
function hasPlan(rows: readonly StoredMessage[], questionId: string) {
  const turn = rows.slice(rows.findIndex((m) => m.id === questionId) + 1);
  const next = turn.findIndex((m) => m.role === "user");
  const answer = turn.slice(0, next < 0 ? undefined : next).at(-1);
  const isWhole = answer?.role === "assistant" && answer.status === "complete" && answer.turnStatus === "done";
  return isWhole && !answer.errorCode && !!readPlan(textOf(answer));
}

/** The user's own words about the plan, as they are sent and shown. */
const commentText = ({ rev, comments }: PlanDoc) =>
  [
    `ความเห็นต่อแผนรุ่น ${rev} (${comments.length} ข้อ)`,
    ...comments.map((c, i) => `${i + 1}. “${c.quote}”\n${c.text}`),
  ].join("\n\n");

const GO_AHEAD = "ดำเนินการต่อตามแผนรุ่น ";
const goAheadText = ({ rev }: PlanDoc) => `${GO_AHEAD}${rev}`;

/** What the user last asked in words of their own; the app words "ลองต่อ" and the go-ahead of a plan. */
function typedIn(rows: readonly StoredMessage[], text: string) {
  const isTyped = (words: string) => words !== RESUME_TEXT && !words.startsWith(GO_AHEAD);
  const typed = rows.filter((m) => m.role === "user").map(textOf);
  return [...typed, text].filter(isTyped).at(-1) ?? text;
}

/** `plans` as they are once the round has begun, until the database is read again. */
const begun = (plans: PlanDoc[], job: Job | undefined) =>
  plans.map((plan): PlanDoc => {
    if (!job || !("planId" in job) || plan.id !== job.planId) return plan;
    if (job.kind !== "revise") return { ...plan, status: "approved" };
    const isSent = (id: string) => job.commentIds.includes(id);
    return { ...plan, comments: plan.comments.map((c) => (isSent(c.id) ? { ...c, sentAt: Date.now() } : c)) };
  });

/** The model's own plan goes right before the go-ahead at `at`, wherever in the chat it was written. */
function withPlan(messages: CanonicalMessage[], at: number, { id, bodyMd }: PlanDoc): CanonicalMessage[] {
  const words = (m: CanonicalMessage) => m.blocks.map((b) => (b.type === "text" ? b.text : "")).join("");
  const before = messages.slice(0, at).filter(words).at(-1);
  if (before?.role === "assistant" && words(before) === bodyMd) return messages;
  const plan: CanonicalMessage = { id, role: "assistant", origin: "model", blocks: [{ type: "text", text: bodyMd }] };
  return [...messages.slice(0, at), plan, ...messages.slice(at)];
}

/** The chat as it was before the question that is answered again. */
function upTo(thread: Thread | undefined, job: Job | undefined) {
  if (!thread || job?.kind !== "regenerate") return thread;
  const at = thread.rows.findIndex((m) => m.id === job.questionId);
  // Another branch was opened while the model was being asked about.
  return at < 0 ? undefined : { ...thread, rows: thread.rows.slice(0, at) };
}

/** What of a chat decides what goes to a model. */
type Stored = Pick<Thread, "rows" | "plans" | "compactions">;

/** The chat as it goes to a model, and the plan put in for this send only. */
interface Asked extends Assembled {
  before: Thread;
  insertedId?: string;
  text: string;
}

/** How a question goes, for the older turns that are added to it. */
interface Sending {
  chatId: string;
  question: string;
  contents: ReadonlyMap<string, Content>;
  warnings: readonly string[];
  canSeeImages: boolean;
}

type TurnResult = Awaited<ReturnType<typeof runTurn>>;

/** What a finished turn holds, as the database would give it back. */
const rowsOf = (turnId: string, { steps, modelLabel, brainAnswer, stopReason: errorCode }: TurnResult) =>
  steps.map((step, i) =>
    row({
      id: `unsaved-${turnId}-${i}`,
      contentJson: JSON.stringify(step.blocks),
      ...(step.kind === "answer"
        ? { role: "assistant", status: step.status, modelLabel, brainAnswer, errorCode }
        : { role: "tool", origin: step.origin }),
    }),
  );

/** `step` that says when Mini Brain has the message and when it is done with it. */
const prepared = (
  step: ReturnType<ReturnType<typeof createBrainStore>["stepOf"]>,
  setPreparing: (isPreparing: boolean) => void,
) => ({
  ...step,
  run: (turnId: string, isDirect: boolean) => step.run(turnId, isDirect).finally(() => setPreparing(false)),
  rewrite: (turnId: string) => {
    setPreparing(true);
    return step.rewrite(turnId).finally(() => setPreparing(false));
  },
  answerHere: (turnId: string, large: LargeModel) => {
    setPreparing(true);
    return step.answerHere(turnId, large).finally(() => setPreparing(false));
  },
  context: (turnId: string, offer: ContextOffer) => {
    setPreparing(true);
    return step.context(turnId, offer).finally(() => setPreparing(false));
  },
});

/** The newest `MAX_ROUNDS`; one still running is never dropped. */
function withRound(rounds: Record<string, Round>, chatId: string, round: Round) {
  const { [chatId]: _, ...others } = rounds;
  const kept = Object.entries(others);
  const extra = kept.length + 1 - MAX_ROUNDS;
  const dropped = new Set(kept.filter(([, r]) => r.state !== "running").slice(0, Math.max(0, extra)));
  return Object.fromEntries([...kept.filter((entry) => !dropped.has(entry)), [chatId, round]]);
}

/** The chat's words under its last answer, when the chat shows the same ending. */
function wordsOf(rows: readonly StoredMessage[], state: Round["state"], plans: readonly PlanDoc[] = []) {
  const answer = threadView(rows, null, plans).at(-1);
  if (answer?.kind !== "ai") return { notice: "", retryLabel: null };
  const shown = answer.status === "complete" ? "done" : answer.status === "stopped" ? "stopped" : "failed";
  if (shown !== state) return { notice: "", retryLabel: null };
  return { notice: answer.notice ?? "", retryLabel: answer.retryLabel ?? null };
}

/** A stop that came after a whole answer changed nothing; one before its tool call ran did. */
function stateOf({ steps }: Awaited<ReturnType<typeof runTurn>>, isStopped: boolean): Round["state"] {
  const last = [...steps].reverse().find((step) => step.kind === "answer");
  const isWhole = last?.kind === "answer" && last.status === "complete";
  if (isWhole && !(isStopped && last.blocks.some((block) => block.type === "tool_use"))) return "done";
  return isStopped ? "stopped" : "failed";
}

function endingOf(
  rows: readonly StoredMessage[],
  result: Awaited<ReturnType<typeof runTurn>>,
  isStopped: boolean,
  plans?: readonly PlanDoc[],
) {
  const state = stateOf(result, isStopped);
  const errorCode = state === "failed" ? (rows.at(-1)?.errorCode ?? result.stopReason ?? "unknown") : null;
  return { state, errorCode, storeNotice: "", ...wordsOf(rows, state, plans) } satisfies Ending;
}

/** What "ลองต่อ" or "ลองใหม่" under the message `id` sends. */
export function retryOf(rows: readonly StoredMessage[], id: string) {
  const turn = turnsOf(rows).find((messages) => messages.some((m) => m.id === id));
  if (turn && hasSomethingToKeep(turn)) return { text: "", isResume: true };
  const question = [...rows].reverse().find((m) => m.role === "user");
  if (!question) return null;
  const isContinuation = textOf(question) === RESUME_TEXT && cutAt(rows) >= 0;
  return isContinuation ? { text: "", isResume: true } : { text: textOf(question), isResume: false };
}

/**
 * `reread` reads a connection's models again, when one of them no longer runs where the list says;
 * `onStatus` is told when a call changed what is known of a connection.
 */
export function createChats(
  core: TauriCore,
  reread: (connectionId: string) => void = () => {},
  onStatus: () => void = () => {},
  choiceOf: (modelChoiceId: string) => ModelChoice | undefined = () => undefined,
) {
  const store = createStore<ChatsState>({
    list: { load: "loading", items: [] },
    threads: {},
    drafts: {},
    attachments: {},
    modes: {},
    notices: {},
    unsaved: [],
    rounds: {},
  });
  const history = tauriHistory(core.invoke);
  const files = tauriAttachments(core.invoke);
  const toolStore = createToolStore(core);
  const brain = createBrainStore(core);
  /** Queues that wait for another chat to open its turn. */
  const afterStart: (() => void)[] = [];
  const queue = createQueueStore(core.invoke, {
    choiceOf,
    otherStart: (chatId) =>
      starting && starting.input.chatId !== chatId ? new Promise<void>((done) => afterStart.push(done)) : undefined,
    isRaw: (chatId) => !!brain.store.get().raw[chatId],
    usedRaw: (chatId) => void brain.takeRaw(chatId),
    isBusy: (chatId) => {
      const thread = store.get().threads[chatId];
      const isAnswering = running.has(chatId) || starting?.input.chatId === chatId || switching.has(chatId);
      return isPaused || isAnswering || thread?.load !== "ready" || !!thread.live || !!thread.isCompacting;
    },
    refusalOf: async (chatId, route) => {
      const why = await refusalOf({ chatId, text: "", route });
      if (why) setNotice(chatId, why);
      return why;
    },
    needsSummary: (chatId, text, route) => {
      const room = roomFor({ chatId, text, route });
      return !!room && !room.saved;
    },
    send: (chatId, { itemId, text, mode, isRaw }, route, summarizer) => {
      const job: Job | undefined = mode === "agent" ? { kind: "plan" } : undefined;
      const queued = { itemId, isRaw };
      return send({ chatId, text, route, chosenBy: "user", job, summarizer, queued }, () => {});
    },
    onError: (error) => appLog.error("queue not changed", { code: String(error) }),
  });
  const memory = tauriMemory(core.invoke);
  const deps = {
    client: tauriClient(core),
    obs: tauriObs(core.invoke),
    saveAnswer: history.saveAnswer,
    saveResult: history.saveResult,
    saveCompaction: history.saveCompaction,
    useCompaction: history.useCompaction,
    memory,
    access: { tools: toolStore.tools, approvals: toolStore.approvals },
    log: appLog,
  };
  const running = new Map<string, AbortController>();
  /** By chat: takes the user's choice of words. `draft`: what the message box held before an edit. */
  const deciding = new Map<string, { answer: (choice: RewriteChoice) => void; draft?: string }>();
  const sends = new Set<Promise<void>>();
  /** The message whose model is being asked about, until its question is stored. */
  let starting: { input: SendInput; controller: AbortController } | undefined;
  /** Chats whose other branch is being opened: a message sent now would follow the one on screen. */
  const switching = new Set<string>();
  let isPaused = false;
  const saving = new Map<string, Promise<void>>();
  /** Chats created for a message that then could not be stored, by the screen it came from. */
  const emptyIds = new Map<string, string>();
  /** Approved plans whose turn could not even store its answer's place, by plan id: not begun. */
  const unbegun = new Map<string, { turnId: string; modelLabel: string }>();

  const evals = createEvalStore(core.invoke, brain.api, {
    client: deps.client,
    addUsage: deps.obs.addUsage,
    refusalOf: async (route) => (isPaused ? IMPORTING : refusalOf({ chatId: null, text: "", route })),
  });

  const setThread = (id: string, patch: Partial<Thread>) =>
    store.set((s) => ({ threads: { ...s.threads, [id]: { ...(s.threads[id] ?? EMPTY), ...patch } } }));
  const setNotice = (key: string, notice: string) => store.set((s) => ({ notices: { ...s.notices, [key]: notice } }));
  const setDraft = (key: string, text: string) =>
    store.set((s) => ({ drafts: { ...s.drafts, [key]: text }, notices: { ...s.notices, [key]: "" } }));

  /** The chat on screen. */
  let viewed: string | null = null;
  const setRound = (id: string, round: Round) => store.set((s) => ({ rounds: withRound(s.rounds, id, round) }));
  const patchRound = (id: string, patch: Partial<Round>) =>
    store.set((s) => (s.rounds[id] ? { rounds: { ...s.rounds, [id]: { ...s.rounds[id], ...patch } } } : {}));
  const view = (id: string | null) => {
    viewed = id;
    const round = id ? store.get().rounds[id] : undefined;
    if (round && round.state !== "running" && !round.isSeen) patchRound(id!, { isSeen: true });
  };

  /** The way of working goes to the chat just created, also when the user has left it. */
  const takeMode = (id: string) => {
    const { new: mode, ...modes } = store.get().modes;
    if (mode) store.set({ modes: { ...modes, [id]: mode } });
  };
  /** The user is taken along to the chat just created, and so is what was typed since. */
  const takeDraft = (id: string) => {
    const typed = store.get().drafts.new;
    if (!typed) return;
    setDraft(id, typed);
    setDraft("new", "");
  };

  async function loadList() {
    try {
      store.set({ list: { load: "ready", items: await history.list() } });
    } catch (error) {
      appLog.error("chats not read", { code: String(error) });
      store.set((s) => ({ list: { ...s.list, load: "failed" } }));
    }
  }

  /** `rows` with each answer that is not stored yet in its place. */
  function withUnsaved(chatId: string, rows: readonly StoredMessage[]) {
    const all = [...rows];
    for (const { questionId, rows: kept } of store.get().unsaved.filter((u) => u.chatId === chatId)) {
      const at = all.findIndex((m) => m.id === questionId) + 1;
      if (at === 0) continue;
      let end = at;
      while (end < all.length && all[end].role !== "user") end++;
      all.splice(at, end - at, ...kept);
    }
    return all;
  }

  const withUnbegun = (plans: PlanDoc[]) =>
    plans.map((plan): PlanDoc => (unbegun.has(plan.id) ? { ...plan, status: "draft" } : plan));

  /** A plan is kept here, also when the app closed right after its answer. */
  async function readPlans(id: string, rows: readonly StoredMessage[]) {
    let plans = await history.plans(id);
    const newest = plans.at(-1);
    if (newest && !newest.bodyMd && hasPlan(rows, newest.questionId)) {
      try {
        await history.savePlan(newest.id);
        plans = await history.plans(id);
      } catch (error) {
        // The answer is still there, as an ordinary one.
        appLog.error("plan not kept", { code: String(error) });
      }
    }
    return withUnbegun(plans);
  }

  async function readThread(id: string) {
    const [rows, compactions] = await Promise.all([history.messages(id), history.compactions(id)]);
    return { compactions, plans: await readPlans(id, rows), rows: withUnsaved(id, rows) };
  }

  async function open(id: string) {
    const thread = store.get().threads[id];
    // A running answer is newer than the database.
    if (thread?.live) return;
    setThread(id, { load: thread?.load === "ready" ? "ready" : "loading" });
    const { compactions } = store.get().threads[id];
    try {
      const read = await readThread(id);
      // A summary made or taken back meanwhile is newer than what was read.
      if (running.has(id) || store.get().threads[id]?.compactions !== compactions) return;
      setThread(id, { load: "ready", ...read });
      readAgain(id);
    } catch (error) {
      appLog.error("messages not read", { code: String(error) });
      setThread(id, { load: "failed" });
    }
  }

  /** A round that could not be saved or read takes the chat's words once the database has it. */
  function readAgain(id: string) {
    const { rounds, unsaved, threads } = store.get();
    const round = rounds[id];
    if (!round?.storeNotice || unsaved.some((u) => u.chatId === id)) return;
    const { rows, plans } = threads[id];
    const errorCode = round.state === "failed" ? (rows.at(-1)?.errorCode ?? round.errorCode) : null;
    patchRound(id, { ...wordsOf(rows, round.state, plans), errorCode, storeNotice: "" });
  }

  /** The list may be old: a model can be made again under the same name, to run elsewhere (75). */
  async function moved({ connection, model, place }: ChatRoute) {
    if (connection.dataRoute !== "on_device") return null;
    const [now] = await askPlaces(core.invoke, connection, [model], appLog);
    if (now === place) return null;
    reread(connection.id);
    if (now === "unknown") return isLocalPlace(place) ? PLACE_UNKNOWN : PLACE_LOST;
    const say = place === "unknown" ? placeFound : placeMoved;
    return say(placeLabel(connection, now));
  }

  /** FR-CONN-07, FR-FS-13: why this chat, with the files `waiting`, may not go to this model; `null` when it may. */
  async function refusalOf({ chatId, route }: SendInput, waiting: AttachmentBlock[] = []) {
    try {
      const isLocalOnly = (await core.invoke("chat_is_local_only", { conversationId: chatId })) as boolean;
      // The core keeps a folder's own rule: for what tools read there, and for the files below.
      const gate = gateRoute(route, { workspaceLocalOnly: isLocalOnly, folderLocalOnly: false }, []);
      if (!gate.allowed) return gate.reason;
      return (await moved(route)) ?? (await files.refusal(chatId, waiting, route));
    } catch (error) {
      appLog.error("local-only not read", { code: String(error) });
      return LOCAL_ONLY_NOT_READ;
    }
  }

  /** A round asked again is what it was: the core says so, whatever the message box is set to. */
  async function termsOf({ chatId, text, job, isRetry, isResume }: SendInput): Promise<Terms> {
    if (job?.kind === "regenerate") {
      const question = store.get().threads[chatId!].rows.find((m) => m.id === job.questionId);
      return { text: question ? textOf(question) : "", job };
    }
    const asked = { text, isResume, job };
    if (!isRetry || !chatId) return asked;
    const { rows } = store.get().threads[chatId];
    const question = [...rows].reverse().find((m) => m.role === "user" && textOf(m) !== RESUME_TEXT);
    const plans = await history.plans(chatId);
    // Half a plan is of no use: the whole of it is asked for again.
    if (question && plans.some((plan) => plan.questionId === question.id))
      return { text: textOf(question), isResume: false, job: { kind: "plan" } satisfies Job };
    const approved = plans.find((plan) => plan.runQuestionId === question?.id);
    if (!approved) return { ...asked, job: undefined };
    // The core would refuse it: the plan is a draft again, with comments it does not follow.
    if (!isResume && approved.comments.length) return { ...asked, refusal: UNSETTLED };
    return { ...asked, job: { kind: isResume ? "continue" : "approve", planId: approved.id } satisfies Job };
  }

  const setAttached = (key: string, change: (held: AttachmentBlock[]) => AttachmentBlock[]) =>
    store.set((s) => ({ attachments: { ...s.attachments, [key]: change(s.attachments[key] ?? []) } }));

  /** The core's file box; a refused file is not attached and the reason is told. */
  async function attach(chatId: string | null, route: ChatRoute | undefined) {
    const key = keyOf(chatId);
    setNotice(key, "");
    try {
      const got = await files.add(chatId, route?.canSeeImages !== false);
      if (!got) return;
      if (got.status === "refused") {
        const isUnseen = got.code === "attachment_no_vision";
        return setNotice(key, isUnseen ? noVision(route!.modelLabel) : refusalText(got.code, got.name));
      }
      const { attachmentId, name, mime, tokens } = got;
      setAttached(key, (held) => [...held, { type: "attachment", attachmentId, name, mime, tokens }]);
    } catch (error) {
      appLog.error("file not attached", { code: String(error) });
      setNotice(key, NOT_ATTACHED);
    }
  }

  function detach(chatId: string | null, attachmentId: string) {
    const key = keyOf(chatId);
    setAttached(key, (held) => held.filter((a) => a.attachmentId !== attachmentId));
    setNotice(key, "");
    void files.remove(attachmentId).catch((error) => appLog.error("file not removed", { code: String(error) }));
  }

  /** What goes with the words: those waiting in the box, or those of the question asked again. */
  function filesFor({ chatId, job, isRetry, isResume, noticeKey, queued }: SendInput): AttachmentBlock[] {
    const rows = chatId ? (store.get().threads[chatId]?.rows ?? []) : [];
    // A queued message is its words only; what waits in the box stays there.
    if (isResume || queued) return [];
    if (job?.kind === "regenerate" || isRetry) {
      const isAsked = (m: StoredMessage) =>
        job?.kind === "regenerate" ? m.id === job.questionId : m.role === "user" && textOf(m) !== RESUME_TEXT;
      const question = rows.filter(isAsked).at(-1);
      return question ? attachmentsOf(blocksOf(question)) : [];
    }
    const isTyped = !noticeKey && (!job || job.kind === "plan");
    return isTyped ? (store.get().attachments[keyOf(chatId)] ?? []) : [];
  }

  async function beginTurn(id: string, text: string, job: Job | undefined, attached: AttachmentBlock[]) {
    const blocks: ContentBlock[] = [...attached, { type: "text", text }];
    if (!job || job.kind === "continue") return history.beginTurn(id, blocks);
    if (job.kind === "regenerate") return history.regenerate(id, job.questionId);
    if (job.kind === "plan") return history.beginPlan(id, blocks);
    if (job.kind === "revise") return history.revisePlan(id, job.planId, job.commentIds, blocks);
    const open = unbegun.get(job.planId);
    // Ends the turn that never began, which is what makes the plan a draft again in the core.
    if (open) await history.saveAnswer(open.turnId, [], "error", open.modelLabel);
    unbegun.delete(job.planId);
    return history.approvePlan(id, job.planId, blocks);
  }

  /** Stores the question first; `null` when nothing may be sent. */
  async function begin(input: SendInput, attached: AttachmentBlock[], signal: AbortSignal) {
    const { chatId, text } = input;
    const key = keyFor(input);
    try {
      const id = chatId ?? emptyIds.get(key) ?? (await history.create(titleOf(text)));
      if (!chatId) emptyIds.set(key, id);
      if (signal.aborted) {
        setNotice(key, STOPPED);
        return null;
      }
      const { refusal, ...terms } = await termsOf(input);
      if (refusal) {
        setNotice(key, refusal);
        return null;
      }
      // Core opens a queued turn with the words it holds, which are the ones to send.
      const turn = input.queued
        ? await queue.send(input.queued.itemId)
        : await beginTurn(id, terms.text, terms.job, attached);
      // Shows the item as being sent, and so locked, while its round runs.
      if (input.queued) void queue.load(id);
      if (!chatId) emptyIds.delete(key);
      // They are the question's now.
      const isTaken = (a: AttachmentBlock) => attached.some((b) => b.attachmentId === a.attachmentId);
      setAttached(keyOf(chatId), (held) => held.filter((a) => !isTaken(a)));
      return { id, ...terms, ...turn, attached };
    } catch (error) {
      appLog.error("message not stored", { code: String(error) });
      // The queue says why it held.
      if (input.queued) return null;
      if (input.job?.kind === "regenerate") {
        setNotice(key, NOT_REMADE);
        return null;
      }
      const isTyped = store.get().drafts[key]?.trim() === text;
      setNotice(key, isTyped ? NOT_SENT_TYPED : NOT_SENT);
      return null;
    }
  }

  /** `null` when nothing may be sent, which the user is told. */
  async function start(input: SendInput, { signal }: AbortController) {
    // A runtime that hangs keeps the check waiting for seconds; a stop does not wait for it.
    const stopped = new Promise<string>((done) => signal.addEventListener("abort", () => done(STOPPED)));
    const attached = filesFor(input);
    const notice = await Promise.race([refusalOf(input, attached), stopped]);
    // Also takes away the refusal of the try before.
    setNotice(keyFor(input), notice ?? "");
    if (notice) return null;
    let contents: Map<string, Content>;
    try {
      // Read before the question is stored: a file that may not go holds the whole message back.
      contents = await Promise.race([contentsFor(input, attached), stopped.then((why) => Promise.reject(why))]);
    } catch (error) {
      setNotice(keyFor(input), error instanceof Error ? error.message : String(error));
      return null;
    }
    const turn = await begin(input, attached, signal);
    return turn && { ...turn, contents };
  }

  async function contentsFor(input: SendInput, attached: AttachmentBlock[]) {
    const { chatId, route } = input;
    const canSeeImages = route.canSeeImages !== false;
    if (!canSeeImages && attached.some((a) => isImage(a.mime))) throw new Error(noVision(route.modelLabel));
    const asked = asSent(input, attached);
    if (!asked) return new Map<string, Content>();
    return contentsOf(asked.messages, files, {
      conversationId: chatId,
      question: typedIn(asked.before.rows, asked.text),
      canSeeImages,
      readBefore: readBefore(asked.messages, asked.plan),
    });
  }

  /** Nothing is sent until the user has chosen the words, or stops. */
  function askWords(id: string, { original, rewritten }: RewriteProposal) {
    setThread(id, { rewrite: { original, rewritten, isEditing: false } });
    return new Promise<RewriteChoice>((answer) => deciding.set(id, { answer }));
  }

  /** The words are gone from the message box again, and what was there before is back. */
  function endWords(id: string, isStopped = false) {
    const { draft } = deciding.get(id) ?? {};
    deciding.delete(id);
    if (!store.get().threads[id]?.rewrite) return;
    setThread(id, { rewrite: null });
    // After a stop the words being edited stay, when nothing else was there.
    if (draft || (draft === "" && !isStopped)) setDraft(id, draft);
  }

  /** `isAlways`: "ไม่ต้องถามอีก" was ticked. */
  async function chooseWords(id: string, decision: "accept" | "reject", isAlways = false) {
    const waiting = deciding.get(id);
    if (!waiting) return;
    // First, so another button pressed while the tick is being stored changes nothing.
    waiting.answer({ decision });
    if (isAlways) await brain.setRewriteAuto(id, true);
  }

  function editWords(id: string) {
    const [waiting, rewrite] = [deciding.get(id), store.get().threads[id]?.rewrite];
    if (!waiting || !rewrite) return;
    waiting.draft = store.get().drafts[id] ?? "";
    setDraft(id, rewrite.rewritten);
    setThread(id, { rewrite: { ...rewrite, isEditing: true } });
  }

  /** `false` when no edited message was waiting for this. */
  function sendWords(id: string, text: string) {
    const [waiting, rewrite] = [deciding.get(id), store.get().threads[id]?.rewrite];
    if (!waiting || !rewrite?.isEditing || !text.trim()) return false;
    const editedText = text.trim();
    waiting.answer(editedText === rewrite.original ? { decision: "reject" } : { decision: "edit", editedText });
    return true;
  }

  async function deliver(input: SendInput, onCreated: (id: string) => void) {
    const { chatId, route, chosenBy, isDirect } = input;
    const before = chatId ? upTo(store.get().threads[chatId], input.job) : EMPTY;
    if (chatId && !before && store.get().threads[chatId]) return setNotice(keyFor(input), ANOTHER_BRANCH);
    if (before?.load !== "ready" || before.live) return;
    // An answer made again is asked for with the words its question was sent with.
    const askedAgain = input.job?.kind === "regenerate" ? input.job.questionId : null;
    const sentText = chatId && store.get().threads[chatId].rows.find((m) => m.id === askedAgain)?.sentText;
    if (chatId && switching.has(chatId)) return setNotice(keyFor(input), SWITCHING);
    if (before.isCompacting) return setNotice(keyFor(input), COMPACTING);
    const room = roomFor(input);
    if (room && !room.saved && !input.summarizer) return setNotice(keyFor(input), TOO_LONG);
    if (starting) {
      const isSecondPress = starting.input.chatId === chatId && starting.input.text === input.text;
      if (!isSecondPress) setNotice(keyFor(input), CHECKING_OTHER);
      return;
    }
    const last = chatId ? store.get().rounds[chatId] : undefined;
    const isToolless = input.isToolless || (input.isRetry && last?.isToolless);
    const controller = new AbortController();
    starting = { input, controller };
    if (chatId) setThread(chatId, { isStarting: true });
    const turn = await start({ ...input, text: input.isResume ? RESUME_TEXT : input.text.trim() }, controller);
    starting = undefined;
    afterStart.splice(0).forEach((done) => done());
    // An import may have cleared the thread meanwhile.
    if (chatId && store.get().threads[chatId]) setThread(chatId, { isStarting: false });
    if (!turn) return;

    const { id, turnId, messageId, job, text, isResume, attached, contents } = turn;
    const isApproval = job?.kind === "approve";
    const contentJson = JSON.stringify([...attached, { type: "text", text }]);
    const question = row({ id: messageId, role: "user", contentJson, sentText });
    const going = contextOf(before, question, { job, isResume }, route);
    const { cut, plan: need, dropped } = going;
    const { messages: sent, blobs, warnings } = filled(going.messages, contents);
    running.set(id, controller);
    const live = { text: "", modelLabel: route.modelLabel, startedAt: Date.now() };
    const round = {
      modelLabel: route.modelLabel,
      account: route.connection.name,
      startedAt: live.startedAt,
      isToolless,
    };
    const unended = { notice: "", storeNotice: "", errorCode: null, retryLabel: null, endedAt: null, isSeen: false };
    setRound(id, { ...round, ...unended, state: "running", isPreparing: !isResume });
    // Not a round that replaced this one, or that an import took away.
    const patchOwnRound = (patch: Partial<Round>) => {
      if (store.get().rounds[id]?.startedAt === round.startedAt) patchRound(id, patch);
    };
    const key = keyFor(input);
    const isAgain = job?.kind === "regenerate";
    // A queued message has its own press; the box's is for the words still in the box.
    const isRaw = input.queued?.isRaw ?? (!isResume && !isApproval && !isAgain && brain.takeRaw(key));
    setThread(id, {
      load: "ready",
      rows: [...before.rows, question],
      plans: begun(before.plans, job),
      live,
      notice: "",
    });
    // Whatever was typed while the question was being stored stays.
    const isTyped = !isResume && !isAgain && !input.queued;
    if (isTyped && store.get().drafts[key]?.trim() === text) setDraft(key, "");
    // Another screen's message leaves the way of working picked on the new chat for the new chat.
    if (!chatId && !input.noticeKey) takeMode(id);
    if (!chatId) onCreated(id);
    void loadList();
    // The user turned the step off for this chat: when that is not kept, this message still skips it.
    // Another screen's message leaves the switch chosen on the new chat for the new chat.
    const isSwitchKept = !!chatId || !!input.noticeKey || (await brain.adopt(id));

    let shown: LiveAnswer = live;
    const show = (patch: Partial<LiveAnswer>) => setThread(id, { live: (shown = { ...shown, ...patch }) });

    const isApproved = isApproval || job?.kind === "continue";
    if (need && !need.saved && input.summarizer) setThread(id, { notice: SUMMARIZING });
    const compaction =
      need && (need.saved || input.summarizer)
        ? { ...need, summarizer: await summarizerFor(id, route, input.summarizer) }
        : undefined;
    const offer = dropped.length ? offerOf(going.whole, going.asking, going) : null;
    const sending = {
      chatId: id,
      question: going.asking.question,
      contents,
      warnings,
      canSeeImages: route.canSeeImages !== false,
    };
    const addBack = offer && {
      ...offer,
      withTurns: async (ids: readonly string[]) => {
        const wider = await widerBy(offer.withTurns(ids), sending);
        return wider && { ...wider, compaction };
      },
    };
    const statusBefore = route.connection.status;
    const result = await runTurn(
      {
        conversationId: id,
        turnId,
        messages: sent,
        blobs,
        warnings,
        compaction,
        dropped,
        ...(addBack && { addBack }),
        route,
        chosenBy,
        signal: controller.signal,
        partial: cut && textOf(cut),
        isDirect: isDirect || isRaw || !isSwitchKept,
        isResume,
        // Another screen has nowhere to show it, and the rounds of a plan have a page of their own.
        canRewrite: !isResume && !job && !input.noticeKey,
        // The same: what answered has to be plain to see, with the button to ask the model instead.
        // It would answer without having read the files.
        canAnswerHere: !isResume && !job && !input.noticeKey && !attached.length,
        // Comments on a plan quote the model, and what is sent again was read the first time.
        isTyped: !isResume && !input.isRetry && (!job || job.kind === "plan"),
        isToolless,
        stage: job && !isAgain ? (isApproved ? "approved" : "planning") : undefined,
      },
      { ...deps, brain: prepared(brain.stepOf(id), (isPreparing) => patchOwnRound({ isPreparing })) },
      {
        onText: (answer) => {
          show({ text: answer });
          setThread(id, { notice: "" });
        },
        onSteps: (steps) => {
          const calls = callsOf(steps.flatMap((step) => step.blocks));
          if (calls.length) show({ calls });
          if (calls.length && store.get().threads[id]?.notice === SUMMARIZING) setThread(id, { notice: "" });
        },
        onWait: () => setThread(id, { notice: WAITING }),
        onRewrite: async (proposal) => {
          patchOwnRound({ isDeciding: true });
          show({ isAwaited: true });
          const choice = await askWords(id, proposal);
          endWords(id);
          patchOwnRound({ isDeciding: false });
          show({ isAwaited: false });
          return choice;
        },
        onPlaceChanged: () => reread(route.connection.id),
      },
    );
    running.delete(id);
    // Stopped before a choice.
    endWords(id, true);
    if (route.connection.status !== statusBefore) onStatus();
    if (!result.isSent && isApproval) unbegun.set(job.planId, { turnId, modelLabel: route.modelLabel });
    const turnIds = { chatId: id, turnId, questionId: messageId };
    const isStopped = controller.signal.aborted;
    if (!isStopped) queue.expect(id);
    // A turn that never began still has to end, or it stays in the place of the answer there was.
    let isClosed = true;
    if (isAgain && !result.isSent)
      await history.saveAnswer(turnId, [], "error", route.modelLabel).catch((error) => {
        isClosed = false;
        appLog.error("turn not ended", { code: String(error) });
      });
    const settled = await settle(turnIds, result, isStopped);
    if (!isClosed) setThread(id, { notice: REMAKE_NOT_CLOSED });
    const ending = !isAgain
      ? settled
      : isClosed
        ? await settleAgain(turnIds, settled, isStopped, result.isSummaryFailed)
        : { ...settled, notice: REMAKE_NOT_CLOSED, retryLabel: null };
    const { modelLabel, brainAnswer } = result;
    const by = { modelLabel, account: brainAnswer ? "ในเครื่อง" : round.account };
    patchOwnRound({ ...ending, ...by, endedAt: Date.now(), isDeciding: false, isSeen: viewed === id });
    // FR-QUEUE-02, 04: only a whole answer lets the next item go; a cut one did not end well.
    const isWell = ending.state === "done" && !ending.storeNotice && !CUT_SHORT.includes(result.stopReason ?? "");
    if (isWell && !isStopped) void queue.next(id);
    // The stop button and the emergency stop have said their own reason already.
    else void queue.pause(id, "turn_failed");
    // Beside the chat: the next message does not wait for it.
    if (!isPaused)
      void memory.write(turnId).catch((error) => appLog.error("memory not written", { code: String(error) }));
  }

  /** The model asked for, or the one being sent to when this chat may not go to the other any more. */
  async function summarizerFor(chatId: string, route: ChatRoute, asked = route) {
    const isAllowed = asked === route || !(await refusalOf({ chatId, text: "", route: asked }));
    return isAllowed ? asked : route;
  }

  /** The plan a round works on, and the question that started that work when it was not this one. */
  function approvedFor(
    { plans, rows }: Stored,
    { job, isRetry, isResume }: Pick<SendInput, "job" | "isRetry" | "isResume">,
  ) {
    if (job?.kind === "approve") return { approved: plans.find((plan) => plan.id === job.planId) };
    const question = rows.filter((m) => m.role === "user" && textOf(m) !== RESUME_TEXT).at(-1);
    const approved =
      job?.kind === "continue"
        ? plans.find((plan) => plan.id === job.planId)
        : isRetry && question
          ? plans.find((plan) => plan.runQuestionId === question.id)
          : undefined;
    return { approved, goAheadId: isResume ? approved?.runQuestionId : undefined };
  }

  /** The whole chat with the question, and the plan it works on when that is not in its place. */
  function sentOf(before: Stored, question: StoredMessage, terms: Pick<SendInput, "job" | "isRetry" | "isResume">) {
    const cutIndex = terms.isResume ? cutAt(before.rows) : -1;
    const rows = cutIndex >= 0 ? before.rows.slice(0, cutIndex) : withoutResent([...before.rows, question]);
    const messages = rows.map(toCanonical);
    const { approved, goAheadId = question.id } = approvedFor(before, terms);
    const at = approved ? messages.findIndex((m) => m.id === goAheadId) : -1;
    const sent = at >= 0 ? withPlan(messages, at, approved!) : messages;
    const plan = approved ?? before.plans.find((p) => terms.job && "planId" in terms.job && p.id === terms.job.planId);
    return {
      cut: before.rows[cutIndex],
      sent,
      insertedId: sent === messages ? undefined : approved!.id,
      planTurns: [plan?.questionId, plan?.runQuestionId].filter((id) => !!id) as string[],
    };
  }

  /**
   * What of that goes to this model: the turns that matter, those brought back and the plan's. One that
   * did not answer last gets the whole chat with its first question (FR-CTX-01).
   */
  function contextOf(
    before: Stored,
    question: StoredMessage,
    terms: Pick<SendInput, "job" | "isRetry" | "isResume">,
    { contextWindow = null, modelLabel }: NextRoute,
  ) {
    const { cut, sent, insertedId, planTurns } = sentOf(before, question, terms);
    const restored = before.rows.filter((m) => m.isRestored).map((m) => m.id);
    const author = lastAuthor(withoutResent([...before.rows, question]));
    const isSwitched = !!author && !!modelLabel && author !== modelLabel;
    const asking = {
      contextWindow,
      question: typedIn(before.rows, textOf(question)),
      compactions: before.compactions,
      keep: isSwitched ? sent.map((m) => m.id) : [...restored, ...planTurns],
      insertedId,
    };
    const assembled = assemble(sent, asking);
    return { cut, insertedId, whole: sent, asking, ...assembled };
  }

  /** What goes with the turns Mini Brain added; `null` when the user would have to be told more than before. */
  async function widerBy(
    wider: Assembled | null,
    { chatId, question, contents, warnings, canSeeImages }: Sending,
  ): Promise<Pick<Wider, "messages" | "blobs" | "dropped"> | null> {
    if (!wider) return null;
    const behindSummary = readBefore(wider.messages, wider.plan);
    const attached = wider.messages.slice(behindSummary).flatMap((m) => attachmentsOf(m.blocks));
    const isAllRead = attached.every((a) => contents.has(a.attachmentId) || (isImage(a.mime) && !canSeeImages));
    const read = isAllRead
      ? contents
      : await contentsOf(wider.messages, files, {
          conversationId: chatId,
          question,
          canSeeImages,
          readBefore: behindSummary,
        });
    const { warnings: now, ...sent } = filled(wider.messages, read);
    return now.join() === warnings.join() ? { ...sent, dropped: wider.dropped } : null;
  }

  const asked = (text: string, attached: AttachmentBlock[] = []) =>
    row({ id: "asked", role: "user", contentJson: JSON.stringify([...attached, { type: "text", text }]) });
  /** As if the last question were asked again, for what is said of a chat between two messages. */
  const goingNow = (thread: Stored, next: NextRoute) =>
    contextOf(thread, asked(typedIn(thread.rows, RESUME_TEXT)), {}, next);

  /** The messages that would go along with these words, for the estimate before sending. */
  function historyFor(chatId: string | null, text: string, route: Partial<ChatRoute> = {}) {
    const thread = chatId ? store.get().threads[chatId] : undefined;
    if (!thread) return [];
    const { messages, plan } = contextOf(thread, asked(text), {}, route);
    const sent = plan?.saved ? withSummary(messages, plan.count, plan.saved.summary) : messages;
    return sent.slice(0, -1);
  }

  /** "ดึงกลับ": the turn goes with every later question of the chat; `null`, or why it does not. */
  async function restoreTurn(chatId: string, itemRef: string, contextWindow: number | null) {
    const withIt = ({ rows }: Thread) => rows.map((m) => (m.id === itemRef ? { ...m, isRestored: true } : m));
    const thread = store.get().threads[chatId];
    if (thread.isStarting || thread.live) return NOT_NOW;
    const { plan } = goingNow({ ...thread, rows: withIt(thread) }, { contextWindow });
    if (plan && !plan.saved) return NOT_FITTING;
    try {
      await history.restoreItem(chatId, itemRef);
    } catch (error) {
      appLog.error("turn not brought back", { code: String(error) });
      return NOT_RESTORED;
    }
    // An import may have cleared the thread meanwhile.
    const now = store.get().threads[chatId];
    if (now) setThread(chatId, { rows: withIt(now) });
    return null;
  }

  /** The chat as it would go to the model if this were sent now; files by their size only. */
  function asSent(input: SendInput, attached: AttachmentBlock[]): Asked | null {
    const { chatId, route, job } = input;
    const thread = chatId ? store.get().threads[chatId] : EMPTY;
    const before = upTo(thread, job);
    if (!thread || !before) return null;
    const revised = job?.kind === "revise" && planOf(chatId!, job.planId);
    const approved = job?.kind === "approve" && planOf(chatId!, job.planId);
    const text = revised ? commentText(revised) : approved ? goAheadText(approved) : input.text.trim();
    const again = job?.kind === "regenerate" ? thread.rows[before.rows.length] : undefined;
    const question = again ?? asked(text, attached);
    return { before, text: textOf(question), ...contextOf(before, question, input, route) };
  }

  /** What of the chat has to be summarised to be sent to this model; `null` when nothing. */
  function roomFor(input: SendInput): Room | null {
    const going = input.chatId ? asSent(input, filesFor(input)) : null;
    if (!going) return null;
    const { messages: sent, insertedId, plan, dropped } = going;
    const isCounted = (m: CanonicalMessage) => m.role !== "tool" && m.id !== insertedId;
    const messageCount = sent.slice(0, plan?.count).filter(isCounted).length;
    return plan && { ...plan, messageCount, cutCount: dropped.length };
  }

  /** Runs with the chat held, so no message leaves in the middle; the reason when it did not work. */
  async function whileHeld(chatId: string, work: (thread: Thread, signal: AbortSignal) => Promise<string | null>) {
    const thread = store.get().threads[chatId];
    if (isPaused) return IMPORTING;
    const isBusy = running.has(chatId) || switching.has(chatId) || starting?.input.chatId === chatId;
    if (thread?.load !== "ready" || thread.live || thread.isCompacting || isBusy) return CHAT_BUSY;
    const controller = new AbortController();
    running.set(chatId, controller);
    setThread(chatId, { isCompacting: true });
    const done = work(thread, controller.signal).finally(() => {
      running.delete(chatId);
      // An import may have cleared the thread meanwhile.
      if (store.get().threads[chatId]) setThread(chatId, { isCompacting: false });
      if ([COMPACTING, COMPACTING_BRANCH].includes(store.get().notices[chatId])) setNotice(chatId, "");
    });
    const held = done.then(() => {});
    sends.add(held);
    void held.finally(() => sends.delete(held));
    return done;
  }

  const compact = createCompactNow({
    threadOf: (chatId) => store.get().threads[chatId],
    goingNow: (thread, next) => goingNow(thread, next).messages.slice(0, -1),
    toCanonical,
    whileHeld,
    setCompactions: (chatId, compactions) => setThread(chatId, { compactions }),
    refusalOf: (chatId, route) => refusalOf({ chatId, text: "", route }),
    history,
    files,
    summary: deps,
  });
  const stopCompacting = (chatId: string) => {
    if (store.get().threads[chatId]?.isCompacting) running.get(chatId)?.abort();
  };

  function send(input: SendInput, onCreated: (id: string) => void) {
    if (isPaused) {
      setNotice(keyFor(input), IMPORTING);
      return Promise.resolve();
    }
    const sending = deliver(input, onCreated);
    sends.add(sending);
    return sending.finally(() => sends.delete(sending));
  }

  const planOf = (chatId: string, planId: string) =>
    store.get().threads[chatId]?.plans.find((plan) => plan.id === planId);

  /** "ส่งความเห็นให้ปรับแผน": every comment on the plan, also those an earlier try took along. */
  async function revisePlan({ chatId, planId, ...model }: PlanInput) {
    const plan = planOf(chatId, planId);
    if (!plan?.comments.length) return setNotice(chatId, NO_COMMENT);
    const job: Job = { kind: "revise", planId, commentIds: plan.comments.map((c) => c.id) };
    await send({ chatId, text: commentText(plan), job, ...model }, () => {});
  }

  /** "ดำเนินการต่อ". It permits no tool: the round asks as any other. */
  async function approvePlan({ chatId, planId, ...model }: PlanInput) {
    const plan = planOf(chatId, planId);
    if (plan?.comments.length) return setNotice(chatId, UNSETTLED);
    const text = plan ? goAheadText(plan) : "";
    await send({ chatId, text, job: { kind: "approve", planId }, ...model }, () => {});
  }

  /** `false` when the core did not take the change, which answers what the comments of a plan are after it. */
  async function changeComments(
    chatId: string,
    change: () => Promise<(comments: PlanComment[], planId: string) => PlanComment[]>,
  ) {
    let after: Awaited<ReturnType<typeof change>>;
    try {
      after = await change();
    } catch (error) {
      appLog.error("plan comment not kept", { code: String(error) });
      return false;
    }
    try {
      setThread(chatId, { plans: withUnbegun(await history.plans(chatId)) });
    } catch (error) {
      appLog.error("plans not read", { code: String(error) });
      const plans = store.get().threads[chatId]?.plans ?? [];
      setThread(chatId, { plans: plans.map((plan) => ({ ...plan, comments: after(plan.comments, plan.id) })) });
    }
    return true;
  }
  const addPlanComment = (chatId: string, planId: string, quote: string, text: string) =>
    changeComments(chatId, async () => {
      const added = await history.addPlanComment(planId, quote, text);
      return (comments, id) => (id === planId ? [...comments, added] : comments);
    });
  const deletePlanComment = (chatId: string, commentId: string) =>
    changeComments(chatId, async () => {
      await history.deletePlanComment(commentId);
      return (comments) => comments.filter((comment) => comment.id !== commentId);
    });

  /** The database is the record of what happened; what could not be saved stays on screen. */
  async function settle(
    { chatId, turnId, questionId }: Pick<Unsaved, "chatId" | "turnId" | "questionId">,
    result: TurnResult,
    isStopped: boolean,
  ): Promise<Ending> {
    if (!result.isSent) {
      const plans = withUnbegun(store.get().threads[chatId]?.plans ?? []);
      setThread(chatId, { plans, live: null, notice: NOT_STARTED });
      return { state: "failed", notice: NOT_STARTED, storeNotice: "", errorCode: null, retryLabel: "ลองใหม่" };
    }
    const made = rowsOf(turnId, result);
    const notice = result.warnings.join(" · ");
    // An import may have cleared the thread meanwhile.
    const shown = () => store.get().threads[chatId]?.rows ?? [];
    if (!result.isSaved) {
      const item = { chatId, turnId, questionId, rows: made, save: result.saveAgain };
      store.set((s) => ({ unsaved: [...s.unsaved, item] }));
      setThread(chatId, { rows: withUnsaved(chatId, shown()), live: null, notice: NOT_SAVED });
      return { ...endingOf(made, result, isStopped), storeNotice: NOT_SAVED };
    }
    try {
      const { rows, plans, compactions } = await readThread(chatId);
      setThread(chatId, { rows, plans, compactions, live: null, notice });
      return endingOf(rows, result, isStopped, plans);
    } catch (error) {
      appLog.error("messages not read", { code: String(error) });
      setThread(chatId, { rows: [...shown(), ...made], live: null, notice: NOT_READ });
      return { ...endingOf(made, result, isStopped), storeNotice: NOT_READ };
    }
  }

  /** An answer made again that came to nothing leaves the chat as it was, and says so. */
  async function settleAgain(
    { chatId, questionId }: Pick<Unsaved, "chatId" | "questionId">,
    ending: Ending,
    isStopped: boolean,
    isSummaryFailed: boolean,
  ): Promise<Ending> {
    if (ending.storeNotice) return ending;
    try {
      const read = await readThread(chatId);
      if (read.rows.some((m) => m.id === questionId)) return ending;
      const failed = isSummaryFailed ? COMPACTION_FAILED : NOT_REMADE;
      const notice = isStopped ? REMAKE_STOPPED : failed;
      setThread(chatId, { ...read, notice });
      const errorCode = isStopped ? null : (ending.errorCode ?? "unknown");
      return { ...ending, state: isStopped ? "stopped" : "failed", notice, errorCode, retryLabel: null };
    } catch (error) {
      appLog.error("messages not read", { code: String(error) });
      return ending;
    }
  }

  /** The chat goes on from this answer, with what followed it. */
  async function switchBranch(chatId: string, questionId: string) {
    if (store.get().threads[chatId]?.isCompacting) return setNotice(chatId, COMPACTING_BRANCH);
    if (running.has(chatId) || starting?.input.chatId === chatId || switching.has(chatId)) return;
    switching.add(chatId);
    try {
      await history.switchBranch(chatId, questionId);
      setThread(chatId, { ...(await readThread(chatId)), notice: "" });
    } catch (error) {
      appLog.error("branch not shown", { code: String(error) });
      setThread(chatId, { notice: BRANCH_NOT_SHOWN });
    } finally {
      switching.delete(chatId);
    }
  }

  /** A second press while the first is still saving would be refused by the core and look like a failure. */
  function saveAgain(chatId: string) {
    const current = saving.get(chatId) ?? saveUnsaved(chatId).finally(() => saving.delete(chatId));
    saving.set(chatId, current);
    return current;
  }

  async function saveUnsaved(chatId: string) {
    for (const item of store.get().unsaved.filter((u) => u.chatId === chatId)) {
      if (!(await item.save())) return setThread(chatId, { notice: NOT_SAVED });
      store.set((s) => ({ unsaved: s.unsaved.filter((u) => u !== item) }));
    }
    setThread(chatId, { notice: "" });
    await open(chatId);
  }

  const stop = (id: string, now = Date.now()) => {
    const startedAt = store.get().threads[id]?.live?.startedAt ?? 0;
    const controller = running.get(id);
    if (now - startedAt < STOP_GUARD_MS || !controller) return;
    // Before the abort: the next item must not go in between.
    if (!store.get().threads[id]?.isCompacting) void queue.pause(id, "user_stopped");
    controller.abort();
  };
  const stopAll = () => {
    starting?.controller.abort();
    running.forEach((controller) => controller.abort());
    void evals.stop();
  };
  /** "หยุดทุกงาน": the core stops what it holds too, and writes it to the audit log. */
  const stopEverything = () => {
    stopAll();
    void core
      .invoke("emergency_stop", {})
      .catch((error) => appLog.error("stop not recorded", { code: String(error) }))
      .then(toolStore.refresh)
      .then(queue.reloadAll);
  };
  /** Before an import, which ends unfinished turns: all answers are stopped and stored; no sends until `resume`. */
  const pause = async () => {
    isPaused = true;
    stopAll();
    await Promise.allSettled([...sends, evals.stop()]);
    await brain.stopAll();
    for (const id of new Set(store.get().unsaved.map((u) => u.chatId))) await saveAgain(id);
  };
  const resume = () => {
    isPaused = false;
    const isKept = ([, notice]: [string, string]) => notice !== IMPORTING;
    store.set((s) => ({ notices: Object.fromEntries(Object.entries(s.notices).filter(isKept)) }));
  };
  /** After an import: everything on screen may be stale. Returns the chats that are there now. */
  const reload = async () => {
    stopAll();
    emptyIds.clear();
    unbegun.clear();
    store.set({ threads: {}, rounds: {}, attachments: {} });
    queue.clear();
    await Promise.all([loadList(), queue.loadCounts()]);
    const ids = new Set(store.get().list.items.map((c) => c.id));
    store.set((s) => ({ unsaved: s.unsaved.filter((u) => ids.has(u.chatId)) }));
    return ids;
  };

  return {
    store,
    tools: toolStore,
    queue,
    memory,
    brain,
    evals,
    loadList,
    open,
    send,
    attach,
    detach,
    chooseWords,
    editWords,
    sendWords,
    stop,
    stopEverything,
    saveAgain,
    pause,
    resume,
    revisePlan,
    approvePlan,
    switchBranch,
    roomFor,
    historyFor,
    restoreTurn,
    compact: { ...compact, stop: stopCompacting },
    addPlanComment,
    deletePlanComment,
    setDraft,
    setMode: (key: string, mode: Mode) => store.set((s) => ({ modes: { ...s.modes, [key]: mode } })),
    setNotice,
    clearNotice: (key: string) => setNotice(key, ""),
    takeDraft,
    reload,
    view,
  };
}

let app: ReturnType<typeof createChats> | undefined;
/** Only for the app (`liveCore()` not null). */
export const appChats = () =>
  (app ??= createChats(
    liveCore()!,
    (id) => void appConnections().discover(id),
    () => appConnections().refresh(),
    (modelChoiceId) => {
      const { items, models } = appConnections().store.get();
      return choicesOf(items, models).find((c) => c.id === modelChoiceId);
    },
  ));
