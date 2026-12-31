import { readFileSync } from "node:fs";
import { describe, expect, it, vi } from "vitest";
import { DEFAULT_FX_RATE, formatMoney, fxNote, parseFxRate } from "./currency";
import { messageStats, STREAM_DROPPED_NOTICE, type MessageUsage } from "./message-stats";
import { CONTEXT_MAY_BE_OFF } from "../../../core/context/ledger/ledger";
import { sendMeter, type MeterModel } from "./send-meter";

const usage: MessageUsage = {
  tokensIn: 1000,
  tokensOut: 1140,
  estimated: false,
  ttftMs: 410,
  totalMs: 10_000,
  costUsdMicros: 30_500,
};
const money = { currency: "THB", fxRate: DEFAULT_FX_RATE } as const;
const modelA: MeterModel = { name: "Model A", contextTokens: 400_000, inputUsdMicrosPerM: 3_000_000 };
const modelB: MeterModel = { name: "Model B", contextTokens: 400_000, inputUsdMicrosPerM: 250_000 };

describe("FR-UI-06_TC-UI-006_per_message_stats_match_provider", () => {
  it("shows model, tokens, speed, TTFT and cost exactly as the provider reported", () => {
    const stats = messageStats({ modelLabel: "Claude Sonnet 5", usage, status: "complete" }, money);

    expect(stats.text).toBe("Claude Sonnet 5 · 2,140 โทเค็น · 114 โทเค็น/วินาที · รอคำแรก (TTFT) 0.41 วิ · ≈ ฿1.10");
    expect(stats.isPartial).toBe(false);
  });
});

describe("FR-UI-09_TC-UI-009_meter_follows_draft_and_model", () => {
  it("raises tokens with the draft length and changes the cost estimate with the model", () => {
    const short = sendMeter({ draft: "a".repeat(400), usedTokens: 0, model: modelA });
    const long = sendMeter({ draft: "a".repeat(4000), usedTokens: 0, model: modelA });
    const cheaper = sendMeter({ draft: "a".repeat(4000), usedTokens: 0, model: modelB });

    expect(long.tokens).toBeGreaterThan(short.tokens);
    expect(cheaper.costUsdMicros).toBeLessThan(long.costUsdMicros);
    expect(long.contextPct).toBeCloseTo(((1000 + 0) / 400_000) * 100);
  });
});

describe("FR-UI-17_TC-UI-017_currency_default_thb_with_rate_and_estimate_word", () => {
  it("defaults to THB at 36, labels the rate and the word estimate, and USD shows the billed amount", () => {
    const thb = fxNote(money);
    const usd = fxNote({ currency: "USD", fxRate: 40 });

    expect(DEFAULT_FX_RATE).toBe(36);
    expect(thb).toContain("1 USD = 36 THB");
    expect(thb).toContain("ค่าประมาณ");
    expect(formatMoney(30_600, { currency: "USD", fxRate: 40 })).toBe("$0.031");
    expect(formatMoney(1_000_000, { currency: "THB", fxRate: 40 })).toBe("฿40.00");
    expect(usd).toContain("ยอดจริงคิดตามใบเรียกเก็บ");
  });
});

describe("FR-UI-17_TC-UI-018_fx_rate_manual_only_usd_stays", () => {
  it("rejects 0, -5, empty and letters, and changing the rate never touches the stored usd", () => {
    const rejected = ["0", "-5", "", "abc"].map(parseFxRate);
    const stored = { costUsdMicros: 30_500 };

    formatMoney(stored.costUsdMicros, { currency: "THB", fxRate: 99 });

    expect(rejected).toEqual([null, null, null, null]);
    expect(parseFxRate("40")).toBe(40);
    expect(stored.costUsdMicros).toBe(30_500);
  });

  it("re-converts the same usd at the new rate with no network request", () => {
    const fetchSpy = vi.fn();
    vi.stubGlobal("fetch", fetchSpy);
    try {
      expect(formatMoney(1_000_000, { currency: "THB", fxRate: 36 })).toBe("฿36.00");
      expect(formatMoney(1_000_000, { currency: "THB", fxRate: 40 })).toBe("฿40.00");
      expect(formatMoney(1_000_000, { currency: "USD", fxRate: 40 })).toBe("$1.00");
      expect(fetchSpy).not.toHaveBeenCalled();
    } finally {
      vi.unstubAllGlobals();
    }
    expect(readFileSync("src/ui/chat/logic/currency.ts", "utf8")).not.toMatch(/\bfetch\s*\(|XMLHttpRequest|^import /m);
  });

  it("rounds before choosing the number shape at the 10 and 100 boundaries", () => {
    expect(formatMoney(9_996_000, { currency: "USD", fxRate: 36 })).toBe("$10");
    expect(formatMoney(Math.round((99.996 / 36) * 1_000_000), { currency: "THB", fxRate: 36 })).toBe("฿100");
  });
});

describe("FR-UI-06_TC-UI-048_dropped_stream_keeps_partial_with_model_label", () => {
  it("keeps the model name and the stats received so far, marked partial, with the dropped notice", () => {
    const partial = { ...usage, tokensIn: 0, tokensOut: 50, estimated: true, ttftMs: 410, totalMs: 3000 };

    const stats = messageStats({ modelLabel: "Model A", usage: partial, status: "stream_dropped" }, money);

    expect(stats.isPartial).toBe(true);
    expect(stats.text).toContain("Model A");
    expect(stats.text).toContain("บางส่วน");
    expect(stats.notice).toBe(STREAM_DROPPED_NOTICE);
    expect(STREAM_DROPPED_NOTICE).toBe(
      "การเชื่อมต่อหลุดระหว่างรับคำตอบ — เก็บส่วนที่ได้แล้วไว้ให้ กด “ลองต่อ” หรือสลับเส้นทาง",
    );
  });
});

describe("FR-UI-09_TC-UI-052_context_mismatch_marks_estimate_and_warns_once", () => {
  it("marks the numbers as estimates, shows the warning, keeps send enabled, logs one warning", () => {
    const warn = vi.fn();

    const meter = sendMeter({
      draft: "a".repeat(500),
      usedTokens: 0,
      model: modelA,
      ledger: { sentTokens: 120, entriesTotal: 100 },
      warn,
    });

    expect(meter.isEstimate).toBe(true);
    expect(meter.warning).toBe(CONTEXT_MAY_BE_OFF);
    expect(meter.canSend).toBe(true);
    expect(warn).toHaveBeenCalledTimes(1);
  });
});

describe("FR-OBS-01_13b_the_speed_is_a_number_that_means_something", () => {
  const speed = (tokensOut: number, totalMs: number) => {
    const usage = { tokensIn: 1, tokensOut, totalMs, estimated: false, ttftMs: null, costUsdMicros: 0 };
    const stats = messageStats({ modelLabel: "m", status: "complete", usage }, { currency: "THB", fxRate: 36 });
    return stats.text.split(" · ").find((part) => part.includes("วินาที"));
  };

  it.each([
    [3, 7800, "0.4 โทเค็น/วินาที"],
    [25, 93000, "0.3 โทเค็น/วินาที"],
    [1140, 10000, "114 โทเค็น/วินาที"],
  ])("%i tokens in %i ms", (tokens, ms, shown) => {
    expect(speed(tokens, ms)).toBe(shown);
  });

  it.each([
    [0, 1000],
    [5, 0],
    [1, 100000],
  ])("leaves it out for %i tokens in %i ms", (tokens, ms) => {
    expect(speed(tokens, ms)).toBeUndefined();
  });
});
