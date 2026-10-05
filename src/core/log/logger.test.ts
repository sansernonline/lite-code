import { mkdtempSync, readdirSync, readFileSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import { clearRegisteredSecrets, registerSecret } from "../secrets/redact";
import { OPENAI_KEY, ODD_SHAPE_SECRET } from "../secrets/fixtures";
import { createFileSink } from "./file-sink";
import { createLogger } from "./logger";

afterEach(clearRegisteredSecrets);

const fixedNow = () => new Date("2026-10-05T09:42:13.482Z");
const collect = () => {
  const lines: string[] = [];
  return { lines, write: (l: string) => lines.push(l) };
};

describe("NFR-SEC-02_TC-NFR-007_logger_redacts_every_line", () => {
  it("masks a key in the message, in context and in an error stack", () => {
    const { lines, write } = collect();
    const log = createLogger({ source: "conn", write, now: fixedNow });

    log.error(`auth failed ${OPENAI_KEY}`, { url: `x?k=${OPENAI_KEY}`, err: new Error(OPENAI_KEY) });

    expect(lines.join("\n")).not.toContain(OPENAI_KEY);
  });

  it("masks a registered secret of unknown shape", () => {
    registerSecret(ODD_SHAPE_SECRET);
    const { lines, write } = collect();

    createLogger({ source: "conn", write }).warn("retry", { value: ODD_SHAPE_SECRET });

    expect(lines[0]).not.toContain(ODD_SHAPE_SECRET);
  });

  it("never writes the secret into the daily log file (file scan)", () => {
    const dir = mkdtempSync(join(tmpdir(), "agent-desk-log-"));
    const logDir = join(dir, "logs");
    registerSecret(ODD_SHAPE_SECRET);
    const log = createLogger({ source: "conn", write: createFileSink(logDir, fixedNow) });

    log.error(`boom ${OPENAI_KEY}`, { token: ODD_SHAPE_SECRET });

    const text = readdirSync(logDir)
      .map((f) => readFileSync(join(logDir, f), "utf8"))
      .join("");
    rmSync(dir, { recursive: true });
    expect(text).toContain("boom");
    expect(text).not.toContain(OPENAI_KEY);
    expect(text).not.toContain(ODD_SHAPE_SECRET);
  });
});

describe("NFR-SEC-02_TC-NFR-007_logger_format", () => {
  it("writes one line: time level cid source message context", () => {
    const { lines, write } = collect();
    createLogger({ source: "conn", write, now: fixedNow }).info("connected", { id: "c1", note: "a b" });

    expect(lines[0]).toMatch(
      /^2026-10-05 \d\d:\d\d:\d\d\.482 [+-]\d\d:\d\d INFO {2}\[------\] conn {2}connected {2}id=c1 note="a b"$/,
    );
  });

  it("strips line breaks so a value cannot forge a second log line", () => {
    const { lines, write } = collect();
    createLogger({ source: "conn", write }).info("x\nFAKE", { v: "a\r\nb" });

    expect(lines[0]).not.toMatch(/[\r\n]/);
  });

  it("drops lines below the configured level", () => {
    const { lines, write } = collect();
    const log = createLogger({ source: "conn", write, level: "warn" });

    log.info("quiet");
    log.error("loud");

    expect(lines).toHaveLength(1);
  });

  it("names the file app-YYYYMMDD.log", () => {
    const dir = mkdtempSync(join(tmpdir(), "agent-desk-log-"));
    createFileSink(join(dir, "l"), fixedNow)("hello");

    const names = readdirSync(join(dir, "l"));
    rmSync(dir, { recursive: true });
    expect(names).toEqual(["app-20261005.log"]);
  });
});

describe("NFR-SEC-02_TC-NFR-007_logger_never_leaks_on_bad_input", () => {
  it("writes a placeholder instead of throwing when a context getter throws with a key", () => {
    const { lines, write } = collect();
    const context = {
      get bad(): string {
        throw new Error(`boom ${OPENAI_KEY}`);
      },
    };

    createLogger({ source: "conn", write }).info("m", context);

    expect(lines.join(" ")).not.toContain(OPENAI_KEY);
  });

  it("logs a BigInt context value", () => {
    const { lines, write } = collect();

    createLogger({ source: "conn", write }).info("m", { n: 1n, deep: { big: 2n } });

    expect(lines[0]).toMatch(/n=1 deep=.*2/);
  });

  it("masks a message that is not a string", () => {
    const { lines, write } = collect();
    const message = { toString: () => OPENAI_KEY } as unknown as string;

    createLogger({ source: "conn", write }).info(message);

    expect(lines[0]).not.toContain(OPENAI_KEY);
  });

  it("masks a key used as a context name", () => {
    const { lines, write } = collect();

    createLogger({ source: "conn", write }).info("m", { [OPENAI_KEY]: "v" });

    expect(lines[0]).not.toContain(OPENAI_KEY);
  });

  it("keeps a line short when the context shares references deeply", () => {
    let node: Record<string, unknown> = { v: 1 };
    for (let i = 0; i < 22; i++) node = { a: node, b: node };
    const { lines, write } = collect();
    const started = performance.now();

    createLogger({ source: "conn", write }).info("m", { node });

    expect(performance.now() - started).toBeLessThan(200);
  });

  it.skipIf(process.platform === "win32")(
    "creates the log folder and file readable by the current user only (skipped on Windows: no POSIX modes)",
    () => {
      const dir = mkdtempSync(join(tmpdir(), "agent-desk-log-"));
      const logDir = join(dir, "logs");
      createFileSink(logDir, fixedNow)("hello");

      const modes = [statSync(logDir).mode & 0o777, statSync(join(logDir, "app-20261005.log")).mode & 0o777];
      rmSync(dir, { recursive: true });
      expect(modes).toEqual([0o700, 0o600]);
    },
  );
});
