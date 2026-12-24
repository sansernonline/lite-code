import { describe, expect, it } from "vitest";
import { ProviderCallError } from "../../../src/core/providers/connections/request";
import type { CallErrorKind } from "../../../src/core/providers/connections/request";
import type { ProviderClient } from "../../../src/core/providers/connections/types";
import { streamChat } from "../../../src/core/providers/stream/chat";
import { ask, collect, targetFor } from "./fixtures";

const target = targetFor("openai_compat", "http://127.0.0.1:1");
const chat = (client: ProviderClient) => collect(streamChat(target, ask("hi"), { client }));

const before =
  (kind: CallErrorKind): ProviderClient =>
  async () => {
    throw new ProviderCallError(kind);
  };

const during =
  (kind: CallErrorKind): ProviderClient =>
  async () => {
    const frame = new TextEncoder().encode('data: {"choices":[{"delta":{"content":"par"}}]}\n\n');
    let reads = 0;
    const body = new ReadableStream<Uint8Array>(
      { pull: (c) => (reads++ ? c.error(new ProviderCallError(kind)) : c.enqueue(frame)) },
      { highWaterMark: 0 },
    );
    return { status: 200, body };
  };

describe("NFR-REL-06 a call ended by the core", () => {
  it("NFR-REL-06_cancelled_before_the_response_ends_as_cancelled", async () => {
    expect(await chat(before("cancelled"))).toEqual([{ type: "cancelled" }]);
  });

  it("NFR-REL-06_cancelled_during_the_response_keeps_the_text_and_ends_as_cancelled", async () => {
    const events = await chat(during("cancelled"));

    expect(events[0]).toMatchObject({ type: "text", text: "par" });
    expect(events.at(-1)).toEqual({ type: "cancelled" });
    expect(events.map((e) => e.type)).not.toContain("error");
  });

  it("NFR-REL-06_cancelled_while_an_error_body_is_read_ends_as_cancelled", async () => {
    const body = new ReadableStream<Uint8Array>(
      { pull: (c) => c.error(new ProviderCallError("cancelled")) },
      { highWaterMark: 0 },
    );

    expect(await chat(async () => ({ status: 500, body }))).toEqual([{ type: "cancelled" }]);
  });

  it("FR-MDL-07_a_timeout_before_the_response_shows_as_a_timeout", async () => {
    expect(await chat(before("timeout"))).toMatchObject([{ type: "error", errorClass: "timeout" }]);
  });
});
