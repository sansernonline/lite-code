import { callProvider, LOOKUP_TIMEOUT_MS, readText } from "./request";
import type { Connection, ProviderClient } from "./types";

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;

// Outside data: a hostile or broken endpoint must not flood the picker or the UI with huge or control-laden ids.
export const MAX_MODELS = 5_000;
const MAX_LIST_BYTES = 8_000_000;
const MAX_ID_LENGTH = 256;
const CONTROL_CHARS = /[\u0000-\u001f\u007f-\u009f]/g;

/** Pulls model ids out of `{data:[{id}]}` (OpenAI, Anthropic) or `{models:[{name}]}` (Google); skips malformed items. */
export function parseModelIds(body: unknown): string[] {
  if (!isRecord(body)) throw new Error("model list is not an object");
  const list = Array.isArray(body.data) ? body.data : body.models;
  if (!Array.isArray(list)) throw new Error("model list has no data or models array");
  const ids = list.flatMap((item) => {
    const id = isRecord(item) ? (item.id ?? item.name) : undefined;
    if (typeof id !== "string" || id.length > MAX_ID_LENGTH) return [];
    const clean = id.replace(CONTROL_CHARS, "").replace(/^models\//, "");
    return clean === "" ? [] : [clean];
  });
  return [...new Set(ids)].slice(0, MAX_MODELS);
}

// Each provider's own name for it; the first is what the server really takes, below what the model could.
const WINDOW_FIELDS = [
  "max_model_len",
  "context_length",
  "context_window",
  "inputTokenLimit",
  "max_input_tokens",
  "max_context_length",
];
const MIN_WINDOW = 256;

/** Tokens a model takes, by its id, for those the list says it of (FR-CTX-03). */
export function parseWindows(body: unknown): Map<string, number> {
  const windows = new Map<string, number>();
  const list = isRecord(body) ? (Array.isArray(body.data) ? body.data : body.models) : undefined;
  if (!Array.isArray(list)) return windows;
  for (const item of list) {
    const [id] = parseModelIds({ data: [item] });
    const size = WINDOW_FIELDS.map((field) => item?.[field]).find((v) => Number.isSafeInteger(v) && v >= MIN_WINDOW);
    if (id && size && !windows.has(id)) windows.set(id, size);
  }
  return windows;
}

/** Lists what the endpoint offers; importing is a separate, user-chosen step (FR-CONN-03). */
export async function discoverModels(
  connection: Connection,
  client: ProviderClient,
  { timeoutMs = LOOKUP_TIMEOUT_MS } = {},
): Promise<string[]> {
  const call = { path: connection.discoveryPath, signal: AbortSignal.timeout(timeoutMs) };
  const response = await callProvider(client, connection, call);
  if (response.status < 200 || response.status >= 300)
    throw new Error(`model discovery failed: HTTP ${response.status}`);
  const body: unknown = JSON.parse(await readText(response, MAX_LIST_BYTES));
  const ids = parseModelIds(body);
  connection.modelWindows = parseWindows(body);
  connection.discoveredModelCount = ids.length;
  return ids;
}
