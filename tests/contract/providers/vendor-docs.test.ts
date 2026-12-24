// Request and response shapes from the vendor documents (see the note in fixtures.ts).
import { afterEach, describe, expect, it } from "vitest";
import { bundledPresets } from "../../../src/core/providers/connections/bundled";
import type { Dialect } from "../../../src/core/providers/connections/types";
import { streamChat } from "../../../src/core/providers/stream/chat";
import type { ChatTarget } from "../../../src/core/providers/stream/chat";
import { createMemoryParamsStore, createThreadParams, limitsFor } from "../../../src/core/providers/stream/params";
import type { CanonicalRequest, InferenceParams } from "../../../src/core/schema/content";
import { answerFrames, ask, collect, targetFor } from "./fixtures";
import { startMock } from "./mock-server";
import type { Mock } from "./mock-server";
import { nodeClient } from "./node-client";

const client = nodeClient();
let mock: Mock;
afterEach(() => mock?.close());

const sse = (data: object | string) => `data: ${typeof data === "string" ? data : JSON.stringify(data)}\n\n`;

async function send(dialect: Dialect, params: InferenceParams, extra: Partial<ChatTarget> = {}, frames?: string[]) {
  mock = await startMock(() => ({ frames: frames ?? answerFrames(dialect, ["ok"]) }));
  const request: CanonicalRequest = {
    ...ask("hi"),
    params,
    tools: [{ name: "f", description: "d", inputSchema: { type: "object" } }],
  };
  const events = await collect(streamChat({ ...targetFor(dialect, mock.url), ...extra }, request, { client }));
  return { events, body: mock.requests[0].body };
}
const schema = { type: "object" };
const jsonFormat = { type: "json_schema" as const, schema };

describe("Anthropic", () => {
  it("FR-MDL-13_refuses_and_omits_temperature_the_model_cannot_adjust", async () => {
    const paramLimits = { temperature: "fixed", topP: "fixed" } as const;
    const thread = createThreadParams(createMemoryParamsStore());

    const set = await thread.set("t", { temperature: 0.2 }, limitsFor("anthropic", { paramLimits }));
    const { body, events } = await send("anthropic", { temperature: 0.2, topP: 0.5 }, { paramLimits });

    expect(set).toEqual({
      isSaved: false,
      params: {},
      message: "โมเดลนี้ปรับ temperature ไม่ได้ (ใช้ได้เฉพาะค่าตั้งต้น) — ใช้ค่าล่าสุดที่ถูกต้องให้แล้ว",
    });
    expect(body).not.toHaveProperty("temperature");
    expect(body).not.toHaveProperty("top_p");
    expect(events.filter((e) => e.type === "warning")).toHaveLength(2);
  });

  it("FR-MDL-13_sends_effort_and_format_in_output_config", async () => {
    const { body } = await send("anthropic", { reasoningEffort: "xhigh", responseFormat: jsonFormat });

    expect(body.output_config).toEqual({ effort: "xhigh", format: { type: "json_schema", schema } });
  });

  it.each([
    ["end_turn", "end"],
    ["stop_sequence", "end"],
    ["max_tokens", "max_tokens"],
    ["tool_use", "tool_use"],
    ["pause_turn", "paused"],
    ["refusal", "refusal"],
    ["model_context_window_exceeded", "context_full"],
  ])("FR-MDL-07_stop_reason_%s", async (stop_reason, stopReason) => {
    const frames = [sse({ type: "message_delta", delta: { stop_reason } }), sse({ type: "message_stop" })];

    const { events } = await send("anthropic", {}, {}, frames);

    expect(events.at(-1)).toEqual({ type: "done", stopReason });
  });

  it("FR-MDL-07_usage_is_the_last_cumulative_one_and_counts_cache_tokens", async () => {
    const usage = { input_tokens: 5, cache_creation_input_tokens: 2, cache_read_input_tokens: 4 };
    const frames = [
      sse({ type: "message_start", message: { usage } }),
      sse({ type: "message_delta", delta: {}, usage: { output_tokens: 3 } }),
      sse({ type: "message_delta", delta: { stop_reason: "end_turn" }, usage: { output_tokens: 9 } }),
      sse({ type: "message_stop" }),
    ];

    const { events } = await send("anthropic", {}, {}, frames);

    expect(events.filter((e) => e.type === "usage")).toEqual([
      { type: "usage", inputTokens: 11, outputTokens: 9, isEstimated: false },
    ]);
  });
});

describe("Anthropic input tokens", () => {
  const cached = { input_tokens: 5, cache_creation_input_tokens: 2, cache_read_input_tokens: 4 };

  it.each([
    ["final_counts_replace_the_first_ones", { input_tokens: 6 }, { input_tokens: 9, cache_read_input_tokens: 24 }, 33],
    ["a_final_count_drops_the_first_cache_counts", cached, { input_tokens: 9 }, 9],
    ["without_a_final_count_the_first_ones_stay", cached, {}, 11],
    ["a_null_final_count_is_no_count", cached, { input_tokens: null }, 11],
  ])("FR-MDL-07_%s", async (_, first, last, inputTokens) => {
    const frames = [
      sse({ type: "message_start", message: { usage: { ...first, output_tokens: 0 } } }),
      sse({ type: "message_delta", delta: { stop_reason: "end_turn" }, usage: { ...last, output_tokens: 10 } }),
      sse({ type: "message_stop" }),
    ];

    const { events } = await send("anthropic", {}, {}, frames);

    expect(events).toContainEqual({ type: "usage", inputTokens, outputTokens: 10, isEstimated: false });
  });
});

describe("Google", () => {
  const thinking = {
    capabilities: { reasoning: "supported" },
    paramLimits: { reasoningEffort: "adjustable" },
  } as const;

  it("FR-MDL-13_uses_json_schema_fields_and_thinking_only_when_known", async () => {
    const params = { reasoningEffort: "high", responseFormat: jsonFormat } as const;

    const known = await send("google", params, thinking);
    await mock.close();
    const unknown = await send("google", params);

    expect(known.body.tools[0].functionDeclarations[0].parametersJsonSchema).toEqual(schema);
    expect(known.body.generationConfig).toMatchObject({
      responseJsonSchema: schema,
      thinkingConfig: { includeThoughts: true, thinkingLevel: "HIGH" },
    });
    expect(unknown.body.generationConfig).not.toHaveProperty("thinkingConfig");
    expect(unknown.events.filter((e) => e.type === "warning")).toHaveLength(1);
  });

  const finish = (finishReason: string) => [
    sse({
      candidates: [{ finishReason }],
      usageMetadata: { promptTokenCount: 1, candidatesTokenCount: 2, thoughtsTokenCount: 3 },
    }),
  ];

  it.each(["SAFETY", "PROHIBITED_CONTENT", "BLOCKLIST", "SPII", "RECITATION"])(
    "FR-MDL-07_%s_is_a_refusal_and_thought_tokens_are_output",
    async (reason) => {
      const { events } = await send("google", {}, {}, finish(reason));

      expect(events.at(-1)).toEqual({ type: "done", stopReason: "refusal" });
      expect(events).toContainEqual({ type: "usage", inputTokens: 1, outputTokens: 5, isEstimated: false });
    },
  );

  it.each(["MALFORMED_FUNCTION_CALL", "MISSING_THOUGHT_SIGNATURE"])("FR-MDL-07_%s_is_told", async (reason) => {
    const { events } = await send("google", {}, {}, finish(reason));

    expect(events.filter((e) => e.type === "warning")).toHaveLength(1);
    expect(events.at(-1)).toEqual({ type: "done", stopReason: "other" });
  });
});

describe("OpenAI and compatible", () => {
  it("FR-CONN-02_only_the_openai_preset_uses_max_completion_tokens", async () => {
    const openai = bundledPresets().find((p) => p.id === "openai")!;

    const official = await send("openai_compat", { maxOutputTokens: 9 }, { quirks: openai.quirks });
    await mock.close();
    const other = await send("openai_compat", { maxOutputTokens: 9 });

    expect(official.body).toMatchObject({ max_completion_tokens: 9 });
    expect(official.body).not.toHaveProperty("max_tokens");
    expect(other.body).toMatchObject({ max_tokens: 9 });
  });

  it("FR-MDL-07_content_filter_is_a_refusal", async () => {
    const frames = [sse({ choices: [{ delta: {}, finish_reason: "content_filter" }] }), sse("[DONE]")];

    const { events } = await send("openai_compat", {}, {}, frames);

    expect(events.at(-1)).toEqual({ type: "done", stopReason: "refusal" });
  });

  it("NFR-REL-02_cut_after_finish_reason_is_complete_with_estimated_usage", async () => {
    mock = await startMock(() => ({
      frames: [sse({ choices: [{ delta: { content: "all" }, finish_reason: "stop" }] })],
      isCut: true,
    }));

    const events = await collect(streamChat(targetFor("openai_compat", mock.url), ask("q"), { client }));

    expect(events.slice(-2)).toMatchObject([{ isEstimated: true }, { type: "done", stopReason: "end" }]);
  });
});
