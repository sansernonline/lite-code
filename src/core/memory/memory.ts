/** Memory as the Rust core stores it (src-tauri/src/memory/command.rs, FR-MEM). */
import type { Invoke } from "../secrets";

export type MemoryTier = "session" | "project" | "user";
export type MemoryCategory = "goal" | "constraint" | "pending_task" | "related_path" | "decision" | "other";

export interface MemoryItem {
  id: string;
  tier: MemoryTier;
  category: MemoryCategory;
  text: string;
  author: "user" | "mini_brain";
  lastUsedAt: number | null;
  /** Of what was read: a save against an older one is refused. */
  revision: number;
  /** Someone else may have written it. */
  isFromFile: boolean;
}

export interface TurnMemory {
  items: MemoryItem[];
  /** Why what the user asked to remember was not kept. */
  refusal: "memory_key" | "memory_full" | "memory_too_long" | null;
  /** That Mini Brain is to make no note of this turn could not be written down. */
  isMarkLost: boolean;
}

/** What an outside edit of the memory file changed, and what could not be taken over. */
export interface MemoryEdited {
  changed: number;
  refused: number;
}

export type Memory = ReturnType<typeof tauriMemory>;

export function tauriMemory(invoke: Invoke) {
  const call = <T>(command: string, args: Record<string, unknown> = {}) => invoke(command, args) as Promise<T>;
  return {
    /** All that this chat can see; without a chat, what a new one will. */
    list: (conversationId: string | null) => call<MemoryItem[]>("memory_list", { conversationId }),
    create: (conversationId: string | null, item: Pick<MemoryItem, "tier" | "category" | "text">) =>
      call<MemoryItem>("memory_create", { conversationId, item }),
    update: ({ id, revision, category, text }: Pick<MemoryItem, "id" | "revision" | "category" | "text">) =>
      call<MemoryItem>("memory_update", { id, revision, category, text }),
    remove: (id: string) => call<void>("memory_delete", { id }),
    clearProject: (conversationId: string | null) => call<number>("memory_clear_project", { conversationId }),
    /** `null`: the user closed the box. */
    importFile: (conversationId: string | null) =>
      call<{ added: number; skipped: number } | null>("memory_import", { conversationId }),
    openText: (conversationId: string | null) => call<void>("memory_text_open", { conversationId }),
    /** `null`: no file is open. */
    readText: () => call<MemoryEdited | null>("memory_text_read"),
    closeText: () => call<void>("memory_text_close"),
    /**
     * Of a running turn: keeps what its question asks to remember, then all that goes with it. `isTyped`: the
     * question is new and in the user's own words; nothing is ever kept from another.
     */
    forTurn: (turnId: string, isTyped: boolean) => call<TurnMemory | null>("memory_for_turn", { turnId, isTyped }),
    /** Mini Brain's notes on a finished turn. */
    write: (turnId: string) => call<{ changed: number; reason: string | null } | null>("memory_write", { turnId }),
  };
}
