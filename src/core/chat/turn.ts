/** One question to one model: streamed, traced, recorded, and stored as it happens. */
import {
  BRAIN_LABEL,
  type Brain,
  type BrainOutcome,
  type ContextOffer,
  type LargeModel,
  type LocalAnswer,
} from "../brain/brain";
import type { RewriteChoice, RewriteProposal } from "../brain/brain";
import type { createLogger } from "../log";
import type { UsageRecord } from "../obs/record";
import type { ContextPart, TraceInput } from "../obs/store";
import { COMPACTION_FAILED, tracedTurn } from "../obs/turn";
import type { Connection, DataRoute, ProviderClient } from "../providers/connections/types";
import type { ModelPlace } from "../providers/connections/place";
import type { ChatDeps, ChatTarget } from "../providers/stream/chat";
import { errorEvent } from "../providers/stream/errors";
import { recordOutcome } from "../providers/stream/readiness";
import type { CanonicalMessage, CanonicalRequest, ContentBlock, ToolDefinition } from "../schema/content";
import type { ContextItem } from "../schema/context-item";
import type { MessageStatus } from "../schema/message";
import { tokensOfAll, withSummary, type CompactionPlan } from "../context/compaction/plan";
import { contextItems, type DroppedTurn } from "../context/select/select";
import { partsOf, scaledTo, type SystemParts } from "../context/ledger/ledger";
import { PLAN_PROMPTS, type PlanStage } from "../plan/prompts";
import { definitionsOf, readingOnly } from "../tools/commands";
import { memoryText, type MemoryText } from "../memory/context";
import type { Memory, TurnMemory } from "../memory/memory";
import { ARE_TOOLS_OFFERED } from "../tools/offered";
import { withWords, type BrainAnswer, type History } from "./history";
import { summaryBy } from "./summary";
import { toolLoop, type LoopInput, type ToolAccess } from "./tool-loop";
import { createTurnLog, type Step } from "./turn-log";

/** A model through one connection, with what is recorded about it. */
export interface ChatRoute {
  connection: Connection;
  model: string;
  modelLabel: string;
  routeId: string;
  /** Of the model, which may run elsewhere than its connection points. */
  dataRoute: DataRoute;
  /** `false` only when the model is known not to read images; unknown counts as able. */
  canSeeImages?: boolean;
  /** As the user was told. */
  place: ModelPlace;
  quirks: Record<string, unknown>;
  /** Per million tokens; `null` when unknown. */
  priceInMicros: number | null;
  priceOutMicros: number | null;
  /** Tokens it takes; `null` or left out when unknown. */
  contextWindow?: number | null;
}

/** Who chose the model of a turn; `carried` is the user's last pick, taken along by the app. */
export type Chooser = "user" | "carried" | "system";

const ROUTING_RULES: Record<Chooser, string> = {
  user: "คุณเลือกโมเดลเอง",
  carried: "ระบบเลือกให้: ใช้โมเดลที่คุณเลือกไว้ล่าสุด",
  system: "ระบบเลือกโมเดลให้",
};
// A choice kept by an earlier version does not say who made it.
const CHOOSER_UNKNOWN = "ไม่ได้บันทึกว่าใครเลือกโมเดล";

export interface TurnInput {
  conversationId: string;
  turnId: string;
  /** The conversation so far, in order, ending with the question. */
  messages: CanonicalMessage[];
  /** What the user has to know of what is sent. */
  warnings?: readonly string[];
  /** The bytes of the images among them. */
  blobs?: CanonicalRequest["blobs"];
  route: ChatRoute;
  chosenBy?: Chooser;
  signal: AbortSignal;
  /** The text of a cut answer to continue; `messages` then ends before it. */
  partial?: string;
  /** "ส่งดิบ": past Mini Brain (FR-BRAIN-07). */
  isDirect?: boolean;
  /** "ลองต่อ": the stored question is the app's own words, so Mini Brain is not asked; nor of an approval. */
  isResume?: boolean;
  /** The question is new and in the user's own words: memory may be made of it (FR-MEM-03). */
  isTyped?: boolean;
  /** The user is there to see an adjusted message before it goes (FR-BRAIN-05). */
  canRewrite?: boolean;
  /** Mini Brain may answer it from memory by itself (FR-BRAIN-13). */
  canAnswerHere?: boolean;
  /** No tool is offered, and a call the model makes anyway is refused. */
  isToolless?: boolean;
  /** A round of "วางแผนก่อนทำ"; left out for an ordinary one. */
  stage?: PlanStage;
  /** The window has no room for all of `messages`, and the user agreed to a summary of the oldest. */
  compaction?: CompactionPlan & { summarizer: ChatRoute };
  /** Older turns that are not among `messages` (FR-CTX-18). */
  dropped?: readonly DroppedTurn[];
  /** Those of them Mini Brain may add back. */
  addBack?: ContextOffer & { withTurns: (ids: readonly string[]) => Promise<Wider | null> };
  /** Those it did. */
  added?: readonly string[];
}
/** The same question with more of the chat before it. */
export type Wider = Pick<TurnInput, "messages" | "blobs" | "compaction" | "dropped">;

export interface TurnDeps {
  client: ProviderClient;
  obs: {
    addUsage: (record: UsageRecord) => Promise<void>;
    saveTrace: (turnId: string, trace: TraceInput) => Promise<void>;
    saveItems?: (turnId: string, items: ContextItem[]) => Promise<void>;
  };
  saveAnswer: History["saveAnswer"];
  saveResult: History["saveResult"];
  saveCompaction?: History["saveCompaction"];
  useCompaction?: History["useCompaction"];
  /** The step before the turn; left out where there is no Mini Brain. */
  brain?: Pick<Brain, "run" | "cancel"> & Partial<Pick<Brain, "rewrite" | "decideRewrite" | "answerHere" | "context">>;
  /** What the app remembers; left out where there is none. */
  memory?: Pick<Memory, "forTurn">;
  /** Left out where there are no tools. */
  access?: ToolAccess;
  log: Pick<ReturnType<typeof createLogger>, "error">;
}

const MEMORY_NOT_READ = "อ่านความจำไม่ได้ จึงส่งโดยไม่มีความจำ — ข้อจำกัดที่เคยบอกไว้อาจไม่ถูกใช้ในคำตอบนี้";
const NOT_KEPT: Record<NonNullable<TurnMemory["refusal"]>, string> = {
  memory_key:
    "ไม่ได้จำข้อความนี้ เพราะมีกุญแจหรือรหัสของบริการ — กุญแจเก็บได้ที่หน้า “การเชื่อมต่อ (API key)” เท่านั้น",
  memory_full: "ไม่ได้จำข้อความนี้ เพราะความจำเต็มแล้ว — ลบรายการที่ไม่ใช้ที่หน้า “ความจำ” ก่อน แล้วสั่งอีกครั้ง",
  memory_too_long: "ไม่ได้จำข้อความนี้ เพราะยาวเกิน 1,000 ตัวอักษร — ย่อให้สั้นลง แล้วสั่งอีกครั้ง",
};
const memoryCut = (dropped: number) =>
  `ความจำยาวกว่าที่ส่งให้โมเดลนี้ได้ จึงไม่ได้ส่ง ${dropped} รายการ — ดูและลบรายการที่ไม่ใช้ได้ที่หน้า “ความจำ”`;
const TOOLS_NOT_READ = "อ่านรายการเครื่องมือไม่ได้ จึงส่งโดยไม่มีเครื่องมือ";
// Of the window: the room between what is kept as it was and what can be used.
const SUMMARY_SHARE = 0.2;

const destinationOf = ({ connection }: ChatRoute) => `${new URL(connection.baseUrl).host} · ${connection.name}`;

/** The messages to send, the oldest as a summary, which is kept before anything is sent. */
async function compacted(input: TurnInput, deps: TurnDeps, onSend: (destination: string) => void) {
  const { conversationId, turnId, messages, route, signal, compaction } = input;
  if (!compaction) return messages;
  const { count, tokens, saved, base, summarizer } = compaction;
  if (saved) {
    await deps.useCompaction!(turnId, saved.id);
    return withSummary(messages, count, saved.summary);
  }
  const from = base ? messages.findIndex((m) => m.id === base.throughMessageId) + 1 : 0;
  const summary = await summaryBy(
    {
      conversationId,
      turnId,
      route: summarizer,
      messages: messages.slice(from, count),
      before: base?.summary,
      maxTokens: Math.floor(route.contextWindow! * SUMMARY_SHARE),
      signal,
      onSend: () => onSend(destinationOf(summarizer)),
    },
    deps,
  );
  const kept = withSummary(messages, count, summary);
  await deps.saveCompaction!(turnId, {
    throughMessageId: messages[count - 1].id,
    summary,
    tokensBefore: tokens,
    tokensAfter: tokensOfAll(kept),
    without: (input.dropped ?? []).map((t) => t.id),
  });
  return kept;
}

function plan(input: TurnInput, deps: TurnDeps, memory: MemoryText | null) {
  const { turnId, messages, route, chosenBy, signal, stage } = input;
  const parts: SystemParts = { preset: stage && PLAN_PROMPTS[stage], memory };
  const system = [parts.preset, memory?.text].filter(Boolean).join("\n\n");
  const { blobs } = input;
  const request: CanonicalRequest = { ...(system && { system }), messages, ...(blobs && { blobs }), params: {} };
  return {
    turnId,
    routingRule: chosenBy ? ROUTING_RULES[chosenBy] : CHOOSER_UNKNOWN,
    destination: destinationOf(route),
    parts,
    context: partsOf(request, parts),
    masking: [],
    compact: async (onSend: (destination: string) => void) => {
      const sent = await compacted(input, deps, onSend);
      // The answer does not depend on this record.
      await deps.obs
        .saveItems?.(turnId, contextItems(sent, input.dropped ?? [], input.added))
        .catch((error) => deps.log.error("context items not saved", { code: String(error) }));
      return { ...request, messages: sent };
    },
    signal,
  };
}

function events(input: TurnInput, deps: TurnDeps, memory: MemoryText | null, loop: Omit<LoopInput, "target" | "chat">) {
  const { conversationId, turnId, route, signal } = input;
  const { connection, model, quirks, place, modelLabel, routeId, priceInMicros, priceOutMicros } = route;
  const target: ChatTarget = { connection, model, quirks, place };
  const record = {
    kind: "chat" as const,
    conversationId,
    turnId,
    routeId,
    routeLabel: connection.name,
    modelLabel,
    priceInMicros,
    priceOutMicros,
    save: deps.obs.addUsage,
    log: deps.log,
  };
  const planned = plan(input, deps, memory);
  return tracedTurn(
    planned,
    async function* (request, onSend, onContext) {
      const chat: ChatDeps = { client: deps.client, signal, record, onSend };
      let parts: ContextPart[] = [];
      const onRequest = (sent: CanonicalRequest) => onContext((parts = partsOf(sent, planned.parts)));
      for await (const event of toolLoop({ ...loop, target, chat, onRequest }, request)) {
        // The ledger's sum is what was sent (FR-CTX-02).
        if (event.type === "usage") onContext(scaledTo(parts, event.inputTokens));
        yield event;
      }
    },
    { saveTrace: deps.obs.saveTrace, log: deps.log },
  );
}

export interface TurnProgress {
  onText: (text: string) => void;
  /** The turn's messages, each time one of them changes. */
  onSteps?: (steps: readonly Step[]) => void;
  /** A tool call is waiting for the user. */
  onWait?: () => void;
  /** Mini Brain put the message more clearly; nothing is sent until this answers. */
  onRewrite?: (proposal: RewriteProposal) => Promise<RewriteChoice>;
  /** The core found the model running elsewhere than the user was told, and sent nothing. */
  onPlaceChanged?: () => void;
}

/** Advice only: the request is built from the stored messages whatever this returns (CON-09). */
async function askBrain(input: TurnInput, { brain, log }: TurnDeps): Promise<BrainOutcome | null> {
  const { turnId, isDirect = false, isResume, stage, signal } = input;
  if (!brain || isResume || stage === "approved" || signal.aborted) return null;
  let stop = () => {};
  // Stop must not wait for the core: the call is cancelled there and no longer waited for here.
  const stopped = new Promise<null>((resolve) => {
    stop = () => {
      void brain.cancel(turnId).catch((error) => log.error("mini brain not cancelled", { code: String(error) }));
      resolve(null);
    };
  });
  signal.addEventListener("abort", stop);
  try {
    const outcome = await Promise.race([brain.run(turnId, isDirect), stopped]);
    const cause = outcome?.decision?.reason;
    // A stop is what the user asked for, and not waiting is what the app chose.
    const isExpected = cause === "cancelled" || cause === "too_slow";
    if (outcome?.state === "skipped" && !isExpected) log.error("mini brain skipped", { cause });
    return outcome;
  } catch (error) {
    log.error("mini brain not run", { code: String(error) });
    return null;
  } finally {
    signal.removeEventListener("abort", stop);
  }
}

/** The text to send in place of the question; `null`: as typed, which is also what any trouble means. */
async function adjusted(
  { turnId, isDirect, canRewrite, signal }: TurnInput,
  { brain, log }: TurnDeps,
  outcome: BrainOutcome | null,
  onRewrite: TurnProgress["onRewrite"],
): Promise<string | null> {
  // A model that could not tell the intent may still say what the message lacks.
  const isAnswered = outcome?.state === "ran" || outcome?.decision?.reason === "abstain";
  if (!canRewrite || isDirect || !isAnswered || !onRewrite || !brain?.rewrite || signal.aborted) return null;
  let stop = () => {};
  const stopped = new Promise<null>((resolve) => {
    stop = () => {
      void brain.cancel(turnId).catch((error) => log.error("mini brain not cancelled", { code: String(error) }));
      resolve(null);
    };
  });
  signal.addEventListener("abort", stop);
  try {
    const proposal = await Promise.race([brain.rewrite(turnId), stopped]);
    if (!proposal) return null;
    const choice: RewriteChoice | null = proposal.isAuto
      ? { decision: "accept" }
      : await Promise.race([onRewrite(proposal), stopped]);
    if (!choice) return null;
    // What the user chose is what is sent, also when it could not be written down.
    await brain
      .decideRewrite?.(turnId, choice)
      .catch((error) => log.error("choice of words not kept", { code: String(error) }));
    if (choice.decision === "reject") return null;
    return choice.decision === "edit" ? choice.editedText : proposal.rewritten;
  } catch (error) {
    log.error("message not looked at", { code: String(error) });
    return null;
  } finally {
    signal.removeEventListener("abort", stop);
  }
}

/** What the model would be asked now. The oldest messages that need a summary are not counted. */
function largeModel({ messages, compaction, route }: TurnInput, memory: MemoryText | null): LargeModel {
  const { priceInMicros, priceOutMicros } = route;
  const parts = partsOf({ messages: messages.slice(compaction?.count ?? 0), params: {} }, { memory });
  return { tokensIn: parts.reduce((n, p) => n + p.tokens, 0), priceInMicros, priceOutMicros };
}

/** Mini Brain's own answer, or `null`, and then the model is asked, which is also what any trouble means. */
async function answeredHere(
  input: TurnInput,
  { brain, log }: TurnDeps,
  outcome: BrainOutcome | null,
  memory: MemoryText | null,
): Promise<LocalAnswer | null> {
  const { turnId, isDirect, canAnswerHere, signal } = input;
  const isQuestion = outcome?.state === "ran" && outcome.decision?.intent === "question";
  if (!canAnswerHere || isDirect || !isQuestion || !brain?.answerHere || signal.aborted) return null;
  const stop = () =>
    void brain.cancel(turnId).catch((error) => log.error("mini brain not cancelled", { code: String(error) }));
  signal.addEventListener("abort", stop);
  try {
    // Waited for also after a stop: the core may have stored the answer just before.
    return await brain.answerHere(turnId, largeModel(input, memory));
  } catch (error) {
    log.error("memory not looked at", { code: String(error) });
    return null;
  } finally {
    signal.removeEventListener("abort", stop);
  }
}

/** With the older turns Mini Brain named; `null`: what the code chose stands, which is also what any trouble means. */
async function widened(
  { turnId, isDirect, addBack, signal }: TurnInput,
  { brain, log }: TurnDeps,
  outcome: BrainOutcome | null,
): Promise<{ added: string[]; wider: Wider | null } | null> {
  const isAnswered = outcome?.state === "ran" || outcome?.decision?.reason === "abstain";
  if (!addBack || isDirect || !isAnswered || !brain?.context || signal.aborted) return null;
  let endReading = () => {};
  const stopped = new Promise<null>((resolve) => (endReading = () => resolve(null)));
  const stop = () => {
    void brain.cancel(turnId).catch((error) => log.error("mini brain not cancelled", { code: String(error) }));
    endReading();
  };
  signal.addEventListener("abort", stop);
  try {
    const { turns, budget, withTurns } = addBack;
    // Waited for also after a stop, which ends the call: the turn is closed only after the core is done with it.
    const added = await brain.context(turnId, { turns, budget });
    return (
      added && {
        added,
        wider: added.length && !signal.aborted ? await Promise.race([withTurns(added), stopped]) : null,
      }
    );
  } catch (error) {
    // The message of a file that cannot be read has the file's name.
    const code = error instanceof Error ? String(error.cause ?? error.name) : String(error);
    log.error("older turns not looked at", { code });
    return null;
  } finally {
    signal.removeEventListener("abort", stop);
  }
}

const ON_DEVICE = "ในเครื่อง · ไม่ใช้บัญชี";
const answerTrace = ({ confidence, min }: LocalAnswer): TraceInput => ({
  routingRule: `Mini Brain ตอบเอง (ความมั่นใจ ${confidence.toFixed(2)} ≥ เกณฑ์ ${min.toFixed(2)})`,
  destinations: [ON_DEVICE],
  context: [],
  masking: [],
  status: "done",
  errorCode: null,
});

/** The question is the last message; its stored words stay as they are. */
const withText = (messages: CanonicalMessage[], text: string): CanonicalMessage[] => [
  ...messages.slice(0, -1),
  { ...messages.at(-1)!, blocks: withWords(messages.at(-1)!.blocks, text) },
];

/** The same for every model; a failure is told and does not hold the question back. */
async function recall({ turnId, isTyped = false, route }: TurnInput, deps: TurnDeps, warn: (message: string) => void) {
  // Also of a turn stopped at once: an order to remember is carried out, and another's words are marked.
  if (!deps.memory) return null;
  try {
    const found = await deps.memory.forTurn(turnId, isTyped);
    if (found?.refusal) warn(NOT_KEPT[found.refusal]);
    if (found?.isMarkLost) deps.log.error("turn not marked as one to make no notes of", { turnId });
    const memory = memoryText(found?.items ?? [], route.contextWindow ?? null);
    if (memory?.dropped) warn(memoryCut(memory.dropped));
    return memory;
  } catch (error) {
    deps.log.error("memory not read", { code: String(error) });
    warn(MEMORY_NOT_READ);
    return null;
  }
}

/** Never throws: a failure is part of the answer, and `isSaved` says whether it reached the database. */
export async function runTurn(
  asked: TurnInput,
  deps: TurnDeps,
  { onText, onSteps, onWait, onPlaceChanged, onRewrite }: TurnProgress,
) {
  let input = asked;
  const { conversationId, turnId, signal, partial } = input;
  const { modelLabel } = input.route;
  const log = createTurnLog(
    (step) =>
      step.kind === "answer"
        ? deps.saveAnswer(turnId, step.blocks, step.status, modelLabel)
        : deps.saveResult(turnId, step.blocks, step.origin),
    (error) => deps.log.error("answer not saved", { code: String(error) }),
  );
  const steps: Step[] = [{ kind: "answer", round: 1, blocks: [], status: "streaming" }];
  const warnings = new Set(input.warnings);
  let brain: BrainOutcome | null = null;
  let isContextRead = false;
  let isSummaryFailed = false;
  let label = modelLabel;
  let brainAnswer: BrainAnswer | null = null;
  const outcome = (isSaved: boolean, isSent: boolean, stopReason: string | null) => ({
    brain,
    steps,
    isSaved,
    isSent,
    stopReason,
    /** Of what answered: the model, or Mini Brain. */
    modelLabel: label,
    brainAnswer,
    /** The oldest messages could not be summed up, so nothing went to the model. */
    isSummaryFailed,
    /** Mini Brain said which older turns the question needs, if any. */
    isContextRead,
    warnings: [...warnings],
    saveAgain: log.flush,
  });

  // The answer's place is stored first: a crash before any text still leaves something to retry, and
  // the core takes no first answer once the turn has ended.
  if (!(await log.push(steps[0]))) return outcome(false, false, null);

  brain = await askBrain(input, deps);
  const text = await adjusted(input, deps, brain, onRewrite);
  if (text) input = { ...input, messages: withText(input.messages, text) };
  // Before a stop closes the turn: the core reads the question of a running one only.
  const memory = await recall(input, deps, (message) => warnings.add(message));
  const askedAt = Date.now();
  // The core reads what was typed; words chosen instead of those go to the model.
  const local = text ? null : await answeredHere(input, deps, brain, memory);
  if (local) {
    // The core stored it and ended the turn; what the model would have been given is no news.
    label = BRAIN_LABEL;
    brainAnswer = { confidence: local.confidence, tokens: null, totalMs: Date.now() - askedAt };
    warnings.clear();
    steps[0] = { kind: "answer", round: 1, blocks: [{ type: "text", text: local.text }], status: "complete" };
    await deps.obs
      .saveTrace(turnId, answerTrace(local))
      .catch((error) => deps.log.error("turn trace not saved", { code: String(error) }));
    return outcome(true, true, null);
  }
  const picked = await widened(input, deps, brain);
  isContextRead = !!picked;
  if (picked?.wider) {
    const { added, wider } = picked;
    const messages = text ? withText(wider.messages, text) : wider.messages;
    input = { ...input, ...wider, messages, added };
  }
  if (signal.aborted) {
    // Nothing will be sent, so nothing else closes the answer's place.
    steps[0] = { kind: "answer", round: 1, blocks: [], status: "partial" };
    await log.push(steps[0]);
  }

  const access = ARE_TOOLS_OFFERED && !input.isToolless ? deps.access : undefined;
  let definitions: ToolDefinition[] = [];
  try {
    const list = (await access?.tools.list(conversationId)) ?? null;
    definitions = definitionsOf(input.stage === "planning" ? readingOnly(list) : list);
  } catch (error) {
    deps.log.error("tools not read", { code: String(error) });
    warnings.add(TOOLS_NOT_READ);
  }

  const loop = {
    conversationId,
    turnId,
    signal,
    partial,
    definitions,
    access,
    log,
    onStep: (index: number, step: Step) => {
      steps[index] = step;
      onSteps?.(steps);
    },
    onText,
    onWait,
  };
  let stopReason: string | null = null;
  try {
    for await (const event of events(input, deps, memory, loop)) {
      recordOutcome(input.route.connection, event);
      if (event.type === "done") stopReason = event.stopReason;
      if (event.type === "error" && event.errorClass === "place_changed") onPlaceChanged?.();
      if (event.type === "error" && event.message === COMPACTION_FAILED) isSummaryFailed = true;
      if (event.type === "warning") warnings.add(event.message);
    }
  } catch (error) {
    deps.log.error("answer failed", { cause: String(error) });
    const last = steps.at(-1)!;
    const blocks = last.kind === "answer" ? last.blocks : [];
    const hasText = blocks.some((b: ContentBlock) => b.type === "text");
    const round = last.kind === "answer" ? last.round : 1;
    const failed: Step = { kind: "answer", round, blocks, status: hasText ? "partial" : "error" };
    steps[last.kind === "answer" ? steps.length - 1 : steps.length] = failed;
    void log.push(failed);
  }
  const [first] = steps;
  // The summary failed or was stopped, so nothing wrote in the answer's place.
  if (steps.length === 1 && first.kind === "answer" && first.status === "streaming") {
    steps[0] = { ...first, status: signal.aborted ? "partial" : "error" };
    void log.push(steps[0]);
  }
  return outcome(await log.flush(), true, stopReason);
}
