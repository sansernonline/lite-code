/** Mini Brain as the Rust core runs it (src-tauri/src/brain). It only advises (CON-09). */
import type { ModelPlace } from "../providers/connections/place";
import type { Invoke } from "../secrets";

export type BrainReason =
  | "no_connection"
  | "no_model"
  | "not_local"
  | "unreachable"
  | "http_status"
  | "too_large"
  | "bad_body"
  | "off_schema"
  | "abstain"
  | "timeout"
  | "too_slow"
  | "no_time"
  | "over_budget"
  | "paused"
  | "switched_off"
  | "cancelled";

/** Functions that do not run yet. */
export type BrainNotRun = "skill";

export interface BrainDecision {
  turnId: string;
  /** `null`: no local model was found. */
  model: string | null;
  isOnDevice: boolean;
  intent: string | null;
  intentConfidence: number | null;
  fallback: "none" | "timeout" | "schema_invalid" | "error";
  /** Why, when skipped. */
  reason: BrainReason | null;
  isSchemaValid: boolean;
  durationMs: number;
  /** By function: `null` when it has not run, left out when it was switched off. */
  promptVersions: Record<string, string | null>;
  notRun: BrainNotRun[];
  /** Why the message was not looked at, when that was tried. */
  rewriteReason: BrainReason | null;
  /** What was offered instead of the message, and what the user did with it. */
  rewrittenText: string | null;
  editedText: string | null;
  rewriteResult: "none" | "accepted" | "edited" | "rejected";
  /** `null`: the message was not one to look at. */
  rewriteMs: number | null;
  /** The answer is a fact from memory; no other model was asked. */
  isAnsweredHere: boolean;
  /** Why memory was not looked at, when that was tried. */
  routeReason: BrainReason | null;
  /** `null`: the message was not a question to look at. */
  routeMs: number | null;
  routeConfidence: number | null;
  /** The least the user had set. */
  routeMin: number | null;
  /** Why no older turn came of it, when that was tried. */
  contextReason: BrainReason | null;
  /** `null`: no older turn was asked about. */
  contextMs: number | null;
  /** Older turns it named. */
  contextCount: number | null;
}

/** The turns the code left behind, newest first, and how many tokens of them may still go. */
export interface ContextOffer {
  turns: { id: string; words: string; tokens: number }[];
  budget: number;
}

/** Mini Brain's own answer (FR-BRAIN-13), already stored with its label. */
export interface LocalAnswer {
  text: string;
  confidence: number;
  min: number;
}
/** The model that is asked unless Mini Brain answers, and the tokens it would be sent. */
export interface LargeModel {
  tokensIn: number;
  /** Per million tokens; `null` when unknown. */
  priceInMicros: number | null;
  priceOutMicros: number | null;
}
/** Of every question kept here that has an answer; one asked again counts once. */
export interface BrainStats {
  answeredCount: number;
  selfAnsweredCount: number;
  savedUsdMicros: number;
  /** Of its own answers, those without a known saving. */
  unknownSavingCount: number;
}
/** Under which the core stores it (src-tauri/src/store/brain.rs). */
export const BRAIN_LABEL = "Mini Brain";

/** A message put more clearly. It is sent only when the user takes it (FR-BRAIN-05). */
export interface RewriteProposal {
  original: string;
  rewritten: string;
  /** The user said not to ask again in this chat. */
  isAuto: boolean;
}
export type RewriteChoice = { decision: "accept" } | { decision: "reject" } | { decision: "edit"; editedText: string };

export interface BrainOutcome {
  /** `off`: it or its intent step is switched off, or the message was sent raw, so there is no step to show. */
  state: "off" | "ran" | "skipped";
  /** The first turn of an outage: tell the user once. */
  isNoticeDue: boolean;
  /** The chosen connection's key cannot be read from the keychain. */
  isKeyUnreadable: boolean;
  decision: BrainDecision | null;
}

/** What Mini Brain does and can be switched off by itself; `rewrite`, `route` and `context` need what `intent` finds. */
export interface BrainFunctions {
  intent: boolean;
  rewrite: boolean;
  route: boolean;
  memory: boolean;
  risk: boolean;
  context: boolean;
}

export interface BrainConfig {
  enabled: boolean;
  timeoutMs: number;
  idleUnloadMin: number;
  /** How sure Mini Brain must be to answer from memory by itself. */
  answerMin: number;
  /** With `model`; `null` takes the first local connection and its Ministral. */
  connectionId: string | null;
  model: string | null;
  /** `enabled` and the switch of the chat win over these. */
  functions: BrainFunctions;
  /** Of the chat asked about; `null` follows `enabled`. */
  chatEnabled: boolean | null;
  /** Of the chat asked about: an adjusted message goes without being shown first. */
  isRewriteAuto: boolean;
  /** From a file and not confirmed here: the default model is never looked for in them. */
  unconfirmedConnections: string[];
}

/** What is left out stays as it is. An empty `connectionId` returns to the default. */
export type BrainChange = Partial<
  Omit<BrainConfig, "functions" | "chatEnabled" | "isRewriteAuto" | "unconfirmedConnections">
> & { functions?: Partial<BrainFunctions> };

export interface BrainStatus {
  last: BrainDecision | null;
  /** Of the calls that reached the model. */
  p95Ms: number | null;
  sampleCount: number;
  isKeyUnreadable: boolean;
  /** Of the last counted steps, while this computer is too slow to wait for; `null` when the app waits. */
  paused: { medianMs: number; inTimeCount: number; count: number } | null;
}

/** A model of a connection on this machine, and where its runtime says that it runs. */
export interface BrainModel {
  connectionId: string;
  model: string;
  place: ModelPlace;
}

export function tauriBrain(invoke: Invoke) {
  return {
    run: (turnId: string, directSend: boolean) =>
      invoke("brain_run", { turnId, directSend }) as Promise<BrainOutcome | null>,
    /** `null`: the message goes as typed. */
    rewrite: (turnId: string) => invoke("brain_rewrite", { turnId }) as Promise<RewriteProposal | null>,
    /** `null`: the question goes to the model. */
    answerHere: (turnId: string, large: LargeModel) =>
      invoke("brain_answer_here", { turnId, large }) as Promise<LocalAnswer | null>,
    /** Ids to send as well; `null`: what the code chose stands. */
    context: (turnId: string, offer: ContextOffer) =>
      invoke("brain_context", { turnId, offer }) as Promise<string[] | null>,
    decideRewrite: async (turnId: string, choice: RewriteChoice): Promise<void> =>
      void (await invoke("brain_rewrite_decide", { turnId, editedText: null, ...choice })),
    setRewriteAuto: async (conversationId: string, isAuto: boolean) =>
      void (await invoke("brain_rewrite_auto_set", { conversationId, isAuto })),
    cancel: async (turnId: string) => void (await invoke("brain_cancel", { turnId })),
    /** Everything Mini Brain is asking or measuring. */
    cancelAll: async () => void (await invoke("brain_cancel", {})),
    decision: (turnId: string) => invoke("brain_decision_get", { turnId }) as Promise<BrainDecision | null>,
    config: (conversationId?: string) => invoke("brain_config_get", { conversationId }) as Promise<BrainConfig>,
    setConfig: (change: BrainChange) => invoke("brain_config_set", { change }) as Promise<BrainConfig>,
    status: () => invoke("brain_status", {}) as Promise<BrainStatus>,
    stats: () => invoke("brain_stats_get", {}) as Promise<BrainStats>,
    models: (models: Omit<BrainModel, "place">[]) => invoke("brain_models", { models }) as Promise<BrainModel[]>,
    setChat: async (conversationId: string, enabled: boolean | null) =>
      void (await invoke("brain_thread_set", { conversationId, enabled })),
  };
}
export type Brain = ReturnType<typeof tauriBrain>;
