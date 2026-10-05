/** SRS §6 WorkingContext · table `context_items` (context-item.sql): what the latest turn sent to the model (FR-CTX-15). */
export const CONTEXT_ITEM_TYPES = [
  "message",
  "turn_summary",
  "memory",
  "skill",
  "tool_schema",
  "attachment",
  "reasoning",
  "system",
] as const;
export const LEDGER_CATEGORIES = [
  "system_preset",
  "long_term_memory",
  "memory_items",
  "skill_instructions",
  "tool_schemas",
  "attachments",
  "reasoning_trace",
  "history",
] as const;

export type ContextItemType = (typeof CONTEXT_ITEM_TYPES)[number];
export type LedgerCategory = (typeof LEDGER_CATEGORIES)[number];

export interface ContextItem {
  itemType: ContextItemType;
  refId: string | null;
  category: LedgerCategory;
  tokens: number;
  included: boolean;
  exclusionReason: string | null;
}
