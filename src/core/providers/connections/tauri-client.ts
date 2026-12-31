/** The ProviderClient of the app: the Rust core sends the call, so no key or URL passes through here. */
import type { Invoke } from "../../secrets";
import { ProviderCallError } from "./request";
import type { CallErrorKind } from "./request";
import type { ProviderClient, ProviderRequest, ProviderResponse } from "./types";

/** The part of `window.__TAURI__.core` this needs. */
export interface TauriCore {
  invoke: Invoke;
  Channel: new () => { onmessage: (message: unknown) => void };
  /** Core's events; left out by a fake that sends none. */
  listen?: (event: string, handler: (event: { payload: unknown }) => void) => Promise<unknown>;
}

type CoreEvent = { type: "status"; status: number } | { type: "end" } | { type: "error"; kind: CallErrorKind };

/** `null` outside the desktop app (browser preview, tests). */
export function appCore(): TauriCore | null {
  const tauri = (globalThis as { __TAURI__?: { core: TauriCore; event?: Pick<TauriCore, "listen"> } }).__TAURI__;
  if (!tauri) return null;
  return { invoke: tauri.core.invoke, Channel: tauri.core.Channel, listen: tauri.event?.listen };
}

export function tauriClient(core: TauriCore): ProviderClient {
  return async (request) => {
    request.signal?.throwIfAborted();
    return startCall(core, request);
  };
}

function startCall(
  core: TauriCore,
  { signal, turnId, conversationId, place, ...call }: ProviderRequest,
): Promise<ProviderResponse> {
  const requestId = crypto.randomUUID();
  const tell = (command: string, args = {}) => void core.invoke(command, { requestId, ...args }).catch(() => {});
  const body = bodyQueue(
    (bytes) => tell("provider_ack", { bytes }),
    () => tell("provider_cancel"),
  );

  return new Promise((resolve, reject) => {
    const fail = (reason: unknown) => {
      signal?.removeEventListener("abort", abort);
      reject(reason);
      body.fail(reason);
    };
    // Like fetch: the caller gets the signal's own reason, so a time limit still reads as one.
    const abort = () => {
      tell("provider_cancel");
      fail(signal!.reason);
    };
    const channel = new core.Channel();
    channel.onmessage = (message) => {
      if (message instanceof ArrayBuffer) return body.push(new Uint8Array(message));
      const event = (typeof message === "string" ? JSON.parse(message) : message) as CoreEvent;
      if (event.type === "status") return resolve({ status: event.status, body: body.stream });
      if (event.type === "error") return fail(new ProviderCallError(event.kind));
      signal?.removeEventListener("abort", abort);
      body.end();
    };
    signal?.addEventListener("abort", abort, { once: true });
    core
      .invoke("provider_request", { request: { requestId, ...call }, turnId, conversationId, place, onEvent: channel })
      .catch(() => fail(new ProviderCallError("refused")));
  });
}

/** Holds chunks until the reader asks, and reports each one read so the core sends more. */
function bodyQueue(onRead: (bytes: number) => void, onCancel: () => void) {
  const chunks: Uint8Array[] = [];
  let outcome: { error?: unknown } | undefined;
  let wake = () => {};
  const stream = new ReadableStream<Uint8Array>(
    {
      async pull(controller) {
        while (!chunks.length && !outcome) await new Promise<void>((resolve) => (wake = resolve));
        const chunk = chunks.shift();
        if (chunk) {
          controller.enqueue(chunk);
          onRead(chunk.byteLength);
        } else if (outcome!.error === undefined) controller.close();
        else controller.error(outcome!.error);
      },
      cancel() {
        chunks.length = 0;
        if (!outcome) onCancel();
      },
    },
    // Nothing is read ahead of the reader, so the core feels a slow one.
    { highWaterMark: 0 },
  );
  const settle = (next: { error?: unknown }) => {
    outcome ??= next;
    wake();
  };
  return {
    stream,
    push: (chunk: Uint8Array) => {
      if (outcome) return;
      chunks.push(chunk);
      wake();
    },
    end: () => settle({}),
    fail: (error: unknown) => {
      // An aborted or failed call drops what was not read yet, as fetch does.
      if (!outcome) chunks.length = 0;
      settle({ error });
    },
  };
}
