import { describe, expect, it } from "vitest";
import type { ChatRoute } from "../../../core/chat/turn";
import { liveMeter } from "./live-meter";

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
});
