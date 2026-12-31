/** Usage records and turn traces, as the Rust core stores and returns them (src-tauri/src/obs.rs). */
import type { Invoke } from "../secrets";
import type { ContextItem, ContextItemType, LedgerCategory } from "../schema/context-item";
import type { TurnStatus } from "../schema/turn";
import type { UsageRecord } from "./record";

export interface UsageRow {
  id: string;
  conversationId: string | null;
  turnId: string | null;
  routeId: string | null;
  routeLabel: string;
  modelLabel: string;
  tokensIn: number | null;
  tokensOut: number | null;
  estimated: boolean;
  /** `null`: the price was unknown. */
  costUsdMicros: number | null;
  ttftMs: number | null;
  totalMs: number | null;
  status: "ok" | "error" | "cancelled";
  createdAt: number;
}

export interface ModelCost {
  modelLabel: string;
  requests: number;
  costUsdMicros: number;
  unknownCost: number;
}

export interface ContextPart {
  category: LedgerCategory;
  tokens: number;
  itemCount: number;
}

/** What the masker reports: never the values themselves. */
export interface MaskCount {
  kind: "api_key" | "email" | "thai_national_id" | "other";
  count: number;
}

export interface TraceInput {
  routingRule: string;
  destinations: string[];
  context: ContextPart[];
  masking: MaskCount[];
  status: TurnStatus;
  errorCode: string | null;
}

export interface TurnTrace extends Omit<TraceInput, "routingRule"> {
  turnId: string;
  routingRule: string | null;
  requests: UsageRow[];
}

/** Of the chat, a turn or the summary of its oldest ones; `itemRef` is the turn's question. */
export interface SentItem {
  itemRef: string | null;
  itemType: ContextItemType;
  /** The start of the question. */
  name: string;
  tokens: number;
  /** Why it was left out. */
  reason: string | null;
  isRestored: boolean;
}
export interface ContextItems {
  sent: SentItem[];
  dropped: SentItem[];
}

export interface ObsReader {
  /** What went with the question of a turn and what did not (FR-CTX-17, 18). */
  items(turnId: string): Promise<ContextItems>;
  costByModel(conversationId: string): Promise<ModelCost[]>;
  requests(limit: number): Promise<UsageRow[]>;
  traces(conversationId: string): Promise<TurnTrace[]>;
}

/** Fired on the window once a turn's trace is saved, for open cost and trace views. */
export const TRACE_SAVED = "lite-code:trace-saved";

export function tauriObs(invoke: Invoke) {
  return {
    costByModel: (conversationId: string) => invoke("usage_cost_by_model", { conversationId }) as Promise<ModelCost[]>,
    requests: (limit: number) => invoke("usage_record_list", { limit }) as Promise<UsageRow[]>,
    traces: (conversationId: string) => invoke("turn_trace_list", { conversationId }) as Promise<TurnTrace[]>,
    items: (turnId: string) => invoke("context_items_get", { turnId }) as Promise<ContextItems>,
    saveItems: async (turnId: string, items: ContextItem[]) =>
      void (await invoke("context_items_save", { turnId, items })),
    addUsage: async (record: UsageRecord) => void (await invoke("usage_record_add", { record })),
    saveTrace: async (turnId: string, trace: TraceInput) => {
      await invoke("turn_trace_save", { turnId, trace });
      globalThis.dispatchEvent?.(new Event(TRACE_SAVED));
    },
  };
}
