/** Server-sent events from a response body, one at a time, with hard size limits: the body is untrusted. */
export interface SseEvent {
  event: string;
  data: string;
}

export const MAX_EVENT_CHARS = 1_000_000;
const MAX_STREAM_BYTES = 32_000_000;

export async function* readSse(body: ReadableStream<Uint8Array>, onChunk?: () => void): AsyncGenerator<SseEvent> {
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let pending = "";
  let received = 0;
  let event = "";
  let data: string[] = [];
  let dataLength = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) return;
      onChunk?.();
      received += value.byteLength;
      pending += decoder.decode(value, { stream: true });
      // A trailing \r waits for the next chunk: it may be the first half of \r\n.
      const lines = pending.split(/\r\n|\n|\r(?!$)/);
      pending = lines.pop()!;
      for (const line of lines) {
        if (line === "") {
          if (data.length) yield { event, data: data.join("\n") };
          [event, data, dataLength] = ["", [], 0];
        } else if (line.startsWith("data:")) {
          data.push(line.slice(5).replace(/^ /, ""));
          dataLength += line.length;
        } else if (line.startsWith("event:")) event = line.slice(6).trim();
      }
      if (received > MAX_STREAM_BYTES || pending.length + dataLength > MAX_EVENT_CHARS)
        throw new RangeError("stream too large");
    }
  } finally {
    await reader.cancel().catch(() => {});
  }
}
