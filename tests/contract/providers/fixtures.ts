// Provider wire formats, hand-written and not recorded from the services. Shapes follow the vendor documents read on
// 2026-12-24: platform.claude.com (messages, streaming), aistudio.google.com (generateContent; structured output was
// not fully readable), developers.openai.com (chat completions).
import { bundledPresets } from "../../../src/core/providers/connections/bundled";
import { connectionFromPreset } from "../../../src/core/providers/connections/connection";
import type { Dialect } from "../../../src/core/providers/connections/types";
import type { StreamEvent } from "../../../src/core/providers/stream/events";
import type { CanonicalRequest } from "../../../src/core/schema/content";
import { KEY, remember } from "./node-client";

const sse = (data: unknown, event?: string) =>
  `${event ? `event: ${event}\n` : ""}data: ${typeof data === "string" ? data : JSON.stringify(data)}\n\n`;
const anthropic = (type: string, fields: object = {}) => sse({ type, ...fields }, type);
const google = (parts: object[], extra: object = {}) =>
  sse({ candidates: [{ content: { role: "model", parts }, ...extra }] });
const openai = (delta: object, finish: string | null = null) =>
  sse({ choices: [{ index: 0, delta, finish_reason: finish }] });

interface Wire {
  preset: string;
  basePath: string;
  chatPath: string;
  modelsPath: string;
  keyHeader: [string, string];
  models: unknown;
  /** Text chunks, one frame each, without the closing frames. */
  text(chunks: string[]): string[];
  end(): string[];
  reasoning(text: string): string[];
  toolCall(name: string, args: object): string[];
}

export const WIRE: Record<Dialect, Wire> = {
  openai_compat: {
    preset: "openai",
    basePath: "/v1",
    chatPath: "/v1/chat/completions",
    modelsPath: "/v1/models",
    keyHeader: ["authorization", `Bearer ${KEY}`],
    models: { data: [{ id: "m-1" }] },
    text: (chunks) => chunks.map((content) => openai({ content })),
    end: () => [
      openai({}, "stop"),
      sse({ choices: [], usage: { prompt_tokens: 11, completion_tokens: 7 } }),
      sse("[DONE]"),
    ],
    reasoning: (text) => [openai({ reasoning_content: text })],
    toolCall: (name, args) => {
      const json = JSON.stringify(args);
      return [
        openai({ tool_calls: [{ index: 0, id: "c1", function: { name, arguments: json.slice(0, 3) } }] }),
        openai({ tool_calls: [{ index: 0, function: { arguments: json.slice(3) } }] }),
      ];
    },
  },
  anthropic: {
    preset: "anthropic",
    basePath: "",
    chatPath: "/v1/messages",
    modelsPath: "/v1/models",
    keyHeader: ["x-api-key", KEY],
    models: { data: [{ id: "m-1" }] },
    text: (chunks) => [
      anthropic("message_start", {
        message: {
          usage: { input_tokens: 6, cache_read_input_tokens: 3, cache_creation_input_tokens: 2, output_tokens: 1 },
        },
      }),
      anthropic("content_block_start", { index: 0, content_block: { type: "text", text: "" } }),
      ...chunks.map((text) => anthropic("content_block_delta", { index: 0, delta: { type: "text_delta", text } })),
    ],
    end: () => [
      anthropic("content_block_stop", { index: 0 }),
      anthropic("message_delta", { delta: { stop_reason: "end_turn" }, usage: { output_tokens: 7 } }),
      anthropic("message_stop"),
    ],
    reasoning: (thinking) => [
      anthropic("content_block_start", { index: 1, content_block: { type: "thinking" } }),
      anthropic("content_block_delta", { index: 1, delta: { type: "thinking_delta", thinking } }),
      anthropic("content_block_delta", { index: 1, delta: { type: "signature_delta", signature: "sig" } }),
      anthropic("content_block_stop", { index: 1 }),
    ],
    toolCall: (name, args) => {
      const json = JSON.stringify(args);
      const piece = (partial_json: string) =>
        anthropic("content_block_delta", { index: 2, delta: { type: "input_json_delta", partial_json } });
      return [
        anthropic("content_block_start", { index: 2, content_block: { type: "tool_use", id: "c1", name } }),
        piece(json.slice(0, 3)),
        piece(json.slice(3)),
        anthropic("content_block_stop", { index: 2 }),
      ];
    },
  },
  google: {
    preset: "google",
    basePath: "",
    chatPath: "/v1beta/models/m-1:streamGenerateContent?alt=sse",
    modelsPath: "/v1beta/models",
    keyHeader: ["x-goog-api-key", KEY],
    models: { models: [{ name: "models/m-1" }] },
    text: (chunks) => chunks.map((text) => google([{ text }])),
    end: () => [
      sse({
        candidates: [{ content: { parts: [] }, finishReason: "STOP" }],
        usageMetadata: { promptTokenCount: 11, candidatesTokenCount: 5, thoughtsTokenCount: 2 },
      }),
    ],
    reasoning: (text) => [google([{ text, thought: true }])],
    toolCall: (name, args) => [google([{ functionCall: { id: "c1", name, args } }])],
  },
};

export const answerFrames = (dialect: Dialect, chunks: string[]) => [
  ...WIRE[dialect].text(chunks),
  ...WIRE[dialect].end(),
];

export function connectionTo(dialect: Dialect, mockUrl: string, name = dialect as string) {
  const preset = bundledPresets().find((p) => p.id === WIRE[dialect].preset)!;
  return remember(connectionFromPreset(name, { ...preset, baseUrl: mockUrl + WIRE[dialect].basePath }));
}

export const targetFor = (dialect: Dialect, mockUrl: string) => ({
  connection: connectionTo(dialect, mockUrl),
  model: "m-1",
});

export const ask = (text: string): CanonicalRequest => ({
  messages: [{ id: "m1", role: "user", origin: "user", blocks: [{ type: "text", text }] }],
  params: {},
});

export async function collect(events: AsyncIterable<StreamEvent>) {
  const all: StreamEvent[] = [];
  for await (const event of events) all.push(event);
  return all;
}

export const textOf = (events: StreamEvent[]) => events.map((e) => (e.type === "text" ? e.text : "")).join("");
