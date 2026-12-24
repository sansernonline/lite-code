/** One request, one attempt: retry and fallback belong to routing (FR-MDL-09). Failures arrive as events. */
import type { CanonicalRequest } from "../../schema/content";
import { ADAPTERS, prepare } from "../adapters";
import type { Adapter, Capabilities, Decoder } from "../adapters";
import { classifyStatus } from "../connections/classify";
import { callProvider, isCallError, readText } from "../connections/request";
import type { Endpoint } from "../connections/request";
import type { Connection, ProviderClient } from "../connections/types";
import type { ParamLimits } from "../registry/types";
import { errorEvent } from "./errors";
import type { StreamEvent } from "./events";
import { readSse } from "./sse";

export interface ChatTarget {
  connection: Endpoint & Pick<Connection, "dialect">;
  /** The route's upstream model id. */
  model: string;
  quirks?: Record<string, unknown>;
  capabilities?: Capabilities;
  paramLimits?: ParamLimits;
}

export interface ChatDeps {
  client: ProviderClient;
  /** Longest silence, before the first byte or between two. */
  idleTimeoutMs?: number;
  signal?: AbortSignal;
}

const IDLE_TIMEOUT_MS = 60_000;
const MAX_ERROR_BODY_BYTES = 16_384;

export async function* streamChat(
  target: ChatTarget,
  request: CanonicalRequest,
  deps: ChatDeps,
): AsyncGenerator<StreamEvent> {
  if (deps.signal?.aborted) return void (yield { type: "cancelled" });
  // However the abort surfaced (no response, broken body), a failure after the user stopped is the user stopping.
  for await (const event of attempt(target, request, deps))
    yield event.type === "error" && deps.signal?.aborted ? { type: "cancelled" } : event;
}

async function* attempt(
  target: ChatTarget,
  request: CanonicalRequest,
  { client, idleTimeoutMs = IDLE_TIMEOUT_MS, signal }: ChatDeps,
): AsyncGenerator<StreamEvent> {
  const { connection, model, quirks = {}, capabilities } = target;
  const adapter: Adapter = ADAPTERS[connection.dialect];
  const prepared = prepare(request, connection.dialect, capabilities, target.paramLimits);
  const { path, body } = adapter.buildRequest(prepared, model, quirks);
  for (const message of prepared.warnings) yield { type: "warning", message };

  const idle = new AbortController();
  let timer: ReturnType<typeof setTimeout> | undefined;
  const restartTimer = () => {
    clearTimeout(timer);
    timer = setTimeout(() => idle.abort(), idleTimeoutMs);
  };
  restartTimer();
  // The core can end a call itself (emergency stop, page reload): that is a stop, not a failure.
  let failure: unknown;
  const keep = (error: unknown) => void (failure = error);
  try {
    const payload = JSON.stringify(body);
    const response = await callProvider(client, connection, {
      path,
      body: payload,
      signal: signal ? AbortSignal.any([signal, idle.signal]) : idle.signal,
    }).catch(keep);
    if (!response) {
      const isLate = idle.signal.aborted || isCallError(failure, "timeout");
      if (isCallError(failure, "cancelled")) yield { type: "cancelled" };
      else yield errorEvent(isLate ? "timeout" : "unreachable");
    } else if (response.status < 200 || response.status >= 300 || !response.body) {
      const errorBody = await readText(response, MAX_ERROR_BODY_BYTES, keep);
      if (isCallError(failure, "cancelled")) yield { type: "cancelled" };
      else yield errorEvent(classifyStatus(response.status, errorBody), response.status, errorBody);
    } else yield* decodeBody(response.body, adapter.createDecoder(), payload.length, restartTimer);
  } finally {
    clearTimeout(timer);
    idle.abort();
  }
}

// simple: 4 characters per token; low for Thai. Replace with a real tokenizer when budgets depend on it.
const estimateTokens = (chars: number) => Math.ceil(chars / 4);

async function* decodeBody(
  body: ReadableStream<Uint8Array>,
  decoder: Decoder,
  inputChars: number,
  onChunk: () => void,
): AsyncGenerator<StreamEvent> {
  let outputChars = 0;
  let hasUsage = false;
  const estimate = (): StreamEvent[] => {
    if (hasUsage) return [];
    const [inputTokens, outputTokens] = [estimateTokens(inputChars), estimateTokens(outputChars)];
    return [{ type: "usage", inputTokens, outputTokens, isEstimated: true }];
  };
  function* pass(events: StreamEvent[]): Generator<StreamEvent, boolean> {
    for (const event of events) {
      if (event.type === "usage") hasUsage = true;
      if (event.type === "text" || event.type === "reasoning") outputChars += event.text.length;
      const isLast = event.type === "done" || event.type === "error";
      if (isLast) yield* estimate();
      yield event;
      if (isLast) return true;
    }
    return false;
  }

  let failure: "stream_cut" | "bad_response" | "cancelled" = "stream_cut";
  try {
    for await (const sse of readSse(body, onChunk)) {
      let events: StreamEvent[];
      try {
        events = decoder.read(sse);
      } catch (error) {
        failure = "bad_response";
        throw error;
      }
      if (yield* pass(events)) return;
    }
  } catch (error) {
    if (error instanceof RangeError) failure = "bad_response";
    if (isCallError(error, "cancelled")) failure = "cancelled";
  }
  // A connection lost after the provider said it had finished still leaves a complete answer.
  if (failure === "stream_cut" && (yield* pass(decoder.end()))) return;
  yield* estimate();
  yield failure === "cancelled" ? { type: "cancelled" } : errorEvent(failure);
}
