import type { StreamEvent, StopReason } from "../stream/events";
import { jsonSchemaOf } from "./turns";
import type { Part, PreparedTurn } from "./turns";
import type { Adapter, Decoder } from "./types";
import { asList, asRecord, asText, parseObject, stopReasonOf, textEvents, toolEvent, usageEvent } from "./wire";

const MAX_TOOL_CALLS = 128;

function contentPart(part: Part): object[] {
  if (part.type === "text") return [{ type: "text", text: part.text }];
  if (part.type === "image")
    return [{ type: "image_url", image_url: { url: `data:${part.mime};base64,${part.data}` } }];
  return [];
}

function toMessages({ role, parts }: PreparedTurn): object[] {
  const results = parts.flatMap((p) =>
    p.type === "tool_result" ? [{ role: "tool", tool_call_id: p.callId, content: p.text }] : [],
  );
  const calls = parts.flatMap((p) =>
    p.type === "tool_use"
      ? [{ id: p.callId, type: "function", function: { name: p.name, arguments: JSON.stringify(p.args) } }]
      : [],
  );
  const content = parts.flatMap(contentPart);
  if (!content.length && !calls.length) return results;
  // Plain string when it is only text: many compatible servers refuse the list form.
  const isTextOnly = parts.every((p) => p.type !== "image");
  const body = isTextOnly ? parts.map((p) => (p.type === "text" ? p.text : "")).join("") : content;
  return [...results, { role, content: body, ...(calls.length ? { tool_calls: calls } : {}) }];
}

const buildRequest: Adapter["buildRequest"] = (prepared, model, quirks) => {
  const { system, turns, tools, requiredTool, params } = prepared;
  const schema = jsonSchemaOf(params);
  const maxTokensName = asText(quirks.maxOutputTokensParam) || "max_tokens";
  return {
    path: "/chat/completions",
    body: {
      model,
      stream: true,
      stream_options: quirks.includeUsageInStream === false ? undefined : { include_usage: true },
      messages: [...(system ? [{ role: "system", content: system }] : []), ...turns.flatMap(toMessages)],
      tools: tools?.map((t) => ({
        type: "function",
        function: { name: t.name, description: t.description, parameters: t.inputSchema },
      })),
      tool_choice: requiredTool ? { type: "function", function: { name: requiredTool } } : undefined,
      temperature: params.temperature,
      top_p: params.topP,
      [maxTokensName]: params.maxOutputTokens,
      reasoning_effort: params.reasoningEffort,
      response_format: schema && { type: "json_schema", json_schema: { name: "response", schema } },
    },
  };
};

const STOP_REASONS: Record<string, StopReason> = {
  stop: "end",
  length: "max_tokens",
  tool_calls: "tool_use",
  content_filter: "refusal",
};

function createDecoder(): Decoder {
  // Some compatible servers send no index: the id, then the previous call, says which one a piece belongs to.
  const calls = new Map<number | string, { id: string; name: string; args: string }>();
  let lastKey: number | string = 0;
  let stopReason: StopReason | undefined;

  const collectCall = (raw: unknown) => {
    const { index, id, function: fn } = asRecord(raw);
    const key = typeof index === "number" ? index : asText(id) || lastKey;
    lastKey = key;
    if (!calls.has(key) && calls.size >= MAX_TOOL_CALLS) return;
    const call = calls.get(key) ?? { id: "", name: "", args: "" };
    call.id ||= asText(id);
    call.name ||= asText(asRecord(fn).name);
    call.args += asText(asRecord(fn).arguments);
    calls.set(key, call);
  };
  const flush = () => {
    const events = [...calls.values()].map((c) => toolEvent(c.id || crypto.randomUUID(), c.name, c.args));
    calls.clear();
    return events;
  };
  const end = (): StreamEvent[] => (stopReason ? [{ type: "done", stopReason }] : []);

  return {
    end,
    read({ data }) {
      if (data === "[DONE]") {
        const pending = flush();
        return [...pending, { type: "done", stopReason: stopReason ?? (pending.length ? "tool_use" : "end") }];
      }
      const chunk = parseObject(data);
      if (chunk.error) throw new Error("provider reported an error inside the stream");
      const choice = asRecord(asList(chunk.choices)[0]);
      const delta = asRecord(choice.delta);
      const events = [
        ...textEvents("reasoning", delta.reasoning_content ?? delta.reasoning),
        ...textEvents("text", delta.content),
      ];
      asList(delta.tool_calls).forEach(collectCall);
      // Some servers send "" on every piece before the real one.
      if (typeof choice.finish_reason === "string" && choice.finish_reason) {
        stopReason = stopReasonOf(STOP_REASONS, choice.finish_reason);
        events.push(...flush());
      }
      if (chunk.usage) {
        const usage = asRecord(chunk.usage);
        events.push(usageEvent(usage.prompt_tokens, usage.completion_tokens));
      }
      return events;
    },
  };
}

export const openaiCompat: Adapter = { buildRequest, createDecoder };
