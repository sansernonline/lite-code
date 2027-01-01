/** The messages waiting for a chat to finish (FR-QUEUE-01..03). The rules are core's (store/queue.rs). */
import type { Invoke } from "../secrets";
import type { TurnStarted } from "./history";

export type PauseReason =
  | "user"
  | "turn_failed"
  | "user_stopped"
  | "emergency_stop"
  | "route_unavailable"
  | "app_restarted"
  | "send_interrupted"
  | "permission_changed"
  | "needs_compaction"
  | "not_sent"
  | "imported";

export interface QueueItem {
  itemId: string;
  text: string;
  /** The picker's id of the model it was queued with. */
  modelChoiceId: string;
  modelLabel: string;
  isLocal: boolean;
  /** "ส่งดิบ" was pressed for it. */
  isRaw: boolean;
  cautionLevel: "ask_always" | "balanced" | "allowed_folders";
  mode: "chat" | "agent";
  permission: "ask";
  status: "queued" | "sending";
  revision: number;
}

export interface Queue {
  items: QueueItem[];
  paused: boolean;
  pauseReason: PauseReason | null;
}

/** One chat's queue as other pages show it. */
export interface QueueCount {
  waiting: number;
  paused: boolean;
  /** As core read it, for a chat the list no longer holds. */
  title?: string;
}

export type NewQueued = Pick<
  QueueItem,
  "text" | "modelChoiceId" | "modelLabel" | "isLocal" | "isRaw" | "mode" | "permission"
>;

export function tauriQueue(invoke: Invoke) {
  return {
    list: (conversationId: string) => invoke("queue_list", { conversationId }) as Promise<Queue | null>,
    counts: () => invoke("queue_counts", {}) as Promise<(QueueCount & { conversationId: string })[] | null>,
    add: async (conversationId: string, item: NewQueued) =>
      void (await invoke("queue_add", { item: { ...item, conversationId } })),
    update: async (itemId: string, text: string, expectedRevision: number) =>
      void (await invoke("queue_update", { itemId, text, expectedRevision })),
    reorder: async (conversationId: string, itemIds: string[]) =>
      void (await invoke("queue_reorder", { conversationId, itemIds })),
    remove: async (itemId: string) => void (await invoke("queue_remove", { itemId })),
    pause: async (conversationId: string, reason: PauseReason) =>
      void (await invoke("queue_pause", { conversationId, reason })),
    resume: async (conversationId: string) => void (await invoke("queue_resume", { conversationId })),
    /** Opens the turn of the first item; answers with the words core stored. */
    send: (itemId: string) => invoke("queue_send", { itemId }) as Promise<TurnStarted & { text: string }>,
  };
}
