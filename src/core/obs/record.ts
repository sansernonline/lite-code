/** Turns one request's stream into one usage record (FR-OBS-01). */
import type { createLogger } from "../log";
import type { StreamEvent } from "../providers/stream/events";

export interface RecordMeta {
  kind: "chat" | "brain" | "probe" | "compare" | "agent_step" | "external_agent" | "summary";
  conversationId?: string;
  turnId?: string;
  messageId?: string;
  routeId?: string;
  /** The connection's name. */
  routeLabel: string;
  modelLabel: string;
  /** Per million tokens, as of this call; left out when unknown. */
  priceInMicros?: number | null;
  priceOutMicros?: number | null;
}

export interface UsageRecord extends RecordMeta {
  tokensIn: number;
  tokensOut: number;
  estimated: boolean;
  ttftMs: number | null;
  totalMs: number;
  status: "ok" | "error" | "cancelled";
  errorCode: string | null;
}

export interface Recorder extends RecordMeta {
  save: (record: UsageRecord) => Promise<void>;
  log: Pick<ReturnType<typeof createLogger>, "error">;
  now?: () => number;
}

// simple: 4 characters per token; low for Thai. Replace with a real tokenizer when budgets depend on it.
export const estimateTokens = (chars: number) => Math.ceil(chars / 4);

/** Fired on the window once a record is saved, for the screens that show cost. */
export const USAGE_RECORDED = "lite-code:usage-recorded";

type Usage = Extract<StreamEvent, { type: "usage" }>;

export function startRecord(recorder: Recorder | undefined) {
  const { save, log, now = () => performance.now(), ...meta } = recorder ?? ({} as Partial<Recorder>);
  let sent: { at: number; inputTokens: number } | undefined;
  let firstAt: number | undefined;
  let outputChars = 0;
  let usage: Usage | undefined;
  let status: UsageRecord["status"] = "cancelled";
  let errorCode: string | null = null;

  const tokens = () => {
    if (usage) return { tokensIn: usage.inputTokens, tokensOut: usage.outputTokens, estimated: usage.isEstimated };
    // No answer body at all: a refused or unreachable request used nothing; a stopped or late one may have.
    if (status === "error" && errorCode !== "timeout") return { tokensIn: 0, tokensOut: 0, estimated: false };
    return { tokensIn: sent!.inputTokens, tokensOut: estimateTokens(outputChars), estimated: true };
  };

  return {
    /** Call when the request leaves; a call that never sends leaves no record. */
    sent(inputTokens: number) {
      if (recorder) sent = { at: now(), inputTokens };
    },
    /** The core kept it on this machine. */
    notSent() {
      sent = undefined;
    },
    see(event: StreamEvent) {
      if (!sent) return;
      if (event.type === "text" || event.type === "reasoning" || event.type === "tool_use") firstAt ??= now();
      if (event.type === "text" || event.type === "reasoning") outputChars += event.text.length;
      if (event.type === "usage") usage = event;
      if (event.type === "done") status = "ok";
      if (event.type === "error") [status, errorCode] = ["error", event.errorClass];
    },
    failed() {
      [status, errorCode] = ["error", "bad_response"];
    },
    /** Never throws: a record that cannot be saved must not cost the user the answer. */
    async finish() {
      if (!sent) return;
      const record: UsageRecord = {
        ...(meta as RecordMeta),
        ...tokens(),
        ttftMs: firstAt === undefined ? null : Math.round(firstAt - sent.at),
        totalMs: Math.round(now!() - sent.at),
        status,
        errorCode,
      };
      try {
        await save!(record);
        globalThis.dispatchEvent?.(new Event(USAGE_RECORDED));
      } catch (error) {
        log!.error("usage record not saved", { code: String(error) });
      }
    },
  };
}
