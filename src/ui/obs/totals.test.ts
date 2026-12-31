import { describe, expect, it } from "vitest";
import type { UsageRow } from "../../core/obs/store";
import { spendTotals } from "./totals";

const money = { currency: "USD", fxRate: 36 } as const;
const NOW = new Date(2026, 11, 25, 12).getTime();
const row = (day: number, costUsdMicros: number | null) =>
  ({ createdAt: new Date(2026, 11, day, 9).getTime(), costUsdMicros }) as UsageRow;

describe("FR-OBS-07_history_totals_of_today_and_this_month", () => {
  it("adds up the requests of each period and counts unknown prices apart", () => {
    const totals = spendTotals([row(25, 2_000_000), row(25, null), row(3, 1_000_000)], true, money, NOW);

    expect(totals.map((t) => [t.value, t.hint])).toEqual([
      ["$2.00", "ไม่นับ 1 ครั้งที่ไม่ทราบราคา"],
      ["$3.00", "ไม่นับ 1 ครั้งที่ไม่ทราบราคา"],
    ]);
  });

  it("shows a tiny total as more than nothing", () => {
    const totals = spendTotals([row(25, 100)], true, money, NOW);

    expect(totals.map((t) => t.value)).toEqual(["<$0.001", "<$0.001"]);
  });

  it("leaves out a period that a cut list cannot cover", () => {
    const totals = spendTotals([row(25, 1_000_000), row(24, 1_000_000)], false, money, NOW);

    expect(totals.map((t) => t.label)).toEqual(["ใช้ไปวันนี้"]);
  });
});
