/** What a request to a model is made of, kind by kind (FR-CTX-02). */
import type { ContextPart } from "../../obs/store";
import type { CanonicalRequest, ContentBlock } from "../../schema/content";
import { LEDGER_CATEGORIES, type LedgerCategory } from "../../schema/context-item";
import { fileTokens, tokensIn } from "../compaction/plan";

export const CONTEXT_MAY_BE_OFF =
  "ตัวเลขบริบทอาจคลาดเคลื่อน — ระบบจะใช้ตัวนับของผู้ให้บริการเมื่อมี และทำเครื่องหมายว่าเป็นค่าประมาณ";

/** The two that are joined into `system`. */
export interface SystemParts {
  preset?: string;
  memory?: { text: string; itemCount: number } | null;
}

const CATEGORY_OF: Partial<Record<ContentBlock["type"], LedgerCategory>> = {
  attachment: "attachments",
  image: "attachments",
  reasoning: "reasoning_trace",
};

/** The words of a block as they count; an attached file has none of its own. */
export function wordsOf(block: ContentBlock): string {
  if (block.type === "text" || block.type === "reasoning") return block.text;
  if (block.type === "tool_use") return block.name + JSON.stringify(block.args);
  if (block.type === "tool_result") return block.content.map((c) => c.text).join("\n");
  return block.type === "image" ? block.blobId : "";
}

/** Estimated from the text; only the kinds the request has, in the order they are shown. */
export function partsOf(request: CanonicalRequest, { preset, memory }: SystemParts): ContextPart[] {
  const found = new Map<LedgerCategory, ContextPart>();
  const add = (category: LedgerCategory, text: string | number, itemCount: number) => {
    const tokens = typeof text === "number" ? text : tokensIn(text);
    const part = found.get(category) ?? { category, tokens: 0, itemCount: 0 };
    found.set(category, { category, tokens: part.tokens + tokens, itemCount: part.itemCount + itemCount });
  };
  if (preset) add("system_preset", preset, 1);
  if (memory?.text) add("memory_items", memory.text, memory.itemCount);
  for (const tool of request.tools ?? []) add("tool_schemas", JSON.stringify(tool), 1);
  for (const { role, blocks } of request.messages) {
    if (role === "marker") continue;
    add("history", "", 1);
    for (const block of blocks) {
      const category = CATEGORY_OF[block.type];
      const sent = block.type === "attachment" ? fileTokens(block) : wordsOf(block);
      add(category ?? "history", sent, category ? 1 : 0);
    }
  }
  return LEDGER_CATEGORIES.flatMap((category) => found.get(category) ?? []);
}

/**
 * The same shares, adding up to exactly what was sent: a provider counts a request whole, so how it
 * divides stays an estimate.
 */
export function scaledTo(parts: readonly ContextPart[], total: number): ContextPart[] {
  const estimated = parts.reduce((n, p) => n + p.tokens, 0);
  if (estimated === 0) return parts.map((p) => (p.category === "history" ? { ...p, tokens: total } : p));
  const exact = parts.map((p) => (p.tokens * total) / estimated);
  const scaled = parts.map((p, i) => ({ ...p, tokens: Math.floor(exact[i]) }));
  const left = total - scaled.reduce((n, p) => n + p.tokens, 0);
  const byRemainder = exact.map((n, i) => ({ i, rest: n % 1 })).sort((a, b) => b.rest - a.rest);
  for (const { i } of byRemainder.slice(0, left)) scaled[i].tokens++;
  return scaled;
}

/** Of a turn's trace, what the ledger reads. */
export interface LedgerTurn {
  errorCode?: string | null;
  destinations: string[];
  context: ContextPart[];
  requests: { tokensIn: number | null; estimated: boolean }[];
}

export interface ContextUse {
  /** Every kind, also those that hold nothing. */
  rows: ContextPart[];
  total: number;
  isSent: boolean;
  isEstimated: boolean;
  warning?: string;
}

/**
 * The latest question that took something along; `turns` are newest first. Mini Brain's own answers
 * and rounds that failed before sending did not; of one whose summary failed, only the request for
 * the summary left.
 */
export const latestSent = <T extends LedgerTurn>(turns: readonly T[]) =>
  turns.find((t) => t.destinations.length > 0 && t.context.length > 0 && t.errorCode !== "compaction_failed");

/** What the latest question took along; `turns` are newest first. */
export function contextUse(turns: readonly LedgerTurn[]): ContextUse {
  const turn = latestSent(turns);
  const rows = LEDGER_CATEGORIES.map(
    (category) => turn?.context.find((p) => p.category === category) ?? { category, tokens: 0, itemCount: 0 },
  );
  const total = rows.reduce((n, r) => n + r.tokens, 0);
  if (!turn) return { rows, total, isSent: false, isEstimated: false };
  const last = turn.requests.at(-1);
  const isEstimated = !last || last.estimated;
  const isOff = isEstimated || last.tokensIn !== total;
  return { rows, total, isSent: true, isEstimated, warning: isOff ? CONTEXT_MAY_BE_OFF : undefined };
}
