import { redact } from "../secrets";

export type LogLevel = "error" | "warn" | "info" | "debug";
type Context = Record<string, unknown>;

const RANK: Record<LogLevel, number> = { error: 0, warn: 1, info: 2, debug: 3 };
const NO_CID = "------";

export interface LoggerOptions {
  source: string;
  write: (line: string) => void;
  level?: LogLevel;
  cid?: string;
  now?: () => Date;
}

const pad = (n: number, width = 2) => String(n).padStart(width, "0");

function timestamp(d: Date): string {
  const offset = -d.getTimezoneOffset();
  const zone = `${offset < 0 ? "-" : "+"}${pad((Math.abs(offset) / 60) | 0)}:${pad(Math.abs(offset) % 60)}`;
  const date = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
  return `${date} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}.${pad(d.getMilliseconds(), 3)} ${zone}`;
}

// A value with a line break could forge a second log line.
const oneLine = (text: string) => text.replace(/[\r\n\t]+/g, " ");

const MAX_JSON_NODES = 1_000;
const DROPPED = "[log context dropped: could not be redacted]";

// Bounded so a context with deeply shared references cannot blow up into a huge line.
function toJson(value: unknown): string | undefined {
  let budget = MAX_JSON_NODES;
  return JSON.stringify(value, (_key, v: unknown) =>
    --budget < 0 ? "[Truncated]" : typeof v === "bigint" ? v.toString() : v,
  );
}

function formatValue(value: unknown): string {
  const text =
    typeof value === "string" || typeof value === "bigint"
      ? String(value)
      : value instanceof Error
        ? `${value.stack ?? value.message}`
        : toJson(value);
  const flat = oneLine(text ?? String(value));
  return /[\s"]/.test(flat) || flat === "" ? JSON.stringify(flat) : flat;
}

// Any failure yields a fixed placeholder: an error message here could carry the raw value.
function body(message: unknown, context: Context): string {
  try {
    const safe = redact({ message: String(message), context });
    const pairs = Object.entries(safe.context).map(([k, v]) => `${oneLine(k)}=${formatValue(v)}`);
    return `${oneLine(safe.message)}${pairs.length ? `  ${pairs.join(" ")}` : ""}`;
  } catch {
    return DROPPED;
  }
}

export function createLogger({ source, write, level = "info", cid = NO_CID, now = () => new Date() }: LoggerOptions) {
  const emit = (at: LogLevel, message: string, context: Context = {}) => {
    if (RANK[at] > RANK[level]) return;
    write(`${timestamp(now())} ${at.toUpperCase().padEnd(5)} [${cid}] ${source}  ${body(message, context)}`);
  };
  return {
    error: (m: string, c?: Context) => emit("error", m, c),
    warn: (m: string, c?: Context) => emit("warn", m, c),
    info: (m: string, c?: Context) => emit("info", m, c),
    debug: (m: string, c?: Context) => emit("debug", m, c),
  };
}
