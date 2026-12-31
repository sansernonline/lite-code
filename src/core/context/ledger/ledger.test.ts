import { describe, expect, it } from "vitest";
import type { CanonicalMessage } from "../../schema/content";
import { CONTEXT_MAY_BE_OFF, contextUse, partsOf, scaledTo } from "./ledger";

const message = (id: string, blocks: CanonicalMessage["blocks"], role: CanonicalMessage["role"] = "user") =>
  ({ id, role, origin: role === "user" ? "user" : "model", blocks }) as CanonicalMessage;
const text = (value: string) => ({ type: "text" as const, text: value });
const sum = (parts: { tokens: number }[]) => parts.reduce((n, p) => n + p.tokens, 0);

const parts = partsOf(
  {
    system: "ไม่อ่าน",
    params: {},
    tools: ["a", "b", "c"].map((name) => ({ name, description: "x".repeat(400), inputSchema: {} })),
    messages: [
      message("1", [text("q".repeat(400))]),
      message("2", [{ type: "reasoning", text: "r".repeat(200) }, text("a".repeat(400))], "assistant"),
      message("3", [{ type: "image", mime: "image/png", blobId: "b1" }, text("q")]),
    ],
  },
  { preset: "p".repeat(100), memory: { text: "m".repeat(80), itemCount: 2 } },
);
const of = (category: string) => parts.find((p) => p.category === category);

describe("FR-CTX-02_TC-CTX-002_the_ledger_has_every_kind_of_context", () => {
  it("counts each kind apart, with how many things it holds", () => {
    expect(of("system_preset")).toMatchObject({ tokens: 25, itemCount: 1 });
    expect(of("memory_items")).toMatchObject({ tokens: 20, itemCount: 2 });
    expect(of("tool_schemas")).toMatchObject({ itemCount: 3 });
    expect(of("attachments")).toMatchObject({ itemCount: 1 });
    expect(of("reasoning_trace")).toMatchObject({ tokens: 50, itemCount: 1 });
    expect(of("history")).toMatchObject({ itemCount: 3 });
  });

  it.each([1, 7, 100, 999, 200_001])("adds up to exactly the %i tokens the provider counted", (total) => {
    const scaled = scaledTo(parts, total);

    expect(sum(scaled)).toBe(total);
    expect(scaled.every((p) => Number.isInteger(p.tokens) && p.tokens >= 0)).toBe(true);
    expect(scaled.map((p) => p.category)).toEqual(parts.map((p) => p.category));
  });

  it("keeps the shares when it is scaled", () => {
    const scaled = scaledTo(parts, sum(parts) * 2);

    scaled.forEach((p, i) => expect(Math.abs(p.tokens - parts[i].tokens * 2)).toBeLessThanOrEqual(1));
  });
});

const request = (tokensIn: number | null, estimated = false) => ({ tokensIn, estimated, modelLabel: "M" });
const trace = (tokens: number, requests: ReturnType<typeof request>[]) => ({
  destinations: ["host"],
  context: [{ category: "history" as const, tokens, itemCount: 1 }],
  requests,
});

describe("FR-CTX-02_TC-CTX-030_the_ledger_of_an_empty_chat", () => {
  it("shows 0 for history, attachments and skills before anything is sent", () => {
    const use = contextUse([]);

    expect(use.isSent).toBe(false);
    expect(use.total).toBe(0);
    for (const category of ["history", "attachments", "skill_instructions"])
      expect(use.rows).toContainEqual({ category, tokens: 0, itemCount: 0 });
    expect(use.warning).toBeUndefined();
  });

  it("differs by 0 from what was sent after the first message", () => {
    const use = contextUse([trace(321, [request(321)])]);

    expect(use).toMatchObject({ isSent: true, total: 321, isEstimated: false, warning: undefined });
  });
});

describe("FR-CTX-18_TC-CTX-049_the_ledger_does_not_match_what_was_sent", () => {
  it("says the figures may be off, and still shows them", () => {
    const use = contextUse([trace(300, [request(321)])]);

    expect(use.warning).toBe(CONTEXT_MAY_BE_OFF);
    expect(use.total).toBe(300);
  });

  it("marks what the provider did not count as an estimate", () => {
    expect(contextUse([trace(321, [request(321, true)])])).toMatchObject({
      isEstimated: true,
      warning: CONTEXT_MAY_BE_OFF,
    });
  });

  it("passes over a round that sent nothing, and compares with the last request of a round", () => {
    const unsent = { ...trace(5, []), destinations: [] };

    const notSummedUp = { ...trace(150_000, [request(149_000)]), errorCode: "compaction_failed" };

    expect(contextUse([notSummedUp, unsent, trace(90, [request(40), request(90)])])).toMatchObject({
      total: 90,
      warning: undefined,
    });
  });
});
