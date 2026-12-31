/** What the next message would use and cost. The chat page works it out; the overview panel shows it. */
import { createStore } from "../store";

/** `null`: not known. */
export type SendEstimate = {
  tokens: number;
  contextPct: number | null;
  costUsdMicros: number | null;
  /** The one the next message goes to, and the tokens it takes. */
  model?: { label: string; window: number | null };
};

export const sendEstimate = createStore<SendEstimate>({ tokens: 0, contextPct: 0, costUsdMicros: 0 });
