/** A summary of a chat's messages by the model of a route, with its cost recorded. */
import { summarize } from "../context/compaction/summarize";
import type { createLogger } from "../log";
import type { UsageRecord } from "../obs/record";
import type { ProviderClient } from "../providers/connections/types";
import type { CanonicalMessage } from "../schema/content";
import type { ChatRoute } from "./turn";

interface Input {
  conversationId: string;
  /** Left out when the user asked for it between two messages. */
  turnId?: string;
  route: ChatRoute;
  messages: readonly CanonicalMessage[];
  /** An earlier summary of what comes before `messages`. */
  before?: string;
  maxTokens: number;
  signal: AbortSignal;
  onSend?: () => void;
}
interface Deps {
  client: ProviderClient;
  obs: { addUsage: (record: UsageRecord) => Promise<void> };
  log: Pick<ReturnType<typeof createLogger>, "error">;
}

export function summaryBy(input: Input, { client, obs, log }: Deps) {
  const { conversationId, turnId, route, messages, before, maxTokens, signal, onSend } = input;
  const { connection, model, quirks, place, modelLabel, routeId, priceInMicros, priceOutMicros } = route;
  return summarize(
    { messages, before, target: { connection, model, quirks, place }, window: route.contextWindow ?? null, maxTokens },
    {
      client,
      signal,
      onSend,
      record: {
        kind: "summary",
        conversationId,
        turnId,
        routeId,
        routeLabel: connection.name,
        modelLabel,
        priceInMicros,
        priceOutMicros,
        save: obs.addUsage,
        log,
      },
    },
  );
}
