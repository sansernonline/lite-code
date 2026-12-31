import { bundledPresets } from "./bundled";
import { isAmount, priceMicros, type ListedPrice, type ModelPrice } from "./price";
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

const TOKENS_PER_PRICE = 1_000_000;

/** `varies`: each request costs something beside its tokens. */
function tokenPrice(pricing: Record<string, unknown>): ModelPrice | "varies" | null {
  const inMicros = priceMicros(pricing.prompt, TOKENS_PER_PRICE);
  const outMicros = priceMicros(pricing.completion, TOKENS_PER_PRICE);
  const fee = priceMicros(pricing.request ?? "0", 1);
  if (inMicros === null || outMicros === null || fee === null) return null;
  return fee ? "varies" : { inMicros, outMicros };
}

/** The length an override starts at; `null` when it depends on anything else, such as the hour. */
function startOf(override: Record<string, unknown>): number | null {
  const conditions = Object.keys(override).filter((key) => !isAmount(override[key]));
  const start = override.min_prompt_tokens;
  const isByLength = conditions.length === 1 && Number.isSafeInteger(start) && Number(start) > 0;
  return isByLength ? Number(start) : null;
}

/** One price that is never too low without saying so: an override that breaks it makes it one that varies. */
function listedPrice(pricing: unknown): ListedPrice | "varies" | null {
  if (!isRecord(pricing)) return null;
  const base = tokenPrice(pricing);
  const overrides = pricing.overrides ?? [];
  if (!base || !Array.isArray(overrides)) return null;
  if (base === "varies") return base;
  let dearerFromTokens: number | undefined;
  for (const override of overrides) {
    if (!isRecord(override)) return null;
    const price = tokenPrice({ ...pricing, ...override });
    if (!price || price === "varies") return price;
    if (price.inMicros === base.inMicros && price.outMicros === base.outMicros) continue;
    const start = startOf(override);
    const isDearer = price.inMicros >= base.inMicros && price.outMicros >= base.outMicros;
    if (start === null || !isDearer) return "varies";
    dearerFromTokens = Math.min(start, dearerFromTokens ?? start);
  }
  return { ...base, dearerFromTokens };
}

/**
 * US dollars per token, as text; "-1" on a router whose price is not fixed (https://openrouter.ai/docs/api/reference/models,
 * read 2026-12-31). `overrides` as in the public list of that day.
 */
function parseOpenRouterPrices(body: unknown) {
  const prices = new Map<string, ListedPrice | "varies">();
  if (!isRecord(body) || !Array.isArray(body.data)) return prices;
  for (const item of body.data) {
    const [id] = parseModelIds({ data: [item] });
    const price = listedPrice(item?.pricing);
    if (id && price && !prices.has(id)) prices.set(id, price);
  }
  return prices;
}

/** The same field at another address may count in another unit, so only the provider's own address is believed. */
function listedPrices({ presetId, baseUrl }: Connection, body: unknown) {
  const preset = bundledPresets().find((p) => p.id === presetId && p.baseUrl === baseUrl);
  return preset?.discovery.priceFormat === "openrouter" ? parseOpenRouterPrices(body) : undefined;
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
  const prices = [...(listedPrices(connection, body) ?? [])];
  connection.listedPrices = new Map(prices.flatMap(([id, price]) => (price === "varies" ? [] : [[id, price]])));
  connection.variablePrices = new Set(prices.flatMap(([id, price]) => (price === "varies" ? [id] : [])));
  connection.discoveredModelCount = ids.length;
  return ids;
}
