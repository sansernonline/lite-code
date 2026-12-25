// Reading what a provider sends: every value is untrusted, so wrong shapes become empty and text is cleaned.
import type { Signed } from "../../schema/content";
import type { StopReason, StreamEvent } from "../stream/events";

const CONTROL_CHARS = /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f]/g;
const MAX_NAME_LENGTH = 256;

export const asRecord = (v: unknown): Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v) ? (v as Record<string, unknown>) : {};
export const asList = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
export const asText = (v: unknown): string => (typeof v === "string" ? v.replace(CONTROL_CHARS, "") : "");
export const asName = (v: unknown): string => asText(v).slice(0, MAX_NAME_LENGTH);
export const asCount = (v: unknown): number => (typeof v === "number" && v >= 0 ? Math.floor(v) : 0);

/** Throws on anything but a JSON object. */
export function parseObject(data: string): Record<string, unknown> {
  const value: unknown = JSON.parse(data);
  if (typeof value !== "object" || value === null || Array.isArray(value)) throw new Error("not a JSON object");
  return value as Record<string, unknown>;
}

/** A signature travels exactly as received, so it is not cleaned. */
export const signed = (providerFormat: string, opaque: unknown): Signed =>
  typeof opaque === "string" && opaque ? { providerFormat, opaque } : {};

export const textEvents = (type: "text" | "reasoning", value: unknown, signature: Signed = {}): StreamEvent[] => {
  const text = asText(value);
  return text || signature.opaque ? [{ type, text, ...signature }] : [];
};

/** Own keys only: the reason is outside data, and `constructor` is not a stop reason. */
export const stopReasonOf = (table: Record<string, StopReason>, reason: string): StopReason =>
  Object.hasOwn(table, reason) ? table[reason] : "other";

export const usageEvent = (input: unknown, output: unknown): StreamEvent => ({
  type: "usage",
  inputTokens: asCount(input),
  outputTokens: asCount(output),
  isEstimated: false,
});

/** A call whose arguments are not valid JSON goes back to the model as an error, never runs with guessed values. */
export function toolEvent(callId: unknown, name: unknown, argsJson: string): StreamEvent {
  try {
    return { type: "tool_use", callId: asName(callId), name: asName(name), args: parseObject(argsJson || "{}") };
  } catch {
    return { type: "tool_use", callId: asName(callId), name: asName(name), args: {}, isInvalid: true };
  }
}
