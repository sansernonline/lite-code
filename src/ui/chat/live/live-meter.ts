import type { ChatRoute } from "../../../core/chat/turn";
import { estimateTokens } from "../../../core/obs/record";

type Input = {
  draft: string;
  /** Characters of the messages sent along; `null` for a new chat. */
  historyChars: number | null;
  route?: ChatRoute;
};

/** Before sending: only what is known. A model's window is not, and most prices are not either. */
export function liveMeter({ draft, historyChars, route }: Input) {
  const price = route?.priceInMicros ?? null;
  const sent = estimateTokens(draft.length + (historyChars ?? 0));
  return {
    tokens: estimateTokens(draft.length),
    contextPct: historyChars === null && draft === "" ? 0 : null,
    costUsdMicros: price === null ? null : Math.round((sent * price) / 1_000_000),
  };
}
