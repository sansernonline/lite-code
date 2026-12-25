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
      invoke("turn_begin", { conversationId, contentJson: JSON.stringify(blocks) }) as Promise<{
        turnId: string;
        messageId: string;
      }>,
    saveAnswer: async (turnId: string, blocks: ContentBlock[], status: MessageStatus, modelLabel: string) =>
      void (await invoke("message_save", { turnId, contentJson: JSON.stringify(blocks), status, modelLabel })),
    saveResult: async (turnId: string, blocks: ContentBlock[], origin: ContentOrigin) =>
      void (await invoke("tool_message_save", { turnId, contentJson: JSON.stringify(blocks), origin })),
  };
}
export type History = ReturnType<typeof tauriHistory>;
