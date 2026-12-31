import type { ChatRoute } from "../../../core/chat/turn";
import { wordsOf } from "../../../core/context/ledger/ledger";
import { estimateTokens } from "../../../core/obs/record";
import type { CanonicalMessage } from "../../../core/schema/content";

/** Of everything that goes but files, which are counted by their size. */
export const charsOf = (messages: readonly CanonicalMessage[]) =>
  messages.flatMap((m) => m.blocks).reduce((n, block) => n + wordsOf(block).length, 0);

type Input = {
  draft: string;
  /** Characters of the messages sent along; `null` for a new chat. */
  historyChars: number | null;
  route?: ChatRoute;
  /** Of the files sent along: those in the box, and those of earlier questions. */
  fileTokens?: { pending: number; history: number };
};

/** Before sending: only what is known; many a model's window and most prices are not. */
export function liveMeter({ draft, historyChars, route, fileTokens = { pending: 0, history: 0 } }: Input) {
  const price = route?.priceInMicros ?? null;
  const tokens = estimateTokens(draft.length) + fileTokens.pending;
  const sent = estimateTokens(draft.length + (historyChars ?? 0)) + fileTokens.pending + fileTokens.history;
  return {
    tokens,
    contextPct: historyChars === null && draft === "" ? 0 : null,
    model: route && { label: route.modelLabel, window: route.contextWindow ?? null },
    costUsdMicros: price === null ? null : Math.round((sent * price) / 1_000_000),
  };
}
