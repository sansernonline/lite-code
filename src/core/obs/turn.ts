/** One turn with its trace (FR-OBS-06). The router, context builder and masker give the plan. */
import type { createLogger } from "../log";
import type { CanonicalRequest } from "../schema/content";
import type { StreamEvent } from "../providers/stream/events";
import type { ContextPart, MaskCount, TraceInput } from "./store";

export const COMPACTION_FAILED =
  "สรุปบริบทไม่สำเร็จ จึงยังไม่ได้ส่ง — ข้อความทั้งหมดยังอยู่ครบ ลองใหม่ หรือเลือกโมเดลที่หน้าต่างบริบทใหญ่กว่า";

// Ends that look finished but are not; the chat reads them back from the trace.
export const CUT_SHORT = ["max_tokens", "context_full", "refusal", "tool_limit"];

export interface TurnPlan {
  turnId: string;
  routingRule: string;
  /** Host and account, as shown to the user. */
  destination: string;
  context: ContextPart[];
  masking: MaskCount[];
  /** The request to send, summarised when the window needs it; rejects when the summary fails. */
  compact: (onSend: (destination: string) => void) => Promise<CanonicalRequest>;
  /** The user's stop button. */
  signal?: AbortSignal;
}

export interface TraceDeps {
  saveTrace: (turnId: string, trace: TraceInput) => Promise<void>;
  log: Pick<ReturnType<typeof createLogger>, "error">;
}

export async function* tracedTurn(
  plan: TurnPlan,
  /** `onSend` is called when a request really leaves (`ChatDeps.onSend`), `onContext` with what the latest holds. */
  send: (
    request: CanonicalRequest,
    onSend: () => void,
    onContext: (context: ContextPart[]) => void,
  ) => AsyncIterable<StreamEvent>,
  { saveTrace, log }: TraceDeps,
): AsyncGenerator<StreamEvent> {
  const { turnId, routingRule, context, masking, signal } = plan;
  const trace: TraceInput = { routingRule, destinations: [], context, masking, status: "cancelled", errorCode: null };
  let hasLeft = false;
  const sentTo = (destination: string) => {
    if (!trace.destinations.includes(destination)) trace.destinations = [...trace.destinations, destination];
  };
  try {
    let request: CanonicalRequest | undefined;
    try {
      request = await plan.compact(sentTo);
    } catch (error) {
      if (signal?.aborted) return void (yield { type: "cancelled" });
      [trace.status, trace.errorCode] = ["error", "compaction_failed"];
      log.error("context summary failed, nothing sent", { turnId, cause: String(error) });
      yield { type: "error", errorClass: "context_too_long", message: COMPACTION_FAILED, isRetryable: false };
      return;
    }
    if (signal?.aborted) return void (yield { type: "cancelled" });
    const onSend = () => {
      hasLeft = true;
      sentTo(plan.destination);
    };
    const onContext = (parts: ContextPart[]) => void (trace.context = parts);
    for await (const event of send(request, onSend, onContext)) {
      if (event.type === "done") trace.status = "done";
      if (event.type === "done" && CUT_SHORT.includes(event.stopReason)) trace.errorCode = event.stopReason;
      if (event.type === "error") [trace.status, trace.errorCode] = ["error", event.errorClass];
      yield event;
    }
  } catch (error) {
    // The same words as the usage record of this request (`startRecord`).
    [trace.status, trace.errorCode] = ["error", "bad_response"];
    throw error;
  } finally {
    // Only the summary's own request left: the chat's context went nowhere. A failed summary keeps it, to show why.
    if (!hasLeft && trace.destinations.length && trace.errorCode !== "compaction_failed") trace.context = [];
    await saveTrace(turnId, trace).catch((error) => log.error("turn trace not saved", { code: String(error) }));
  }
}
