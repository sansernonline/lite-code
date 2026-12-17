import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it } from "vitest";
import { clearRegisteredSecrets, redact, registerSecret } from "./redact";
import {
  ANTHROPIC_KEY,
  BEARER_TOKEN,
  GOOGLE_KEY,
  ODD_SHAPE_SECRET,
  OPENAI_KEY,
  OPENROUTER_KEY,
  XAI_KEY,
} from "./fixtures";

// TC-NFR-060 bound (100 ms) measured as CPU time of this test process: it counts the masking work,
// not time spent waiting while other test files or programs keep the machine busy.
const cpuNow = (): number => {
  const used = process.cpuUsage();
  return (used.user + used.system) / 1000;
};

afterEach(clearRegisteredSecrets);

describe("NFR-SEC-02_TC-NFR-060_redact_known_key_shapes", () => {
  it("masks an OpenAI-style key and keeps only the last 4", () => {
    expect(redact(`key=${OPENAI_KEY} failed`)).toBe("key=…7890 failed");
  });

  it("masks an Anthropic key", () => {
    expect(redact(`x ${ANTHROPIC_KEY}`)).not.toContain(ANTHROPIC_KEY);
  });

  it("masks a Google key", () => {
    expect(redact(`url?key=${GOOGLE_KEY}`)).not.toContain(GOOGLE_KEY);
  });

  it("masks a bearer token but keeps the word Bearer", () => {
    expect(redact(`Authorization: Bearer ${BEARER_TOKEN}`)).toBe("Authorization: Bearer …90ab");
  });

  it("leaves the exact connection error message untouched", () => {
    const msg = "เชื่อมต่อไม่สำเร็จ: ปลายทางไม่ยอมรับกุญแจนี้ — ตรวจว่าคัดลอกกุญแจครบ แล้วลองใหม่";
    expect(redact(msg)).toBe(msg);
  });
});

describe("NFR-SEC-02_TC-NFR-007_redact_registered_secrets_and_structures", () => {
  it("masks a registered secret of unknown shape", () => {
    registerSecret(ODD_SHAPE_SECRET);
    expect(redact(`failed with ${ODD_SHAPE_SECRET}!`)).toBe("failed with …4321!");
  });

  it("does not touch the same text when the secret is not registered", () => {
    expect(redact(ODD_SHAPE_SECRET)).toBe(ODD_SHAPE_SECRET);
  });

  it("masks inside nested objects and arrays without mutating the input", () => {
    const input = { a: [{ b: `k ${OPENAI_KEY}` }] };
    const out = redact(input);
    expect(JSON.stringify(out)).not.toContain(OPENAI_KEY);
    expect(input.a[0].b).toContain(OPENAI_KEY);
  });

  it("masks the message and stack of an Error and keeps it an Error", () => {
    const out = redact(new Error(`401 for ${OPENAI_KEY}`));
    expect(out).toBeInstanceOf(Error);
    expect(`${out.message}${out.stack}`).not.toContain(OPENAI_KEY);
  });

  it("masks string values under sensitive key names whatever their shape", () => {
    const out = redact({ headers: { Authorization: "Basic dXNlcjpwYXNzd29yZA==", "x-api-key": ODD_SHAPE_SECRET } });
    expect(JSON.stringify(out)).not.toMatch(/dXNlcjpwYXNzd29yZA|hunter2/);
  });

  it("keeps numbers under token-like names (usage counters)", () => {
    expect(redact({ tokensIn: 120, secretCount: 2 })).toEqual({ tokensIn: 120, secretCount: 2 });
  });

  it("survives circular references", () => {
    const a: Record<string, unknown> = { k: OPENAI_KEY };
    a.self = a;
    expect(JSON.stringify(redact(a))).not.toContain(OPENAI_KEY);
  });
});

const PLAIN = "plainvalue-zzzz-9999";
const leaks = (value: unknown, secret: string) => JSON.stringify(redact(value)).includes(secret);

describe("NFR-SEC-02_TC-NFR-060_redact_more_key_shapes_in_free_text", () => {
  it.each([
    ["xAI", XAI_KEY],
    ["OpenRouter", OPENROUTER_KEY],
  ])("masks an %s key inside a provider error body", (_name, key) => {
    expect(redact(`401 {"error":"Incorrect API key provided: ${key}"}`)).not.toContain(key);
  });

  it.each([
    `https://x/v1?key=${PLAIN}&alt=json`,
    `https://x/v1?a=1&api_key=${PLAIN}`,
    `token=${PLAIN}`,
    `password=${PLAIN}`,
    `x-api-key: ${PLAIN}`,
    `{"apiKey":"${PLAIN}"}`,
  ])("masks the value of a key-like name in %s", (text) => {
    expect(redact(text)).not.toContain(PLAIN);
  });

  it.each([`Authorization: Basic ${PLAIN}`, `AUTHORIZATION: basic ${PLAIN}`, `authorization: bearer ${PLAIN}`])(
    "masks the credential in %s",
    (text) => {
      expect(redact(text)).not.toContain(PLAIN);
    },
  );

  it("masks an uppercase SK- key like the audit masker does", () => {
    const key = "SK-" + "ABCDEFGHIJKLMNOPQRST";

    expect(redact(key)).toBe("…QRST");
  });

  // Built at run time: literal key or bearer shapes would trip the TC-NFR-006 repo scan.
  it.each([`คีย์คือsk-${"abcdefghijklmnop"}Hunter2`, `โทเคนBearer ${"Hunter2"}Hunter2xyz9`])(
    "masks a key glued to Thai text in %s",
    (text) => {
      expect(redact(text)).not.toContain("Hunter2Hunter2");
    },
  );

  it("does not mask a word that only contains sk- in the middle", () => {
    expect(redact("task-assignment-overview failed")).toBe("task-assignment-overview failed");
  });

  it("masks a key inside an Error message and stack", () => {
    const out = redact(new Error(`boom ${XAI_KEY}`));
    expect(`${out.message}${out.stack}`).not.toContain(XAI_KEY);
  });

  it("redacts a 1 MB adversarial string in under 100 ms", () => {
    const inputs = [
      "Bearer " + " ".repeat(1_000_000),
      "key=".repeat(250_000),
      "a".repeat(1_000_000),
      "sk-".repeat(333_333),
    ];
    const started = cpuNow();

    for (const text of inputs) redact(text);

    expect((cpuNow() - started) / inputs.length).toBeLessThan(100);
  });

  it("redacts 1 MB strings aimed at the user:password, fullwidth and private key patterns in under 100 ms", () => {
    const keyHeader = `${"-".repeat(5)}begin ${"private"} key${"-".repeat(5)}`;
    const inputs = [
      "a:".repeat(500_000) + "@",
      '"a:'.repeat(333_333) + "@",
      "//x".repeat(333_333) + "@",
      "x\uFF1D".repeat(500_000),
      "pgpassword=" + " ".repeat(1_000_000),
      keyHeader.repeat(37_000),
    ];
    const started = cpuNow();

    for (const text of inputs) redact(text);

    expect((cpuNow() - started) / inputs.length).toBeLessThan(100);
  });

  it("redacts a 1 MB run of mysql -p options in under 100 ms", () => {
    const text = "mysql " + " -p".repeat(333_333);
    const started = cpuNow();

    redact(text);

    expect(cpuNow() - started).toBeLessThan(100);
  });

  it("redacts 1 MB of mysql -pVALUE options and dash-filled key bodies in under 100 ms", () => {
    const keyHeader = `${"-".repeat(5)}BEGIN ${"private"} key${"-".repeat(5)}`;
    const inputs = [
      "mysql " + " -pX -P1".repeat(125_000),
      keyHeader + "-----x".repeat(170_000),
      (keyHeader + "a-----END").repeat(50_000),
    ];
    const started = cpuNow();

    for (const text of inputs) redact(text);

    expect((cpuNow() - started) / inputs.length).toBeLessThan(100);
  });

  it("redacts 1 MB of JWT-like starts with no dot in under 100 ms", () => {
    const text = "eyJab-".repeat(175_000);
    const started = cpuNow();

    redact(text);

    expect(cpuNow() - started).toBeLessThan(100);
  });
});

describe("NFR-SEC-02_TC-NFR-007_redact_sensitive_names_and_odd_values", () => {
  it.each([
    { apiKey: [PLAIN] },
    { token: { value: PLAIN } },
    { key: PLAIN },
    { Cookie: `session=${PLAIN}` },
    { "set-cookie": [`sid=${PLAIN}`] },
    { API_KEY: PLAIN },
    { secret: { nested: [PLAIN] } },
  ])("masks the whole value under a sensitive name: %o", (value) => {
    expect(leaks(value, PLAIN)).toBe(false);
  });

  it("masks a number stored under a sensitive name", () => {
    expect(redact({ password: 12345678 })).toEqual({ password: "[redacted]" });
  });

  it("masks a key used as a property name", () => {
    expect(Object.keys(redact({ [OPENAI_KEY]: 1 }))).not.toContain(OPENAI_KEY);
  });

  it("masks keys in the extra properties of an Error and keeps them", () => {
    const err = Object.assign(new Error("401"), {
      status: 401,
      config: { headers: { Authorization: `Bearer ${PLAIN}` } },
    });
    const out = redact(err) as Error & { status?: number };
    expect([out.status, leaks(out, PLAIN)]).toEqual([401, false]);
  });

  it("keeps a Date as its ISO time", () => {
    expect(redact({ at: new Date("2026-10-05T09:42:13.482Z") })).toEqual({ at: "2026-10-05T09:42:13.482Z" });
  });

  it("keeps Map entries and masks the keys inside them", () => {
    expect(redact({ m: new Map([["a", OPENAI_KEY]]) })).toEqual({ m: { a: "…7890" } });
  });

  it("keeps Set values and masks the keys inside them", () => {
    expect(redact(new Set(["x", OPENAI_KEY]))).toEqual(["x", "…7890"]);
  });

  it("keeps a BigInt without throwing", () => {
    expect(redact({ n: 10n })).toEqual({ n: 10n });
  });

  it("masks a registered secret shorter than 8 characters", () => {
    registerSecret("pw7char");
    expect(redact("login pw7char end")).not.toContain("pw7char");
  });

  it("handles shared references in linear time", () => {
    let node: Record<string, unknown> = { v: OPENAI_KEY };
    for (let i = 0; i < 22; i++) node = { a: node, b: node };
    const started = cpuNow();

    redact(node);

    expect(cpuNow() - started).toBeLessThan(100);
  });

  it("stops at a depth cap instead of overflowing the stack", () => {
    let node: Record<string, unknown> = { v: 1 };
    for (let i = 0; i < 100_000; i++) node = { next: node };

    expect(() => JSON.stringify(redact(node))).not.toThrow();
  });
});

// The same vectors drive the Rust audit masker (src-tauri/src/policy/tests/regression.rs), so the two cannot drift.
const VECTORS: { input: string; secrets: string[]; keeps: string[] }[] = JSON.parse(
  readFileSync(new URL("./redact-vectors.json", import.meta.url), "utf8"),
);

describe("NFR-SEC-02_TC-NFR-007_redact_shared_vectors_with_the_audit_masker", () => {
  it.each(VECTORS)("masks $input", ({ input, secrets, keeps }) => {
    const out = redact(input);
    for (const secret of secrets) expect(out).not.toContain(secret);
    for (const kept of keeps) expect(out).toContain(kept);
  });
});
