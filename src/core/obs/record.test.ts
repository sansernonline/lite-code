import { describe, expect, it, vi } from "vitest";
import type { CanonicalRequest } from "../schema/content";
import { streamChat } from "../providers/stream/chat";
import type { ChatDeps, ChatTarget } from "../providers/stream/chat";
import type { Recorder, UsageRecord } from "./record";

const request: CanonicalRequest = {
  messages: [{ id: "m1", role: "user", origin: "user", blocks: [{ type: "text", text: "สวัสดี" }] }],
  params: {},
};
const target = (model: string): ChatTarget => ({
  connection: { dialect: "openai_compat", baseUrl: "https://api.example.com/v1", id: "c1" } as ChatTarget["connection"],
  model,
});
const ANSWER = [
  `data: {"choices":[{"delta":{"content":"ok"}}]}`,
  `data: {"choices":[{"delta":{},"finish_reason":"stop"}],"usage":{"prompt_tokens":12,"completion_tokens":3}}`,
  "data: [DONE]",
];
const reply =
  (lines: string[], status = 200): ChatDeps["client"] =>
  async () => ({
    status,
    body: new Response(lines.map((l) => l + "\n\n").join("")).body!,
  });

function recording(model = "A", save?: Recorder["save"]) {
  const saved: UsageRecord[] = [];
  const log = { error: vi.fn() };
  let time = 0;
  const record: Recorder = {
    kind: "chat",
    conversationId: "c1",
    routeId: `route-${model}`,
    routeLabel: "yolo1",
    modelLabel: model,
    priceInMicros: 3_000_000,
    priceOutMicros: 15_000_000,
    save: save ?? (async (r) => void saved.push(r)),
    log,
    now: () => (time += 100),
  };
  return { saved, log, record };
}

async function drain(events: AsyncIterable<{ type: string }>) {
  const types: string[] = [];
  for await (const e of events) types.push(e.type);
  return types;
}

describe("FR-OBS-01_TC-OBS-001_every_request_leaves_one_record", () => {
  it("keeps model, route, tokens, price, TTFT and total time for 10 requests over several models", async () => {
    const all: UsageRecord[] = [];
    for (let i = 0; i < 10; i++) {
      const model = ["A", "B", "C"][i % 3];
      const { saved, record } = recording(model);

      await drain(streamChat(target(model), request, { client: reply(ANSWER), record }));

      expect(saved).toHaveLength(1);
      all.push(saved[0]);
    }

    for (const r of all) {
      expect(r).toMatchObject({ routeLabel: "yolo1", tokensIn: 12, tokensOut: 3, estimated: false, status: "ok" });
      expect(r.modelLabel).toMatch(/^[ABC]$/);
      expect([r.priceInMicros, r.priceOutMicros]).toEqual([3_000_000, 15_000_000]);
      expect(r.ttftMs).toBe(100);
      expect(r.totalMs).toBe(200);
    }
  });

  it("marks estimated tokens when the stream is cut", async () => {
    const { saved, record } = recording();

    await drain(streamChat(target("A"), request, { client: reply(ANSWER.slice(0, 1)), record }));

    expect(saved).toMatchObject([{ status: "error", errorCode: "stream_cut", estimated: true, tokensOut: 1 }]);
  });

  it("counts no tokens for a request the provider refused", async () => {
    const { saved, record } = recording();

    await drain(streamChat(target("A"), request, { client: reply([], 401), record }));

    expect(saved).toMatchObject([{ status: "error", errorCode: "auth", tokensIn: 0, tokensOut: 0, ttftMs: null }]);
  });

  it("records a request the user stopped before any answer, with estimated input", async () => {
    const { saved, record } = recording();
    const stop = new AbortController();
    const client: ChatDeps["client"] = async () => {
      stop.abort();
      throw stop.signal.reason;
    };

    await drain(streamChat(target("A"), request, { client, record, signal: stop.signal }));

    expect(saved).toMatchObject([{ status: "cancelled", estimated: true }]);
    expect(saved[0].tokensIn).toBeGreaterThan(0);
  });

  it("records a request whose reader stopped listening", async () => {
    const { saved, record } = recording();

    for await (const event of streamChat(target("A"), request, { client: reply(ANSWER), record })) {
      if (event.type === "text") break;
    }

    expect(saved).toMatchObject([{ status: "cancelled", estimated: true, tokensOut: 1 }]);
  });

  it("records nothing when nothing was sent", async () => {
    const { saved, record } = recording();

    await drain(streamChat(target("A"), request, { client: reply(ANSWER), record, signal: AbortSignal.abort() }));

    expect(saved).toEqual([]);
  });

  it("tells the screens once the record is saved, so the cost footer can read again", async () => {
    const dispatch = vi.fn();
    vi.stubGlobal("dispatchEvent", dispatch);
    const { saved, record } = recording();

    await drain(streamChat(target("A"), request, { client: reply(ANSWER), record }));

    expect(saved).toHaveLength(1);
    expect(dispatch.mock.calls.map(([e]) => e.type)).toEqual(["lite-code:usage-recorded"]);
    vi.unstubAllGlobals();
  });

  it("does not break the chat when recording fails, and logs an error", async () => {
    const { log, record } = recording("A", async () => {
      throw "db_failed";
    });

    const types = await drain(streamChat(target("A"), request, { client: reply(ANSWER), record }));

    expect(types).toContain("done");
    expect(log.error).toHaveBeenCalledWith("usage record not saved", { code: "db_failed" });
  });
});
