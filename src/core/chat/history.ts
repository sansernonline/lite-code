/** Conversations and messages as the Rust core stores them (src-tauri/src/chat.rs). Canonical blocks only. */
import type { Invoke } from "../secrets";
import type { CanonicalMessage, ContentBlock } from "../schema/content";
import type { ContentOrigin, MessageRole, MessageStatus } from "../schema/message";
import type { TurnStatus } from "../schema/turn";

export interface Conversation {
  id: string;
  title: string;
  updatedAt: number;
}

export interface StoredUsage {
  tokensIn: number | null;
  tokensOut: number | null;
  estimated: boolean;
  costUsdMicros: number | null;
  ttftMs: number | null;
  totalMs: number | null;
}

export interface StoredMessage {
  id: string;
  role: MessageRole;
  origin: ContentOrigin;
  contentJson: string;
  status: MessageStatus;
  createdAt: number;
  modelLabel: string | null;
  /** Of the turn an answer belongs to. */
  turnStatus: TurnStatus | null;
  errorCode: string | null;
  usage: StoredUsage | null;
}

export interface PlanComment {
  id: string;
  quote: string;
  text: string;
  /** `null` until it went out with a request to revise. */
  sentAt: number | null;
}

/** One revision of a plan (src-tauri/src/store/plans.rs). */
export interface PlanDoc {
  id: string;
  /** The message that asked for it. */
  questionId: string;
  /** The message that started the work, once approved. */
  runQuestionId: string | null;
  rev: number;
  status: "draft" | "approved";
  /** The newest one with a body: the only one that can be commented on, revised or approved. */
  isLatest: boolean;
  /** Empty until the answer reads as a plan. */
  bodyMd: string;
  createdAt: number;
  comments: PlanComment[];
}

export interface TurnStarted {
  turnId: string;
  messageId: string;
}

const isBlock = (block: unknown): block is ContentBlock => {
  const { type, text } = (block ?? {}) as { type?: unknown; text?: unknown };
  return typeof type === "string" && (type !== "text" || typeof text === "string");
};

/** A damaged row reads as empty: one bad row must not blank the app. */
export function blocksOf(message: StoredMessage): ContentBlock[] {
  try {
    const parsed: unknown = JSON.parse(message.contentJson);
    return Array.isArray(parsed) ? parsed.filter(isBlock) : [];
  } catch {
    return [];
  }
}

export const textOf = (message: StoredMessage) =>
  blocksOf(message)
    .map((block) => (block.type === "text" ? block.text : ""))
    .join("");

export const toCanonical = (message: StoredMessage): CanonicalMessage => ({
  id: message.id,
  role: message.role,
  origin: message.origin,
  blocks: blocksOf(message),
});

export function tauriHistory(invoke: Invoke) {
  return {
    list: () => invoke("conversation_list", {}) as Promise<Conversation[]>,
    create: (title: string) => invoke("conversation_create", { title }) as Promise<string>,
    messages: (conversationId: string) => invoke("message_list", { conversationId }) as Promise<StoredMessage[]>,
    beginTurn: (conversationId: string, blocks: ContentBlock[]) =>
      invoke("turn_begin", { conversationId, contentJson: JSON.stringify(blocks) }) as Promise<TurnStarted>,
    /** Oldest first. */
    plans: (conversationId: string) => invoke("plan_get", { conversationId }) as Promise<PlanDoc[]>,
    beginPlan: (conversationId: string, blocks: ContentBlock[]) =>
      invoke("plan_begin", { conversationId, contentJson: JSON.stringify(blocks) }) as Promise<TurnStarted>,
    revisePlan: (conversationId: string, planDocId: string, commentIds: string[], blocks: ContentBlock[]) =>
      invoke("plan_revise", {
        conversationId,
        planDocId,
        commentIds,
        contentJson: JSON.stringify(blocks),
      }) as Promise<TurnStarted>,
    /** The core takes the plan's text from the stored answer itself. */
    savePlan: async (planDocId: string) => void (await invoke("plan_save", { planDocId })),
    approvePlan: (conversationId: string, planDocId: string, blocks: ContentBlock[]) =>
      invoke("plan_approve", {
        conversationId,
        planDocId,
        contentJson: JSON.stringify(blocks),
      }) as Promise<TurnStarted>,
    addPlanComment: (planDocId: string, quote: string, text: string) =>
      invoke("plan_comment_add", { planDocId, quote, text }) as Promise<PlanComment>,
    deletePlanComment: async (commentId: string) => void (await invoke("plan_comment_delete", { commentId })),
    saveAnswer: async (turnId: string, blocks: ContentBlock[], status: MessageStatus, modelLabel: string) =>
      void (await invoke("message_save", { turnId, contentJson: JSON.stringify(blocks), status, modelLabel })),
    saveResult: async (turnId: string, blocks: ContentBlock[], origin: ContentOrigin) =>
      void (await invoke("tool_message_save", { turnId, contentJson: JSON.stringify(blocks), origin })),
  };
}
export type History = ReturnType<typeof tauriHistory>;
