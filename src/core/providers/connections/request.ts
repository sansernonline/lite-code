import type { Connection, ProviderClient, ProviderResponse } from "./types";

export type Endpoint = Pick<Connection, "id">;

/** A connection test or a model list must end, even against a body that never does. */
export const LOOKUP_TIMEOUT_MS = 30_000;

export type CallErrorKind = "timeout" | "unreachable" | "refused" | "cancelled";

/** How the app's client says why a call failed; no URL and no provider text. */
export class ProviderCallError extends Error {
  constructor(readonly kind: CallErrorKind) {
    super(`provider call failed: ${kind}`);
    this.name = "ProviderCallError";
  }
}

export const isCallError = (error: unknown, kind: CallErrorKind) =>
  error instanceof ProviderCallError && error.kind === kind;

interface Call {
  path: string;
  body?: string;
  signal?: AbortSignal;
}

/** GET without a body, POST with a JSON one. */
export function callProvider(client: ProviderClient, { id }: Endpoint, { path, body, signal }: Call) {
  return client({
    connectionId: id,
    path,
    method: body === undefined ? "GET" : "POST",
    headers: body === undefined ? {} : { "content-type": "application/json" },
    body,
    signal,
  });
}

/** At most `maxBytes` of the body: the endpoint is untrusted and may never stop sending. */
export async function readText(
  { body }: ProviderResponse,
  maxBytes: number,
  onError?: (error: unknown) => void,
): Promise<string> {
  if (!body) return "";
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let text = "";
  let received = 0;
  while (received < maxBytes) {
    const { done, value } = await reader.read().catch((error) => {
      onError?.(error);
      return { done: true, value: undefined };
    });
    if (done || !value) break;
    text += decoder.decode(value.subarray(0, maxBytes - received), { stream: true });
    received += value.byteLength;
  }
  await reader.cancel().catch(() => {});
  return text;
}
