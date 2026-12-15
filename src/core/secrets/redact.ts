import { maskSecret } from "./mask";

/** Provider key shapes (OpenAI, OpenRouter `sk-or-`, Anthropic `sk-ant-`, xAI, Google) and bearer tokens.
 * Sources only, shared with the TC-NFR-006 repo scan; build a RegExp per use (a shared /g keeps lastIndex). */
export const KEY_SHAPES: readonly string[] = [
  String.raw`\bsk-[A-Za-z0-9_-]{10,}`,
  String.raw`\bxai-[A-Za-z0-9_-]{10,}`,
  String.raw`\bAIza[0-9A-Za-z_-]{35}`,
  String.raw`(?<=\bbearer\s{1,16})[A-Za-z0-9._~+/=-]{8,}`,
];
const KEY_LIKE_NAME = String.raw`api[-_]?key|access[-_]?token|refresh[-_]?token|client[-_]?secret|key|token|secret|password|passwd|authorization|cookie|credentials?`;
// `DB_PASSWORD`, `aws-secret`: up to 4 words joined by - or _ before the name.
const NAME_PREFIX = String.raw`(?:[A-Za-z0-9]{1,32}[-_]){0,4}`;
// Whitespace inside look-behinds is capped: an unbounded \s+ rescans a long run of spaces at every position (quadratic).
// `name=value` / `name: value` in free text; an `Authorization: Bearer|Basic x` keeps its scheme word.
const KEY_VALUE = String.raw`(?<=\b${NAME_PREFIX}(?:${KEY_LIKE_NAME})["']?\s{0,16}[:=]\s{0,16}["']?)(?!(?:bearer|basic)\s)[^\s&"',;]+`;
const BASIC = String.raw`(?<=\bauthorization["']?\s{0,16}[:=]\s{0,16}["']?basic\s{1,16})[A-Za-z0-9+/=]{8,}`;
// Command lines (audit, agent output): `--password value`, `--token "several words"`, mysql `-pVALUE`.
const OPTION_VALUE = String.raw`(?<=(?:^|\s)--?${NAME_PREFIX}(?:${KEY_LIKE_NAME})\s{1,16})(?:"[^"]*"|'[^']*'|[^\s"']+)`;
const MYSQL_PASSWORD = String.raw`(?<=\b(?:mysql|mysqldump|mysqladmin|mariadb)\b[^\n]{0,200}?\s-p)\S+`;
// scheme://user:password@host and scheme://long-token@host.
const URL_PASSWORD = String.raw`(?<=\b[A-Za-z][A-Za-z0-9+.-]{0,31}:\/\/[^\s/:@]{1,256}:)[^\s/@]+(?=@)`;
const URL_TOKEN = String.raw`(?<=\b[A-Za-z][A-Za-z0-9+.-]{0,31}:\/\/)[^\s/:@]{16,}(?=@)`;
const PEM_BODY = String.raw`(?<=-----BEGIN [A-Z ]{0,32}PRIVATE KEY-----)[\s\S]+?(?=-----END)`;
const TEXT_PATTERNS = [
  PEM_BODY,
  URL_PASSWORD,
  URL_TOKEN,
  KEY_VALUE,
  OPTION_VALUE,
  MYSQL_PASSWORD,
  ...KEY_SHAPES,
  BASIC,
].map((source) => new RegExp(source, "gi"));
// Case-sensitive token shapes (Stripe-style live keys, cloud access key ids, git hosts, Slack, JWT), kept out of
// KEY_SHAPES so the repo scan stays as it is. Same list as src-tauri/src/keychain/redact.rs.
const TOKEN_PATTERNS = [
  String.raw`\b(?:sk|rk|pk)_(?:live|test)_[A-Za-z0-9]{10,}`,
  String.raw`\b(?:AKIA|ASIA)[0-9A-Z]{16}\b`,
  String.raw`\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_\w{20,}|glpat-[A-Za-z0-9_-]{20,}|xox[abpr]-[A-Za-z0-9-]{10,})\b`,
  String.raw`\beyJ[A-Za-z0-9_-]{5,}\.eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}`,
].map((source) => new RegExp(source, "g"));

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
  for (const pattern of [...TEXT_PATTERNS, ...TOKEN_PATTERNS]) out = out.replace(pattern, maskSecret);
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
