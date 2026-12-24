/** API-SPEC 5.8: four small real requests. Declared metadata is never consulted (FR-CONN-04). */
import type { CanonicalRequest } from "../../schema/content";
import type { ProbeRunners } from "../registry/capability";
import type { Capability } from "../registry/types";
import { streamChat } from "./chat";
import type { ChatDeps, ChatTarget } from "./chat";
import type { StreamEvent } from "./events";

const RED_PIXEL_PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";
const PROBE_MAX_TOKENS = 256;

const probeRequest = (text: string, extra: Partial<CanonicalRequest> = {}): CanonicalRequest => ({
  messages: [{ id: "probe", role: "user", origin: "user", blocks: [{ type: "text", text }] }],
  params: { maxOutputTokens: PROBE_MAX_TOKENS },
  ...extra,
});

const textOf = (events: StreamEvent[]) => events.map((e) => (e.type === "text" ? e.text : "")).join("");

function isBoolAnswer(text: string): boolean {
  try {
    return typeof (JSON.parse(text) as { ok?: unknown } | null)?.ok === "boolean";
  } catch {
    return false;
  }
}

export function probeRunners(target: ChatTarget, deps: ChatDeps): ProbeRunners {
  // What is being tested must be sent, whatever the route's flags say now.
  const untested = { ...target, capabilities: undefined };

  /**
   * False ("cannot") only when a refused request names the feature, or a finished answer lacks it. Everything else
   * (outage, bad key, unknown model, another parameter, token limit) throws: unclear.
   */
  const passes = async (feature: Capability, request: CanonicalRequest, isPass: (events: StreamEvent[]) => boolean) => {
    const events: StreamEvent[] = [];
    for await (const event of streamChat(untested, request, deps)) events.push(event);
    const failed = events.find((e) => e.type === "error");
    if (failed?.refusedFeatures?.includes(feature)) return false;
    if (!failed && isPass(events)) return true;
    const end = events.find((e) => e.type === "done");
    if (end?.stopReason !== "end" && end?.stopReason !== "tool_use") throw new Error("unclear probe");
    return false;
  };

  const schema = { type: "object", properties: { ok: { type: "boolean" } }, required: ["ok"] };
  const echo = {
    name: "echo",
    description: "Returns the given text",
    inputSchema: { type: "object", properties: { text: { type: "string" } }, required: ["text"] },
  };
  const image = { type: "image", mime: "image/png", blobId: "pixel" } as const;
  const colorQuestion = probeRequest("", { blobs: { pixel: RED_PIXEL_PNG } });
  colorQuestion.messages[0].blocks = [image, { type: "text", text: "What colour is this image? One word." }];

  return {
    streaming: () =>
      passes(
        "streaming",
        probeRequest("Count from 1 to 5."),
        (events) => events.filter((e) => e.type === "text").length >= 2,
      ),
    toolCalling: () =>
      passes("toolCalling", probeRequest('Call echo with "ping".', { tools: [echo], requiredTool: "echo" }), (events) =>
        events.some((e) => e.type === "tool_use" && e.name === "echo"),
      ),
    jsonSchema: () =>
      passes(
        "jsonSchema",
        probeRequest("Say hello.", {
          params: { maxOutputTokens: PROBE_MAX_TOKENS, responseFormat: { type: "json_schema", schema } },
        }),
        (events) => isBoolAnswer(textOf(events)),
      ),
    vision: () => passes("vision", colorQuestion, (events) => /\bred\b|แดง/i.test(textOf(events))),
  };
}
