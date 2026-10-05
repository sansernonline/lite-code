/** SRS §6 Conversation · table `conversations` (conversation.sql). */
export interface Conversation {
  id: string;
  workspaceId: string;
  title: string;
  createdAt: number;
  updatedAt: number;
  revision: number;
}
