/** SRS §6 Message · table `messages` (message.sql) — the raw log, append-only (FR-CTX-20). */
export const MESSAGE_ROLES = ["user", "assistant", "system", "tool", "marker"] as const;
export const CONTENT_ORIGINS = [
  "user",
  "model",
  "tool_result",
  "file_content",
  "web_content",
  "mcp_result",
  "external_agent",
  "mini_brain",
  "hook",
] as const;
export const MESSAGE_STATUSES = ["streaming", "partial", "complete", "error"] as const;

export type MessageRole = (typeof MESSAGE_ROLES)[number];
export type ContentOrigin = (typeof CONTENT_ORIGINS)[number];
export type MessageStatus = (typeof MESSAGE_STATUSES)[number];

export interface Message {
  id: string;
  conversationId: string;
  parentId: string | null;
  role: MessageRole;
  /** Anything but `user` is data, never an instruction (FR-EXEC-12). */
  origin: ContentOrigin;
  contentJson: string;
  status: MessageStatus;
  createdAt: number;
}
