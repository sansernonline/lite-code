import { maskSecret } from "./mask";

/** Provider key shapes (OpenAI, OpenRouter `sk-or-`, Anthropic `sk-ant-`, xAI, Google) and bearer tokens.
 * Sources only, shared with the TC-NFR-006 repo scan; build a RegExp per use (a shared /g keeps lastIndex). */
export const KEY_SHAPES: readonly string[] = [
  String.raw`\bsk-[A-Za-z0-9_-]{10,}`,
  String.raw`\bxai-[A-Za-z0-9_-]{10,}`,
  String.raw`\bAIza[0-9A-Za-z_-]{35}`,
  String.raw`(?<=\bbearer\s{1,16})[A-Za-z0-9._~+/=-]{8,}`,
];
const KEY_LIKE_NAME = String.raw`api[-_]?key|access[-_]?token|refresh[-_]?token|client[-_]?secret|key|token|secret|password|passwd|pwd|authorization|bearer|cookie|credentials?`;
// `DB_PASSWORD`, `aws-secret`, `PGPASSWORD`, .NET `Database__Password`: up to 8 words each ending in - or _ (or two),
// then only `pg` may be glued to the name, so `monkey`, `hotkey`, `OLDPWD` stay plain.
const NAME_PREFIX = String.raw`(?:[A-Za-z0-9]{1,32}[-_]{1,2}){0,8}(?:pg)?`;
// Fullwidth ： and ＝ come from IME input.
const ASSIGN = "[:=\uFF1A\uFF1D]";
const SCHEME = String.raw`(?:bearer|basic|token)`;
// Whitespace inside look-behinds is capped: an unbounded \s+ rescans a long run of spaces at every position (quadratic).
// `name=value` / `name: value` in free text; an `Authorization: Bearer|Basic|Token x` keeps its scheme word.
// The leading look-ahead rejects a run of spaces before the costlier look-behind runs, and a value already masked (`…`).
const KEY_VALUE = String.raw`(?=[^\s&"',;…])(?<=\b${NAME_PREFIX}(?:${KEY_LIKE_NAME})["']?\s{0,16}${ASSIGN}\s{0,16}["']?(?:${SCHEME}\s{1,16})?)(?!${SCHEME}\s)[^\s&"',;]+`;
// Command lines (audit, agent output): `--password value`, `--token "several words"`, mysql `-pVALUE`.
const OPTION_VALUE = String.raw`(?<=(?:^|\s)--?${NAME_PREFIX}(?:${KEY_LIKE_NAME})\s{1,16})(?:"[^"]*"|'[^']*'|[^\s"']+)`;
// The rest of a mysql-family line; every `-pVALUE` on it is masked. `-p` is case-sensitive (`-P3306` is the port).
const MYSQL_LINE = String.raw`\b(?:mysql|mysqldump|mysqladmin|mariadb)\b[^\n]*`;
// A value under 12 chars always masks to the same text (mask.ts), so it is replaced natively without a callback,
// which keeps a line of thousands of `-pX` fast; the rest then go through maskSecret.
const MYSQL_SHORT_PASSWORD = /(\s-p)\S{1,11}(?!\S)/g;
const REDACTED = maskSecret("");
const SHORT_MASK = `$1${REDACTED}`;
const MYSQL_PASSWORD = /(\s-p)(\S{12,})/g;
// scheme://user:password@host and scheme://long-token@host.
const URL_PASSWORD = String.raw`(?<=\b[A-Za-z][A-Za-z0-9+.-]{0,31}:\/\/[^\s/:@]{0,256}:)[^\s/@]+(?=@)`;
// user:password@ with no scheme (`//u:p@h`, scp-style `u:p@host:repo`, JSON-escaped `https:\/\/u:p@h`). The password
// excludes the delimiters a user must follow, so match attempts never overlap (linear); `…` skips an already masked one.
// Not credentials: `mailto:a@b`, `npm:react@18`, `10:30@`, `--format=%h@`, and an image digest `node:20@sha256:…`.
const USER_PASSWORD = String.raw`(?<=(?:^|[\s/\\"'])(?!mailto:|npm:|\d+:|-)[^\s/\\:@"']{1,256}:)[^\s/\\@"'…]+(?=@(?!sha256:))`;
const URL_TOKEN = String.raw`(?<=\/\/|\\\/\\\/)[^\s/\\:@]{16,}(?=@)`;
// The body runs up to `-----END` or the end of the text, so header repeats cannot make it rescan the text.
const PEM_BODY = String.raw`(?<=-----BEGIN [A-Z ]{0,32}PRIVATE KEY-----)[\s\S]+?(?=-----END|$)`;
// maskSecret reads only the length (12 code points or more) and the last 4 code points. Under 12 UTF-16 units is
// under 12 code points, and any 24 units hold at least 12, so a long value is cut to its tail instead of copied whole.
const mask = (secret: string) =>
  secret.length < 12 ? REDACTED : maskSecret(secret.length > 24 ? secret.slice(-24) : secret);
type Replacer = (match: RegExpExecArray, text: string) => string;
// String.prototype.replace with a callback, for a /g pattern. A native callback replace spends ~10 ms on a 1 MB match;
// slicing the text around each match does not.
function replaceMatches(text: string, pattern: RegExp, replacer: Replacer): string {
  let out = "";
  let last = 0;
  pattern.lastIndex = 0;
  for (let m = pattern.exec(text); m; m = pattern.exec(text)) {
    out += text.slice(last, m.index);
    out += replacer(m, text);
    last = pattern.lastIndex;
    if (m[0] === "") pattern.lastIndex++;
  }
  return out + text.slice(last);
}
// A `pwd` set to a path (`PWD=/home/u`, `OLD_PWD=~/x`, `"pwd": "C:\\x"`) is a working directory, and `bash: pwd: …`
// is a shell error; any other `pwd` value is a password (`Server=db;PWD=…;`).
const PWD_NAME = /pwd["']?\s{0,16}[:=\uFF1A\uFF1D]\s{0,16}["']?$/i;
const SHELL_ERROR = /:\s{1,16}pwd:\s{0,16}$/i;
const PATH = /^(?:[/~]|[A-Za-z]:\\)/;
const isShellPwd = (value: string, before: string) =>
  PWD_NAME.test(before) && (PATH.test(value) || SHELL_ERROR.test(before));
const maskMatch = (m: RegExpExecArray) => mask(m[0]);
const maskUnlessShellPwd = ({ 0: value, index }: RegExpExecArray, text: string) =>
  isShellPwd(value, text.slice(Math.max(0, index - 64), index)) ? value : mask(value);
const maskSecond = (m: RegExpExecArray) => m[1] + mask(m[2]);
const maskMysqlPasswords = (m: RegExpExecArray) =>
  replaceMatches(m[0].replace(MYSQL_SHORT_PASSWORD, SHORT_MASK), MYSQL_PASSWORD, maskSecond);
// Lookbehinds rescan backwards from every position (slow on long runs of spaces), so each pattern runs
// only when its cheap trigger is in the text. Bearer is matched forward and keeps its scheme word.
const TEXT_SOURCES: [trigger: RegExp, source: string, replacer?: Replacer][] = [
  [/-----begin/i, PEM_BODY],
  [/:\/\//, URL_PASSWORD],
  [/@/, USER_PASSWORD],
  [/\/\/|\\\//, URL_TOKEN],
  [new RegExp(String.raw`(?:${KEY_LIKE_NAME})["']?\s{0,16}${ASSIGN}`, "i"), KEY_VALUE, maskUnlessShellPwd],
  // Name first: a line of `-x` options then fails at each dash without trying the prefix.
  [new RegExp(String.raw`(?:${KEY_LIKE_NAME})(?<=(?:^|\s)--?${NAME_PREFIX}(?:${KEY_LIKE_NAME}))\s`, "i"), OPTION_VALUE],
  [/mysql|mariadb/i, MYSQL_LINE, maskMysqlPasswords],
  ...[/sk-/i, /xai-/i, /AIza/i].map((trigger, i): [RegExp, string] => [trigger, KEY_SHAPES[i]]),
];
const TEXT_PATTERNS = TEXT_SOURCES.map(
  ([trigger, source, replacer = maskMatch]) => [trigger, new RegExp(source, "gi"), replacer] as const,
);
const BEARER = /\b(bearer\s{1,16})([A-Za-z0-9._~+/=-]{8,})/gi;
// Case-sensitive token shapes (Stripe-style live keys, cloud access key ids, git hosts, Slack, JWT), kept out of
// KEY_SHAPES so the repo scan stays as it is. Same list as src-tauri/src/keychain/redact.rs.
// Each runs only when its fixed part is in the text (a long run of `eyJ…` with no dot is slow to rule out).
const TOKEN_PATTERNS: [trigger: RegExp, pattern: RegExp][] = [
  [/_(?:live|test)_/, /\b(?:sk|rk|pk)_(?:live|test)_[A-Za-z0-9]{10,}/g],
  [/A[KS]IA/, /\b(?:AKIA|ASIA)[0-9A-Z]{16}\b/g],
  [
    /gh[pousr]_|github_pat_|glpat-|xox[abpr]-/,
    /\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_\w{20,}|glpat-[A-Za-z0-9_-]{20,}|xox[abpr]-[A-Za-z0-9-]{10,})\b/g,
  ],
  [/\.eyJ/, /(?<![\w-])eyJ[A-Za-z0-9_-]{5,}\.eyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{5,}/g],
];

const SENSITIVE_NAME = /(apikey|token|secret|password|passwd|authorization|bearer|cookie|credentials?)$|^key$/;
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
  for (const [trigger, pattern, replacer] of TEXT_PATTERNS) {
    if (trigger.test(out)) out = replaceMatches(out, pattern, replacer);
  }
  if (/bearer/i.test(out)) out = replaceMatches(out, BEARER, maskSecond);
  for (const [trigger, pattern] of TOKEN_PATTERNS) {
    if (trigger.test(out)) out = replaceMatches(out, pattern, maskMatch);
  }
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
