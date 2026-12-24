import type { StreamEvent, StopReason } from "../stream/events";
import { jsonSchemaOf } from "./turns";
import type { Part } from "./turns";
import type { Adapter, Decoder } from "./types";
import {
  asCount,
  asList,
  asName,
  asRecord,
  asText,
  parseObject,
  signed,
  stopReasonOf,
  textEvents,
  toolEvent,
  usageEvent,
} from "./wire";

function toWirePart(part: Part): object {
  switch (part.type) {
    case "text":
      return { text: part.text, thoughtSignature: part.signature };
    case "thinking":
      return { text: part.text, thought: true, thoughtSignature: part.signature };
    // Only Anthropic issues these, so none reaches this dialect.
    case "redacted_thinking":
      return {};
    case "image":
      return { inlineData: { mimeType: part.mime, data: part.data } };
    case "tool_use":
      return {
        functionCall: { id: part.callId, name: part.name, args: part.args },
        thoughtSignature: part.signature,
      };
    case "tool_result":
      return { functionResponse: { id: part.callId, name: part.name, response: { result: part.text } } };
  }
}

const buildRequest: Adapter["buildRequest"] = (prepared, model) => {
  const { system, turns, tools, requiredTool, params, hasThoughts } = prepared;
  const schema = jsonSchemaOf(params);
  const effort = params.reasoningEffort;
  // The documented levels stop at XHIGH.
  const thinkingLevel = effort && (effort === "max" ? "XHIGH" : effort.toUpperCase());
  return {
    path: `/v1beta/models/${encodeURIComponent(model)}:streamGenerateContent?alt=sse`,
    body: {
      systemInstruction: system ? { parts: [{ text: system }] } : undefined,
      contents: turns.map(({ role, parts }) => ({
        role: role === "assistant" ? "model" : "user",
        parts: parts.map(toWirePart),
      })),
      tools: tools && [
        {
          functionDeclarations: tools.map((t) => ({
            name: t.name,
            description: t.description,
            parametersJsonSchema: t.inputSchema,
          })),
        },
      ],
      toolConfig: requiredTool
        ? { functionCallingConfig: { mode: "ANY", allowedFunctionNames: [requiredTool] } }
        : undefined,
      generationConfig: {
        temperature: params.temperature,
        topP: params.topP,
        maxOutputTokens: params.maxOutputTokens,
        thinkingConfig: hasThoughts || thinkingLevel ? { includeThoughts: true, thinkingLevel } : undefined,
        responseMimeType: schema && "application/json",
        // The structured-output page could not be read in full (2026-12-24): confirm against a real model.
        responseJsonSchema: schema,
      },
    },
  };
};

const STOP_REASONS: Record<string, StopReason> = {
  STOP: "end",
  MAX_TOKENS: "max_tokens",
  SAFETY: "refusal",
  PROHIBITED_CONTENT: "refusal",
  BLOCKLIST: "refusal",
  SPII: "refusal",
  RECITATION: "refusal",
};

const BROKEN_FINISH: Record<string, string> = {
  MALFORMED_FUNCTION_CALL: "โมเดลสร้างคำสั่งเครื่องมือที่ผิดรูปแบบ — ลองใหม่ หรือสลับโมเดล",
  MISSING_THOUGHT_SIGNATURE: "ปลายทางไม่รับประวัติการเรียกเครื่องมือ (ลายเซ็นหาย) — เริ่มแชตใหม่ หรือสลับโมเดล",
};

function createDecoder(): Decoder {
  let hasCalls = false;

  const readPart = (raw: unknown): StreamEvent[] => {
    const part = asRecord(raw);
    const signature = signed("google", part.thoughtSignature);
    if (!part.functionCall) return textEvents(part.thought ? "reasoning" : "text", part.text, signature);
    const { id, name, args } = asRecord(part.functionCall);
    hasCalls = true;
    const call = toolEvent(asName(id) || crypto.randomUUID(), name, JSON.stringify(args ?? {}));
    return [call.type === "tool_use" ? { ...call, ...signature } : call];
  };

  const finishEvents = (finish: string): StreamEvent[] => {
    const warning: StreamEvent[] = Object.hasOwn(BROKEN_FINISH, finish)
      ? [{ type: "warning", message: BROKEN_FINISH[finish] }]
      : [];
    const stopReason = hasCalls && finish === "STOP" ? "tool_use" : stopReasonOf(STOP_REASONS, finish);
    return [...warning, { type: "done", stopReason }];
  };

  return {
    end: () => [],
    read({ data }) {
      const chunk = parseObject(data);
      if (chunk.error) throw new Error("provider reported an error inside the stream");
      // A blocked prompt has no candidates at all.
      if (asRecord(chunk.promptFeedback).blockReason) return [{ type: "done", stopReason: "refusal" }];
      const candidate = asRecord(asList(chunk.candidates)[0]);
      const events = asList(asRecord(candidate.content).parts).flatMap(readPart);
      const finish = asText(candidate.finishReason);
      if (!finish) return events;
      if (chunk.usageMetadata) {
        const usage = asRecord(chunk.usageMetadata);
        const output = asCount(usage.candidatesTokenCount) + asCount(usage.thoughtsTokenCount);
        events.push(usageEvent(usage.promptTokenCount, output));
      }
      return [...events, ...finishEvents(finish)];
    },
  };
}

export const google: Adapter = { buildRequest, createDecoder };
