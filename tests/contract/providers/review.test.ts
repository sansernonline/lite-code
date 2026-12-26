// Review round 1 of row 12: cancel, probe verdicts, tool calls, signatures, statuses.
import { afterEach, describe, expect, it } from "vitest";
import { ADAPTERS } from "../../../src/core/providers/adapters";
import { testConnection } from "../../../src/core/providers/connections/status";
import { DIALECTS } from "../../../src/core/providers/connections/types";
import type { Dialect } from "../../../src/core/providers/connections/types";
import { probeRoute } from "../../../src/core/providers/registry/capability";
import { createNameMap } from "../../../src/core/providers/registry/name-map";
import { createRegistry } from "../../../src/core/providers/registry/registry";
import { createAnswer } from "../../../src/core/providers/stream/answer";
import { streamChat } from "../../../src/core/providers/stream/chat";
import type { StreamEvent } from "../../../src/core/providers/stream/events";
import { probeRunners } from "../../../src/core/providers/stream/probe";
import { recordOutcome, selectRefusal, switchModel } from "../../../src/core/providers/stream/readiness";
import type { CanonicalMessage } from "../../../src/core/schema/content";
import { toCanonicalJson } from "../../../src/core/schema/content";
import { answerFrames, ask, collect, targetFor, WIRE } from "./fixtures";
import { startMock } from "./mock-server";
import type { Mock, Reply } from "./mock-server";
import { nodeClient } from "./node-client";

const client = nodeClient();
const mocks: Mock[] = [];
afterEach(() => Promise.all(mocks.splice(0).map((m) => m.close())));

async function serve(reply: Reply | ((call: number) => Reply)) {
  let calls = 0;
  const mock = await startMock(() => (typeof reply === "function" ? reply(++calls) : reply));
  mocks.push(mock);
  return mock;
}
const decode = (dialect: Dialect, ...datas: (object | string)[]): StreamEvent[] => {
  const decoder = ADAPTERS[dialect].createDecoder();
  return datas.flatMap((d) => decoder.read({ event: "", data: typeof d === "string" ? d : JSON.stringify(d) }));
};
const toolUses = (events: StreamEvent[]) => events.filter((e) => e.type === "tool_use");
/** What the next request would carry after this answer. */
async function nextBody(dialect: Dialect, blocks: CanonicalMessage["blocks"]) {
  const mock = await serve({ frames: answerFrames(dialect, ["ok"]) });
  const next = ask("more");
  const messages: CanonicalMessage[] = [
    ...ask("q").messages,
    { id: "a", role: "assistant", origin: "model", blocks },
    ...next.messages,
  ];
  await collect(streamChat(targetFor(dialect, mock.url), { ...next, messages }, { client }));
  return mock.requests[0].body;
}

describe.each(DIALECTS)("B1 cancel: %s", (dialect) => {
  it.each([true, false])(
    "FR-MDL-07_cancel_before_response_%s_is_not_a_failure_and_keeps_the_text",
    async (isBeforeResponse) => {
      const mock = await serve({ frames: WIRE[dialect].text(["hello "]), isOpen: true });
      const target = targetFor(dialect, mock.url);
      target.connection.status = "ready";
      const user = new AbortController();
      const answer = createAnswer();
      if (isBeforeResponse) user.abort();

      for await (const event of streamChat(target, ask("q"), { client, signal: user.signal })) {
        answer.apply(event);
        recordOutcome(target.connection, event);
        if (event.type === "text") user.abort();
      }

      expect(answer).toMatchObject({ isCancelled: true, error: null, canResume: false, status: "partial" });
      expect(answer.text).toBe(isBeforeResponse ? "" : "hello ");
      expect(target.connection.status).toBe("ready");
      expect(selectRefusal(target.connection)).toBeNull();
    },
  );
});

describe("B2 probe verdicts", () => {
  const sse = (o: object) => `data: ${JSON.stringify(o)}\n\n`;
  const lengthOnly = [sse({ choices: [{ delta: { reasoning_content: "hmm" }, finish_reason: "length" }] })];

  async function probe(reply: Reply) {
    const mock = await serve(reply);
    const registry = createRegistry(createNameMap([]));
    const target = targetFor("openai_compat", mock.url);
    const [route] = registry.importModels(target.connection, [{ upstreamModelId: "m-1" }]);
    registry.setCapabilities(route.id, { jsonSchema: "supported", vision: "supported" });
    const { jsonSchema, vision } = probeRunners(target, { client });
    const message = await probeRoute(registry, route.id, { jsonSchema, vision });
    return { route, message };
  }
  const refusal = (status: number, text: string): Reply => ({ status, json: { error: { message: text } } });

  it.each([
    ["404", refusal(404, "model not found")],
    ["401", refusal(401, "bad key")],
    ["429", refusal(429, "slow down")],
    ["500", refusal(500, "image and response_format failed")],
    ["another parameter", refusal(400, "Unsupported parameter: max_tokens")],
    ["token limit with no text", { frames: lengthOnly }],
  ])("FR-CONN-04_%s_is_unclear_and_changes_no_flag", async (_, reply) => {
    const { route, message } = await probe(reply);

    expect(route.capabilities).toMatchObject({ jsonSchema: "supported", vision: "supported" });
    expect(message).toContain("ยังไม่ได้ผล");
    expect(message).not.toContain("จะถูกปิด");
  });

  it.each([400, 422])("FR-CONN-04_%i_naming_the_feature_marks_only_that_one_unsupported", async (status) => {
    const { route, message } = await probe(refusal(status, "response_format is not supported by this model"));

    expect(route.capabilities).toMatchObject({ jsonSchema: "unsupported", vision: "supported" });
    expect(message).toContain("จะถูกปิด");
  });
});

describe("B3 B6 B7 tool calls", () => {
  const googleCall = { candidates: [{ content: { parts: [{ functionCall: { name: "f", args: {} } }] } }] };
  const openaiCall = (calls: object[], finish: string | null = "tool_calls") => ({
    choices: [{ delta: { tool_calls: calls }, finish_reason: finish }],
  });
  const call = (id: string | undefined, name: string, index?: number) => ({
    index,
    id,
    function: { name, arguments: "{}" },
  });

  it("FR-MDL-07_B3_missing_ids_are_unique_across_answers", () => {
    const openai = openaiCall([call(undefined, "f", 0)]);
    const events = [
      ...decode("google", googleCall),
      ...decode("google", googleCall),
      ...decode("openai_compat", openai),
      ...decode("openai_compat", openai),
    ];
    const ids = toolUses(events).map((e) => e.callId);

    expect(new Set(ids).size).toBe(4);
    expect(ids.every(Boolean)).toBe(true);
  });

  it.each(["__proto__", "constructor", "toString"])("FR-MDL-07_B6_finish_reason_%s_is_just_unknown", (reason) => {
    const openai = decode("openai_compat", { choices: [{ finish_reason: reason }] }, "[DONE]");
    const google = decode("google", { candidates: [{ finishReason: reason }] });
    const anthropic = decode(
      "anthropic",
      { type: "message_delta", delta: { stop_reason: reason } },
      { type: "message_stop" },
    );

    for (const events of [openai, google, anthropic])
      expect(events.at(-1)).toEqual({ type: "done", stopReason: "other" });
  });

  it("FR-MDL-07_B7_done_without_finish_reason_still_returns_the_calls", () => {
    const events = decode("openai_compat", openaiCall([call("a", "f", 0)], null), "[DONE]");

    expect(toolUses(events)).toMatchObject([{ callId: "a", name: "f" }]);
    expect(events.at(-1)).toEqual({ type: "done", stopReason: "tool_use" });
  });

  it("FR-MDL-07_B7_an_empty_finish_reason_is_not_a_finish", () => {
    const piece = (args: string) => ({ index: 0, id: "a", function: { name: "f", arguments: args } });

    const events = decode("openai_compat", openaiCall([piece('{"x":')], ""), openaiCall([piece("1}")]));

    expect(toolUses(events)).toMatchObject([{ name: "f", args: { x: 1 } }]);
  });

  it("FR-MDL-07_B7_calls_without_index_but_with_different_ids_stay_apart", () => {
    const events = decode("openai_compat", openaiCall([call("a", "f"), call("b", "g")]));

    expect(toolUses(events)).toMatchObject([
      { callId: "a", name: "f" },
      { callId: "b", name: "g" },
    ]);
  });
});

describe("B4 B8 signatures and blocks", () => {
  const googleParts = {
    candidates: [
      {
        content: {
          parts: [
            { text: "hm", thought: true, thoughtSignature: "S0" },
            { text: "see", thoughtSignature: "S1" },
            { functionCall: { id: "c1", name: "f", args: {} }, thoughtSignature: "S2" },
          ],
        },
        finishReason: "STOP",
      },
    ],
  };
  const blocksOf = (events: StreamEvent[]) => {
    const answer = createAnswer();
    events.forEach((e) => answer.apply(e));
    return answer;
  };
  const answered = (blocks: CanonicalMessage["blocks"]) => [
    ...blocks,
    { type: "tool_result" as const, callId: "c1", content: [{ type: "text" as const, text: "r" }] },
  ];

  it("FR-MDL-02_B4_google_signatures_return_to_google_only", async () => {
    const { blocks } = blocksOf(decode("google", googleParts));

    const google = JSON.stringify(await nextBody("google", answered(blocks)));
    const openai = JSON.stringify(await nextBody("openai_compat", answered(blocks)));
    const anthropic = JSON.stringify(await nextBody("anthropic", answered(blocks)));

    expect(google).toContain('"text":"see","thoughtSignature":"S1"');
    expect(google).toContain('"thoughtSignature":"S2"');
    expect(google).toContain('"text":"hm","thought":true,"thoughtSignature":"S0"');
    for (const other of [openai, anthropic]) expect(other).not.toMatch(/S0|S1|S2|thoughtSignature/);
  });

  it("FR-MDL-02_B4_anthropic_redacted_thinking_goes_back_unchanged", async () => {
    const redacted = { type: "redacted_thinking", data: "ENC" };
    const events = decode(
      "anthropic",
      { type: "content_block_start", index: 0, content_block: redacted },
      { type: "content_block_stop", index: 0 },
    );
    const { blocks } = blocksOf([...events, { type: "text", text: "a" }]);

    const body = await nextBody("anthropic", blocks);
    const elsewhere = JSON.stringify(await nextBody("openai_compat", blocks));

    expect(body.messages[1].content[0]).toEqual(redacted);
    expect(elsewhere).not.toContain("ENC");
  });

  it.each(DIALECTS)("FR-MDL-02_13b_an_answer_of_nothing_or_only_spaces_is_not_sent_again: %s", async (dialect) => {
    const without = await nextBody(dialect, []);
    const blank = await nextBody(dialect, [{ type: "text", text: "\n\n" }]);

    expect(blank).toEqual(without);
    expect(JSON.stringify(blank)).toContain("more");
    expect(JSON.stringify(blank)).not.toContain('"assistant"');
  });

  it("FR-MDL-02_B8_keeps_every_event_as_canonical_blocks_with_usage", () => {
    const answer = blocksOf([
      { type: "reasoning", text: "th" },
      { type: "reasoning", text: "", providerFormat: "anthropic", opaque: "sig" },
      { type: "text", text: "a" },
      { type: "text", text: "b" },
      { type: "tool_use", callId: "c1", name: "f", args: { x: 1 } },
      { type: "usage", inputTokens: 3, outputTokens: 4, isEstimated: false },
      { type: "done", stopReason: "tool_use" },
    ]);

    expect(answer.blocks).toEqual([
      { type: "reasoning", text: "th", providerFormat: "anthropic", opaque: "sig" },
      { type: "text", text: "ab" },
      { type: "tool_use", callId: "c1", name: "f", args: { x: 1 } },
    ]);
    expect(answer.usage).toEqual({ inputTokens: 3, outputTokens: 4, isEstimated: false });
  });

  it.each(DIALECTS)("FR-MDL-07_B8_%s_next_request_has_no_tool_use_without_a_result", async (dialect) => {
    const answer = blocksOf([
      { type: "text", text: "let me" },
      { type: "tool_use", callId: "c9", name: "lonely_tool", args: {} },
      { type: "cancelled" },
    ]);

    const body = JSON.stringify(await nextBody(dialect, answer.blocks));

    expect(body).toContain("let me");
    expect(body).not.toContain("lonely_tool");
  });
});

describe("B5 B9 status", () => {
  it("FR-CONN-12_B5_googles_400_api_key_invalid_is_a_bad_key", async () => {
    const mock = await serve({ status: 400, json: { error: { details: [{ reason: "API_KEY_INVALID" }] } } });

    const { status } = await testConnection(targetFor("google", mock.url).connection, { client });

    expect(status).toBe("bad_credentials");
  });

  it("FR-MDL-15_B9_one_timeout_does_not_block_the_model", () => {
    const { connection } = targetFor("openai_compat", "http://127.0.0.1:1");
    connection.status = "ready";

    recordOutcome(connection, { type: "error", errorClass: "timeout", isRetryable: true, message: "" });

    expect(selectRefusal(connection)).toBeNull();
  });

  it("FR-MDL-07_B9_anthropic_overloaded_in_the_stream_is_retryable", async () => {
    const overloaded = `event: error\ndata: {"type":"error","error":{"type":"overloaded_error"}}\n\n`;
    const mock = await serve({ frames: [...WIRE.anthropic.text(["a"]), overloaded] });

    const events = await collect(streamChat(targetFor("anthropic", mock.url), ask("q"), { client }));

    expect(events.filter((e) => e.type === "error")).toMatchObject([{ errorClass: "server_error", isRetryable: true }]);
  });
});

describe("B10 switching model", () => {
  it("FR-MDL-02_TC-MDL-021_switching_to_a_bad_key_model_keeps_model_A_and_the_conversation", async () => {
    const mock = await serve({ status: 401, json: {} });
    const b = { name: "B", connection: targetFor("anthropic", mock.url).connection };
    const a = { name: "A", connection: targetFor("openai_compat", mock.url).connection };
    const messages: CanonicalMessage[] = [1, 2, 3, 4, 5].flatMap((n) => ask(`turn ${n}`).messages);
    const conversation = { model: a, messages };
    const before = toCanonicalJson(conversation.messages);
    await collect(streamChat({ ...b, model: "m-1" }, ask("x"), { client })).then((events) =>
      events.forEach((e) => recordOutcome(b.connection, e)),
    );

    const result = switchModel(conversation, b);

    expect(result.refusal).toBe(
      "สลับไป B ไม่ได้ตอนนี้: กุญแจไม่ถูกต้อง — ยังใช้ A ต่อได้ หรือเปิดหน้า “การเชื่อมต่อ (API key)” เพื่อแก้",
    );
    expect(result.conversation.model.name).toBe("A");
    expect(toCanonicalJson(result.conversation.messages)).toBe(before);
  });

  it("FR-MDL-02_switching_to_a_ready_model_changes_only_the_model", () => {
    const { connection } = targetFor("anthropic", "http://127.0.0.1:1");
    connection.status = "ready";
    const conversation = { model: { name: "A", connection }, messages: ask("hi").messages };

    const result = switchModel(conversation, { name: "B", connection });

    expect(result).toMatchObject({ refusal: null, conversation: { model: { name: "B" } } });
    expect(result.conversation.messages).toBe(conversation.messages);
  });
});
