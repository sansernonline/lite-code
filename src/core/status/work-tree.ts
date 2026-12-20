import type { WorkItem, WorkStatus } from "./models";
import { rollUp } from "./rollup";
import { applyStatusEvent, markSeen } from "./seen";

/** FR-STAT-06: a chat shows its most urgent state across itself, its agents and its open approvals. */
export function chatStatus(items: readonly WorkItem[], chatId: string, approvals: number): WorkStatus {
  const own = items.find((i) => i.id === chatId)?.status ?? "idle";
  const children = items.filter((i) => i.parentId === chatId).map((i) => i.status);
  return rollUp([own, ...children, ...(approvals > 0 ? (["awaiting_approval"] as const) : [])]);
}

const rootOf = (item: WorkItem) => item.parentId ?? item.id;

/** FR-STAT-05: opening a chat clears the unseen finish of the chat and of its agents. */
export function markChatSeen(items: readonly WorkItem[], chatId: string, now: number): WorkItem[] {
  return items.map((i) => (rootOf(i) === chatId ? markSeen(i, now) : i));
}

/** FR-STAT-05: a finish that lands while its chat is open is seen at once. */
export function finishItem(items: readonly WorkItem[], id: string, openChatId: string | null, now: number): WorkItem[] {
  return items.map((i) =>
    i.id === id ? applyStatusEvent(i, { workItemId: id, status: "done_unseen", at: now }, rootOf(i) === openChatId) : i,
  );
}
