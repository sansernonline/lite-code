import { authHeaders } from "./status";
import type { Connection, FetchLike } from "./types";

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;

// Outside data: a hostile or broken endpoint must not flood the picker or the UI with huge or control-laden ids.
export const MAX_MODELS = 5_000;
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

/** Lists what the endpoint offers; importing is a separate, user-chosen step (FR-CONN-03). */
export async function discoverModels(
  connection: Connection,
  secret: string | undefined,
  fetch: FetchLike,
): Promise<string[]> {
  const response = await fetch(connection.baseUrl + connection.discoveryPath, {
    headers: authHeaders(connection, secret),
  });
  if (response.status < 200 || response.status >= 300)
    throw new Error(`model discovery failed: HTTP ${response.status}`);
  const ids = parseModelIds(await response.json());
  connection.discoveredModelCount = ids.length;
  return ids;
}
