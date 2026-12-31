import { describe, expect, it, vi } from "vitest";
import { streamChat, type ChatTarget } from "../providers/stream/chat";
import type { CanonicalRequest } from "../schema/content";
import type { StreamEvent } from "../providers/stream/events";
import type { TraceInput } from "./store";
import { COMPACTION_FAILED, tracedTurn, type TurnPlan } from "./turn";

const request: CanonicalRequest = { messages: [], params: {} };
const plan = (compact: TurnPlan["compact"] = async () => request): TurnPlan => ({
  turnId: "t1",
  routingRule: "auto-route: งานโค้ด",
  destination: "api.anthropic.com · yolo1",
  context: [{ category: "attachments", tokens: 900, itemCount: 1 }],
  masking: [{ kind: "api_key", count: 2 }],
  compact,
});

async function run(input: TurnPlan, send: Parameters<typeof tracedTurn>[1]) {
  const saved: [string, TraceInput][] = [];
  const log = { error: vi.fn() };
  const events: StreamEvent[] = [];
  const deps = { saveTrace: async (id: string, t: TraceInput) => void saved.push([id, t]), log };
  for await (const e of tracedTurn(input, send, deps)) events.push(e);
  return { saved, log, events };
}

async function* answered(_request?: CanonicalRequest, onSent?: () => void): AsyncGenerator<StreamEvent> {
  onSent?.();
  yield { type: "text", text: "ok" };
  yield { type: "done", stopReason: "end" };
}

describe("FR-OBS-06_TC-OBS-006_the_trace_of_a_turn_has_every_step", () => {
  it("saves the routing rule, context parts, masking counts, destination and result", async () => {
    const { saved } = await run(plan(), answered);

    expect(saved).toEqual([
      [
        "t1",
        {
          routingRule: "auto-route: งานโค้ด",
          destinations: ["api.anthropic.com · yolo1"],
          context: [{ category: "attachments", tokens: 900, itemCount: 1 }],
          masking: [{ kind: "api_key", count: 2 }],
          status: "done",
          errorCode: null,
        },
      ],
    ]);
  });
});

describe("FR-OBS-06_TC-OBS-023_a_failed_context_summary_sends_nothing", () => {
  it("shows the message, calls no destination, keeps the context parts and logs an error", async () => {
    const send = vi.fn(answered);
    const failing = plan(async () => {
      throw new Error("summary failed");
    });

    const { saved, log, events } = await run(failing, send);

    expect(send).not.toHaveBeenCalled();
    expect(events).toMatchObject([{ type: "error", message: COMPACTION_FAILED }]);
    expect(COMPACTION_FAILED).toBe(
      "สรุปบริบทไม่สำเร็จ จึงยังไม่ได้ส่ง — ข้อความทั้งหมดยังอยู่ครบ ลองใหม่ หรือเลือกโมเดลที่หน้าต่างบริบทใหญ่กว่า",
    );
    expect(saved[0][1]).toMatchObject({ destinations: [], status: "error", errorCode: "compaction_failed" });
    expect(saved[0][1].context).toHaveLength(1);
    expect(log.error).toHaveBeenCalled();
  });
});

describe("FR-OBS-06_a_trace_records_only_what_happened", () => {
  const stopped = () => {
    const stop = new AbortController();
    stop.abort();
    return stop.signal;
  };

  it("is cancelled, not a failed summary, when the user stops during compaction", async () => {
    const input = {
      ...plan(async () => {
        throw new Error("aborted");
      }),
      signal: stopped(),
    };

    const { saved, log, events } = await run(input, answered);

    expect(events).toEqual([{ type: "cancelled" }]);
    expect(saved[0][1]).toMatchObject({ status: "cancelled", errorCode: null, destinations: [] });
    expect(log.error).not.toHaveBeenCalled();
  });

  it("sends nothing when the stop came while the summary was being made", async () => {
    const send = vi.fn(answered);

    const { saved } = await run({ ...plan(), signal: stopped() }, send);

    expect(send).not.toHaveBeenCalled();
    expect(saved[0][1]).toMatchObject({ status: "cancelled", destinations: [] });
  });

  it("FR-CTX-02_holds_no_context_when_only_the_request_for_the_summary_left", async () => {
    const stop = new AbortController();
    const summing = plan(async (onSend) => {
      onSend("the one that sums up");
      stop.abort();
      return request;
    });
    const { saved } = await run({ ...summing, signal: stop.signal }, answered);
    expect(saved[0][1]).toMatchObject({ destinations: ["the one that sums up"], context: [] });

    const refused = await run(
      plan(async (onSend) => (onSend("the one that sums up"), request)),
      chat(AbortSignal.abort()),
    );
    expect(refused.saved[0][1].context).toEqual([]);
  });

  const chat = (signal?: AbortSignal) => (req: CanonicalRequest, onSend: () => void) =>
    streamChat({ connection: { dialect: "openai_compat" } as ChatTarget["connection"], model: "m" }, req, {
      client: async () => Promise.reject(new Error("down")),
      signal,
      onSend,
    });

  it("names the destination once a call was started, even one that failed", async () => {
    const { saved } = await run(plan(), chat());

    expect(saved[0][1].destinations).toEqual(["api.anthropic.com · yolo1"]);
  });

  it("names none when the chat stream never called out", async () => {
    const { saved } = await run(plan(), chat(AbortSignal.abort()));

    expect(saved[0][1]).toMatchObject({ status: "cancelled", destinations: [] });
  });

  it("is an error, like the usage record, when the call breaks off", async () => {
    const saved: TraceInput[] = [];
    const deps = { saveTrace: async (_: string, t: TraceInput) => void saved.push(t), log: { error: vi.fn() } };
    async function* broken(): AsyncGenerator<StreamEvent> {
      throw new Error("broken");
    }

    await expect(tracedTurn(plan(), broken, deps).next()).rejects.toThrow("broken");

    expect(saved).toMatchObject([{ status: "error", errorCode: "bad_response" }]);
  });
});
