import { errorEvent } from "../stream/errors";
import type { ErrorClass, StreamEvent, StopReason } from "../stream/events";
import { jsonSchemaOf } from "./turns";
import type { Part } from "./turns";
import type { Adapter, Decoder } from "./types";
import {
  asCount,
  asRecord,
  asText,
  parseObject,
  signed,
  stopReasonOf,
  textEvents,
  toolEvent,
  usageEvent,
} from "./wire";

// The API requires max_tokens.
const DEFAULT_MAX_TOKENS = 4096;

function toBlock(part: Part): object {
  switch (part.type) {
    case "text":
      return { type: "text", text: part.text };
    case "image":
      return { type: "image", source: { type: "base64", media_type: part.mime, data: part.data } };
    case "thinking":
      return { type: "thinking", thinking: part.text, signature: part.signature };
    case "redacted_thinking":
      return { type: "redacted_thinking", data: part.data };
    case "tool_use":
      return { type: "tool_use", id: part.callId, name: part.name, input: part.args };
    case "tool_result":
      return { type: "tool_result", tool_use_id: part.callId, content: part.text };
  }
}

const buildRequest: Adapter["buildRequest"] = (prepared, model) => {
  const { system, turns, tools, requiredTool, params } = prepared;
  const schema = jsonSchemaOf(params);
  const format = schema && { type: "json_schema", schema };
  const effort = params.reasoningEffort === "minimal" ? "low" : params.reasoningEffort;
  return {
    path: "/v1/messages",
    body: {
      model,
      stream: true,
      system,
      messages: turns.map(({ role, parts }) => ({ role, content: parts.map(toBlock) })),
      tools: tools?.map((t) => ({ name: t.name, description: t.description, input_schema: t.inputSchema })),
      tool_choice: requiredTool ? { type: "tool", name: requiredTool } : undefined,
      temperature: params.temperature,
      top_p: params.topP,
      max_tokens: params.maxOutputTokens ?? DEFAULT_MAX_TOKENS,
      output_config: format || effort ? { format, effort } : undefined,
    },
  };
};

const STOP_REASONS: Record<string, StopReason> = {
  end_turn: "end",
  stop_sequence: "end",
  max_tokens: "max_tokens",
  tool_use: "tool_use",
  pause_turn: "paused",
  refusal: "refusal",
  model_context_window_exceeded: "context_full",
};

const STREAM_ERRORS: Record<string, ErrorClass> = {
  overloaded_error: "server_error",
  api_error: "server_error",
  rate_limit_error: "rate_limited",
  authentication_error: "auth",
};

// `input_tokens` leaves out what was read from or written to the cache.
const inputTokens = (usage: Record<string, unknown>) =>
  asCount(usage.input_tokens) + asCount(usage.cache_creation_input_tokens) + asCount(usage.cache_read_input_tokens);

function createDecoder(): Decoder {
  const tools = new Map<unknown, { id: unknown; name: unknown; args: string }>();
  // Some servers give the real input count only in `message_delta`; its input and cache counts then replace the first
  // ones as a set. `message_delta` is cumulative, so the last values win and usage is reported once.
  let inputUsage: Record<string, unknown> = {};
  let outputTokens: unknown;
  let stopReason: StopReason = "end";

  const readDelta = (index: unknown, delta: Record<string, unknown>): StreamEvent[] => {
    const tool = tools.get(index);
    if (tool) tool.args += asText(delta.partial_json);
    return [
      ...textEvents("reasoning", delta.thinking, signed("anthropic", delta.signature)),
      ...textEvents("text", delta.text),
    ];
  };

  const handlers: Record<string, (data: Record<string, unknown>) => StreamEvent[]> = {
    message_start: (data) => {
      inputUsage = asRecord(asRecord(data.message).usage);
      return [];
    },
    content_block_start: ({ index, content_block }) => {
      const block = asRecord(content_block);
      if (block.type === "tool_use") tools.set(index, { id: block.id, name: block.name, args: "" });
      if (block.type !== "redacted_thinking") return [];
      return [{ type: "reasoning", text: "", isRedacted: true, ...signed("anthropic", block.data) }];
    },
    content_block_delta: ({ index, delta }) => readDelta(index, asRecord(delta)),
    content_block_stop: ({ index }) => {
      const tool = tools.get(index);
      tools.delete(index);
      return tool ? [toolEvent(tool.id, tool.name, tool.args)] : [];
    },
    message_delta: (data) => {
      const usage = asRecord(data.usage);
      if (typeof usage.input_tokens === "number") inputUsage = usage;
      outputTokens = usage.output_tokens ?? outputTokens;
      const reason = asText(asRecord(data.delta).stop_reason);
      if (reason) stopReason = stopReasonOf(STOP_REASONS, reason);
      return [];
    },
    message_stop: () => [
      ...(outputTokens === undefined ? [] : [usageEvent(inputTokens(inputUsage), outputTokens)]),
      { type: "done", stopReason },
    ],
    error: ({ error }) => {
      const type = asText(asRecord(error).type);
      return [errorEvent(Object.hasOwn(STREAM_ERRORS, type) ? STREAM_ERRORS[type] : "bad_response")];
    },
  };

  return {
    end: () => [],
    read({ data }) {
      const parsed = parseObject(data);
      const type = asText(parsed.type);
      return Object.hasOwn(handlers, type) ? handlers[type](parsed) : [];
    },
  };
}

export const anthropic: Adapter = { buildRequest, createDecoder };
