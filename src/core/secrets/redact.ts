import { maskSecret } from "./mask";

/** Provider key shapes (OpenAI, OpenRouter `sk-or-`, Anthropic `sk-ant-`, xAI, Google) and bearer tokens.
 * Sources only, shared with the TC-NFR-006 repo scan; build a RegExp per use (a shared /g keeps lastIndex). */
export const KEY_SHAPES: readonly string[] = [
  String.raw`\bsk-[A-Za-z0-9_-]{10,}`,
  String.raw`\bxai-[A-Za-z0-9_-]{10,}`,
  String.raw`\bAIza[0-9A-Za-z_-]{35}`,
  String.raw`(?<=\bbearer\s{1,16})[A-Za-z0-9._~+/=-]{8,}`,
];
const KEY_LIKE_NAME = String.raw`api[-_]?key|access[-_]?token|refresh[-_]?token|client[-_]?secret|key|token|secret|password|passwd|authorization|cookie`;
// Whitespace inside look-behinds is capped: an unbounded \s+ rescans a long run of spaces at every position (quadratic).
// `name=value` / `name: value` in free text; an `Authorization: Bearer|Basic x` keeps its scheme word.
const KEY_VALUE = String.raw`(?<=\b(?:${KEY_LIKE_NAME})["']?\s{0,16}[:=]\s{0,16}["']?)(?!(?:bearer|basic)\s)[^\s&"',;]+`;
const BASIC = String.raw`(?<=\bauthorization["']?\s{0,16}[:=]\s{0,16}["']?basic\s{1,16})[A-Za-z0-9+/=]{8,}`;
const TEXT_PATTERNS = [KEY_VALUE, ...KEY_SHAPES, BASIC].map((source) => new RegExp(source, "gi"));

const SENSITIVE_NAME = /(apikey|token|secret|password|passwd|authorization|cookie|credentials?)$|^key$/;
const MAX_DEPTH = 12;
const MAX_NODES = 10_000;
const CIRCULAR = "[Circular]";
const TRUNCATED = "[Truncated]";

const registered = new Set<string>();

export function registerSecret(value: string): void {
  if (value) registered.add(value);
}

export function clearRegisteredSecrets(): void {
  registered.clear();
}

function redactString(text: string): string {
  let out = text;
  for (const secret of [...registered].sort((a, b) => b.length - a.length)) {
    out = out.split(secret).join(maskSecret(secret));
  }
  for (const pattern of TEXT_PATTERNS) out = out.replace(pattern, maskSecret);
  return out;
}

const isSensitive = (name: string) => SENSITIVE_NAME.test(name.toLowerCase().replace(/[-_]/g, ""));
const hide = (value: unknown) => (typeof value === "string" ? maskSecret(value) : "[redacted]");

function read(source: object, key: string): unknown {
  try {
    return (source as Record<string, unknown>)[key];
  } catch {
    return "[unreadable]";
  }
}

interface Walk {
  seen: WeakMap<object, unknown>;
  nodes: number;
}

function redactPairs(pairs: [string, unknown][], walk: Walk, depth: number): Record<string, unknown> {
  const copy: Record<string, unknown> = {};
  for (const [key, inner] of pairs) {
    copy[redactString(key)] = isSensitive(key) ? hide(inner) : redactValue(inner, walk, depth + 1);
  }
  return copy;
}

function redactError(error: Error, walk: Walk, depth: number): Error {
  const copy = new Error(redactString(String(error.message)));
  copy.name = redactString(String(error.name));
  copy.stack = typeof error.stack === "string" ? redactString(error.stack) : undefined;
  const extra = Object.getOwnPropertyNames(error).filter((k) => !["message", "stack", "name"].includes(k));
  return Object.assign(
    copy,
    redactPairs(
      extra.map((k) => [k, read(error, k)]),
      walk,
      depth,
    ),
  );
}

function redactObject(value: object, walk: Walk, depth: number): unknown {
  if (value instanceof Error) return redactError(value, walk, depth);
  if (value instanceof Date) return Number.isNaN(value.getTime()) ? "Invalid Date" : value.toISOString();
  if (value instanceof URL) return redactString(value.href);
  if (value instanceof Map)
    return redactPairs(
      [...value].map(([k, v]) => [String(k), v]),
      walk,
      depth,
    );
  if (value instanceof Set || Array.isArray(value)) return [...value].map((v) => redactValue(v, walk, depth + 1));
  return redactPairs(
    Object.keys(value).map((k) => [k, read(value, k)]),
    walk,
    depth,
  );
}

// Each object is copied once (WeakMap): shared references reuse the copy, a cycle back to an ancestor gets CIRCULAR.
function redactValue(value: unknown, walk: Walk, depth: number): unknown {
  if (typeof value === "string") return redactString(value);
  if (typeof value === "function") return "[Function]";
  if (typeof value !== "object" || value === null) return value;
  if (walk.seen.has(value)) return walk.seen.get(value);
  if (depth >= MAX_DEPTH || ++walk.nodes > MAX_NODES) return TRUNCATED;
  walk.seen.set(value, CIRCULAR);
  const copy = redactObject(value, walk, depth);
  walk.seen.set(value, copy);
  return copy;
}

/** Masks key shapes, key-like values, registered secrets and everything under a sensitive name. Returns a copy. */
export function redact<T>(value: T): T {
  return redactValue(value, { seen: new WeakMap(), nodes: 0 }, 0) as T;
}
