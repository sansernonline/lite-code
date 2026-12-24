import type { StreamEvent } from "../stream/events";
import type { SseEvent } from "../stream/sse";
import type { Prepared } from "./turns";

export interface Decoder {
  /** Throws when the data is not what the dialect sends. */
  read(event: SseEvent): StreamEvent[];
  /** Called when the stream closes: emits `done` if the answer was already complete. */
  end(): StreamEvent[];
}

export interface Adapter {
  /** Path after `baseUrl`, and the JSON body. The key never goes into either. */
  buildRequest(prepared: Prepared, model: string, quirks: Record<string, unknown>): { path: string; body: object };
  createDecoder(): Decoder;
}
