/** Asks the questions of an evaluation set, each in two ways, through the turns a chat has (FR-BRAIN-14, FR-CTX-19). */
import type { Brain } from "../brain/brain";
import { offerOf, type AddBack } from "../chat/add-back";
import { assemble } from "../chat/assemble";
import { runTurn, type ChatRoute, type TurnDeps } from "../chat/turn";
import { planCompaction, tokensOfAll } from "../context/compaction/plan";
import type { MemoryItem } from "../memory/memory";
import type { UsageRecord } from "../obs/record";
import { isRetryable } from "../providers/stream/errors";
import { messagesOf, type Dataset, type EvalQuestion, type Suite } from "./datasets";
import type { EvalAnswer, EvalCase, Evals } from "./evals";
import { scoreOf } from "./score";

type Way = "base" | "tested";
export interface EvalInput {
  suite: Suite;
  dataset: Dataset;
  route: ChatRoute;
  signal: AbortSignal;
  /** Of the set "context": what is selected holds the turns Mini Brain adds back, as in a chat. */
  isBrainPicking?: boolean;
}
export interface EvalDeps extends Pick<TurnDeps, "client" | "log"> {
  evals: Evals;
  brain: Brain;
  addUsage: (record: UsageRecord) => Promise<void>;
  /** Why the model may not be asked now, checked before every question. */
  refusalOf: (route: ChatRoute) => Promise<string | null>;
  /** Resolves after the time, or at the abort. */
  pause?: (ms: number, signal: AbortSignal) => Promise<void>;
}

/** The whole chat, or what a chat of the user would send of it. `plan`: the model has no room for that. */
function sentOf(question: EvalQuestion, route: ChatRoute, isWhole: boolean) {
  const messages = messagesOf(question);
  const contextWindow = route.contextWindow ?? null;
  if (isWhole) return { messages, plan: planCompaction(messages, contextWindow), offer: null };
  const asking = { contextWindow, question: question.question, compactions: [], keep: [] };
  const made = assemble(messages, asking);
  return { ...made, offer: offerOf(messages, asking, made) };
}
/** The most it can add. */
const extraOf = (offer: AddBack | null) =>
  Math.min(offer?.budget ?? 0, offer?.turns.reduce((n, turn) => n + turn.tokens, 0) ?? 0);
const isSentWhole = (suite: Suite, way: Way) => suite === "brain" || way === "base";
const WAYS: readonly Way[] = ["base", "tested"];
const OTHER_WAY_ROUND: readonly Way[] = ["tested", "base"];

/** Of one answer; the questions ask for a value or a sentence. */
export const ANSWER_TOKENS = 300;

const priceOf = ({ priceInMicros, priceOutMicros }: ChatRoute, tokensIn: number, tokensOut: number) =>
  tokensIn + tokensOut > 0 && (priceInMicros === null || priceOutMicros === null)
    ? null
    : Math.round((tokensIn * priceInMicros! + tokensOut * priceOutMicros!) / 1_000_000);

export function estimateOf({ suite, dataset, route, isBrainPicking }: Omit<EvalInput, "signal">) {
  const sent = dataset.cases.flatMap((q) => WAYS.map((way) => sentOf(q, route, isSentWhole(suite, way))));
  const added = isBrainPicking ? sent.reduce((n, { offer }) => n + extraOf(offer), 0) : 0;
  const tokensIn = sent.reduce((n, { messages }) => n + tokensOfAll(messages), added);
  const tokensOut = sent.length * ANSWER_TOKENS;
  return {
    requestCount: sent.length,
    tokens: tokensIn + tokensOut,
    /** `null`: the price is unknown. */
    costUsdMicros: priceOf(route, tokensIn, tokensOut),
    /** The model takes too little: a chat would be summed up, and that is not what is measured. */
    isTooLong: sent.some(({ plan }) => plan !== null),
  };
}

const remembered = (text: string, at: number): MemoryItem => ({
  id: `eval-${at}`,
  tier: "session",
  category: "other",
  text,
  author: "user",
  lastUsedAt: null,
  revision: 1,
  isFromFile: false,
});

async function ask(question: EvalQuestion, way: Way, input: EvalInput, deps: EvalDeps): Promise<EvalAnswer> {
  const { suite, route, signal, isBrainPicking = false } = input;
  const { memory, before, question: text } = question;
  const isAdjusting = suite === "brain" && way === "tested";
  const { messages, offer } = sentOf(question, route, isSentWhole(suite, way));
  const isPicking = isBrainPicking && !!offer;
  const isWithBrain = isAdjusting || isPicking;
  const turnId = isWithBrain
    ? await deps.evals.question({ memory, before: isPicking ? [] : before, text })
    : question.id;
  let [tokensIn, tokensOut] = [0, 0];
  let errorCode: string | null = null;
  const startedAt = performance.now();
  const result = await runTurn(
    {
      conversationId: "eval",
      turnId,
      messages,
      ...(isPicking && { addBack: { ...offer, withTurns: async (ids) => offer.withTurns(ids) } }),
      route,
      signal,
      isToolless: true,
      canRewrite: isAdjusting,
      canAnswerHere: isAdjusting,
    },
    {
      // The core knows no such turn or chat, and would not send for one.
      client: ({ turnId: _, conversationId: __, ...request }) => deps.client(request),
      obs: {
        // The money is counted; the call belongs to no chat.
        addUsage: ({ turnId: _, conversationId: __, ...record }) => {
          tokensIn += record.tokensIn;
          tokensOut += record.tokensOut;
          return deps.addUsage({ ...record, kind: "compare" });
        },
        saveTrace: async (_, trace) => void (errorCode = trace.errorCode),
      },
      saveAnswer: async () => {},
      saveResult: async () => {},
      ...(isWithBrain && { brain: deps.brain }),
      memory: { forTurn: async () => ({ items: memory.map(remembered), refusal: null, isMarkLost: false }) },
      log: deps.log,
    },
    { onText: () => {}, onRewrite: async () => ({ decision: "accept" }) },
  );
  const last = result.steps.at(-1)!;
  const isAnswered = last.kind === "answer" && last.status === "complete";
  const answer = last.blocks.map((block) => (block.type === "text" ? block.text : "")).join("");
  return {
    score: isAnswered ? scoreOf(answer, question.facts) : null,
    errorCode: isAnswered ? null : (errorCode ?? "bad_response"),
    tokensIn,
    tokensOut,
    costUsdMicros: priceOf(route, tokensIn, tokensOut),
    totalMs: Math.round(performance.now() - startedAt),
    // Unsure of the intent, it may still have put the question more clearly.
    isBrainUsed: isPicking
      ? result.isContextRead
      : result.brain?.state === "ran" || result.brain?.decision?.reason === "abstain",
  };
}

// Limits on requests are mostly by the minute.
const RETRY_MS = 20_000;
const pauseFor = (ms: number, signal: AbortSignal) =>
  new Promise<void>((resolve) => {
    if (signal.aborted) return resolve();
    const timer = setTimeout(resolve, ms);
    signal.addEventListener("abort", () => (clearTimeout(timer), resolve()), { once: true });
  });

/** The answer, asked for once more after an error that may pass; or why nothing more may be asked. */
async function answerOf(question: EvalQuestion, way: Way, input: EvalInput, deps: EvalDeps) {
  const { route, signal } = input;
  const once = async () => {
    const refusal = await deps.refusalOf(route);
    if (refusal) return refusal;
    const answer = signal.aborted ? STOPPED : await ask(question, way, input, deps);
    // Half an answer says nothing.
    return signal.aborted ? STOPPED : answer;
  };
  const first = await once();
  if (typeof first === "string" || !isRetryable(first.errorCode)) return first;
  await (deps.pause ?? pauseFor)(RETRY_MS, signal);
  const second = await once();
  if (typeof second === "string") return second;
  // Both were paid for; the time is that of the answer.
  const [tokensIn, tokensOut] = [first.tokensIn + second.tokensIn, first.tokensOut + second.tokensOut];
  return { ...second, tokensIn, tokensOut, costUsdMicros: priceOf(route, tokensIn, tokensOut) };
}

/** Each finished case is stored at once. Resolves to why it ended before the last one; `null` when it did not. */
export async function runEval(input: EvalInput, deps: EvalDeps, onCase: () => void): Promise<string | null> {
  const { suite, dataset, route } = input;
  const runId = await deps.evals.begin({
    suite,
    datasetVersion: dataset.version,
    caseCount: dataset.cases.length,
    routeLabel: route.connection.name,
    modelLabel: route.modelLabel,
  });
  let deadCount = 0;
  try {
    for (const [at, question] of dataset.cases.entries()) {
      const answers = {} as Pick<EvalCase, Way>;
      // What a provider keeps ready from the first side helps the second, so they take turns.
      for (const way of at % 2 ? OTHER_WAY_ROUND : WAYS) {
        const answer = await answerOf(question, way, input, deps);
        if (typeof answer === "string") return answer;
        answers[way] = answer;
      }
      await deps.evals.save(runId, { caseId: question.id, ...answers });
      onCase();
      const isDead = WAYS.every((way) => DEAD.includes(answers[way].errorCode));
      deadCount = isDead ? deadCount + 1 : 0;
      if (deadCount === MOST_DEAD) return UNREACHABLE;
    }
    return null;
  } finally {
    await deps.evals.end(runId);
  }
}
export const STOPPED = "หยุดตามที่สั่งแล้ว";
/** Cases in a row. Each takes two waits, and nothing says that the next one will do better. */
const MOST_DEAD = 3;
const DEAD: (string | null)[] = ["unreachable", "timeout"];
export const UNREACHABLE = `ต่อปลายทางไม่ได้หรือปลายทางไม่ตอบ ${MOST_DEAD} ข้อติดกัน จึงหยุดรอบนี้ — ตรวจว่าปลายทางเปิดอยู่และเครื่องต่ออินเทอร์เน็ตได้ แล้วรันใหม่`;
