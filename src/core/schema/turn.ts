/** SRS §6 Turn · table `turns` (turn.sql). */
export const TURN_STATUSES = ["running", "done", "error", "cancelled"] as const;

export type TurnStatus = (typeof TURN_STATUSES)[number];

export interface Turn {
  id: string;
  conversationId: string;
  userMessageId: string;
  status: TurnStatus;
  startedAt: number;
  endedAt: number | null;
}
