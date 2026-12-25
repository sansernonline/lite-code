import type { ChatRoute } from "../../../core/chat/turn";
import { estimateTokens } from "../../../core/obs/record";

/** Before sending: only what is known. A model's window is not, and most prices are not either. */
export function liveMeter(draft: string, hasMessages: boolean, route?: ChatRoute) {
  const tokens = estimateTokens(draft.length);
  const price = route?.priceInMicros ?? null;
  return {
    tokens,
    contextPct: hasMessages ? null : 0,
    // simple: the draft only; the earlier messages are not counted until they are priced anywhere.
    costUsdMicros: price === null ? null : Math.round((tokens * price) / 1_000_000),
  };
}
