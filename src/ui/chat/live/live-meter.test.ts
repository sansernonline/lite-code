import { describe, expect, it } from "vitest";
import type { ChatRoute } from "../../../core/chat/turn";
import { charsOf, liveMeter } from "./live-meter";

const route = { priceInMicros: 1_000_000 } as ChatRoute;

describe("FR-UI-09_TC-UI-009_estimate_before_sending_in_the_app", () => {
  it("prices the earlier messages with the draft, and counts the draft alone", () => {
    const meter = liveMeter({ draft: "a".repeat(400), historyChars: 4000, route });

    expect(meter.tokens).toBe(100);
    expect(meter.costUsdMicros).toBe(1100);
  });

  it("says a share of the window only for an empty new chat, where it is zero", () => {
    expect(liveMeter({ draft: "", historyChars: null, route }).contextPct).toBe(0);
    expect(liveMeter({ draft: "a", historyChars: null, route }).contextPct).toBeNull();
    expect(liveMeter({ draft: "", historyChars: 0, route }).contextPct).toBeNull();
  });

  it("does not make up a price", () => {
    expect(liveMeter({ draft: "a", historyChars: null }).costUsdMicros).toBeNull();
  });

  it("counts the calls and results sent along as the ledger does, and files apart", () => {
    const words = { id: "a", role: "assistant", origin: "model" } as const;
    const chars = charsOf([
      { ...words, blocks: [{ type: "text", text: "12345" }] },
      { ...words, blocks: [{ type: "tool_use", callId: "c", name: "fs_read", args: { path: "a".repeat(100) } }] },
      {
        ...words,
        role: "tool",
        blocks: [{ type: "tool_result", callId: "c", content: [{ type: "text", text: "b".repeat(400) }] }],
      },
    ]);

    expect(chars).toBeGreaterThan(505);
    expect(chars).toBeLessThan(700);
  });
});
