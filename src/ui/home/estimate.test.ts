import { describe, expect, it } from "vitest";
import type { ChatRoute } from "../../core/chat/turn";
import type { UsageRow } from "../../core/obs/store";
import { estimate, timeText } from "./estimate";

const route = {
  modelLabel: "llama3",
  connection: { name: "Ollama" },
  dataRoute: "third_party",
  priceInMicros: 1_000_000,
  priceOutMicros: 2_000_000,
} as ChatRoute;

const row = (turnId: string | null, totalMs: number, patch: Partial<UsageRow> = {}): UsageRow => ({
  id: `${turnId}-${totalMs}`,
  conversationId: "c",
  turnId,
  routeId: "r",
  routeLabel: "Ollama",
  modelLabel: "llama3",
  tokensIn: 1000,
  tokensOut: 500,
  estimated: false,
  costUsdMicros: 0,
  ttftMs: 1,
  totalMs,
  status: "ok",
  createdAt: 0,
  ...patch,
});
// One request, two requests (a tool was used), and one long one.
const rows = [row("t1", 2000), row("t2", 3000), row("t2", 7000), row("t3", 60_000, { tokensIn: 9000 })];

describe("FR-EASE-04_TC-EASE-004_the_estimate_comes_from_this_machines_history", () => {
  it("takes the middle turn of the model for the balanced style, a turn's requests added up", () => {
    expect(estimate(rows, route, "balanced")).toEqual({ timeMs: 10_000, costUsdMicros: 4000, turns: 3 });
  });

  it("counts only turns answered in one request for the fast style", () => {
    expect(estimate(rows, route, "fast")).toEqual({ timeMs: 2000, costUsdMicros: 2000, turns: 2 });
  });

  it("takes a longer turn than usual for the detailed style", () => {
    expect(estimate(rows, route, "deep")).toEqual({ timeMs: 60_000, costUsdMicros: 10_000, turns: 3 });
  });

  it("leaves out other models, other accounts, failed turns and requests of no turn", () => {
    const others = [
      row("x1", 1, { modelLabel: "qwen" }),
      row("x2", 1, { routeLabel: "yolo1" }),
      row("x3", 1),
      row("x3", 1, { status: "error" }),
      row(null, 1),
    ];

    expect(estimate(others, route, "balanced")).toEqual({ timeMs: null, costUsdMicros: null, turns: 0 });
  });

  it("leaves out a turn whose tokens or time were not recorded", () => {
    const partly = [...rows, row("n1", 1, { tokensIn: null }), row("n2", 1, { tokensOut: null })];
    const untimed = row("n3", 1, { totalMs: null });

    expect(estimate([...partly, untimed], route, "balanced")).toEqual(estimate(rows, route, "balanced"));
  });

  it("knows no cost without a price, but still a time", () => {
    const unpriced = { ...route, priceOutMicros: null };

    expect(estimate(rows, unpriced, "balanced")).toEqual({ timeMs: 10_000, costUsdMicros: null, turns: 3 });
  });

  it("knows a model of this machine costs nothing even before it was used", () => {
    const local = { ...route, dataRoute: "on_device", priceInMicros: 0, priceOutMicros: 0 } as ChatRoute;

    expect(estimate([], local, "local")).toEqual({ timeMs: null, costUsdMicros: 0, turns: 0 });
  });

  it("writes a time in seconds, then in minutes", () => {
    expect([timeText(5), timeText(42_000), timeText(150_000)]).toEqual(["1 วินาที", "42 วินาที", "3 นาที"]);
  });
});
