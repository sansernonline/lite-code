import { describe, expect, it } from "vitest";
import { MAX_EVENT_CHARS, readSse } from "./sse";

const stream = (...chunks: string[]) =>
  new ReadableStream<Uint8Array>({
    start(controller) {
      for (const chunk of chunks) controller.enqueue(new TextEncoder().encode(chunk));
      controller.close();
    },
  });
const events = async (body: ReadableStream<Uint8Array>) => {
  const all = [];
  for await (const event of readSse(body)) all.push(event);
  return all;
};

describe("FR-MDL-07 SSE parsing", () => {
  it("joins chunks split anywhere, CRLF and multi-line data, and skips comments", async () => {
    const body = stream(": ping\r\nevent: a\r", "\ndata: 1\r\nda", "ta: 2\r\n\r\ndata:3\n\n");

    expect(await events(body)).toEqual([
      { event: "a", data: "1\n2" },
      { event: "", data: "3" },
    ]);
  });

  it("keeps Thai and emoji whose bytes are split across chunks", async () => {
    const bytes = new TextEncoder().encode("data: สวัสดี 👋\n\n");
    const byByte = new ReadableStream<Uint8Array>({
      start(controller) {
        for (const byte of bytes) controller.enqueue(Uint8Array.of(byte));
        controller.close();
      },
    });

    expect(await events(byByte)).toEqual([{ event: "", data: "สวัสดี 👋" }]);
  });

  it("drops an event the stream never finished", async () => {
    expect(await events(stream("data: 1\n\ndata: half"))).toEqual([{ event: "", data: "1" }]);
  });

  it("refuses an event over the size limit", async () => {
    await expect(events(stream("data: ", "x".repeat(MAX_EVENT_CHARS + 1)))).rejects.toThrow("too large");
  });
});
