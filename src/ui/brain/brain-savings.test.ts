import { describe, expect, it } from "vitest";
import type { BrainStats } from "../../core/brain/brain";
import { savingFigures } from "./brain-savings";

const money = { currency: "USD", fxRate: 36 } as const;
const figures = (stats: Partial<BrainStats>) =>
  savingFigures(
    { answeredCount: 50, selfAnsweredCount: 16, savedUsdMicros: 1_250_000, unknownSavingCount: 0, ...stats },
    money,
  );

describe("FR-BRAIN-15_share_and_saving", () => {
  it("TC-BRAIN-019_shows_the_share_the_counts_and_the_money", () => {
    const { share, saving } = figures({});

    expect([share.value, share.percent, saving.value]).toEqual(["32%", 32, "$1.25"]);
    expect(share.hint).toContain("16 จาก 50 ข้อความที่ได้คำตอบแล้ว");
    expect(saving.hint).not.toContain("ไม่นับ");
  });

  it("TC-BRAIN-037_is_zero_before_the_first_question", () => {
    const { share, saving } = figures({ answeredCount: 0, selfAnsweredCount: 0, savedUsdMicros: 0 });

    expect([share.value, share.percent, saving.value]).toEqual(["0%", 0, "$0.00"]);
  });

  it.each([
    [199, 200, ">99%"],
    [1, 300, "<1%"],
    [200, 200, "100%"],
    [1, 200, "<1%"],
    [1, 100, "1%"],
  ])("rounds %i of %i to %s, never to none or all", (selfAnsweredCount, answeredCount, text) => {
    expect(figures({ selfAnsweredCount, answeredCount }).share.value).toBe(text);
  });

  it("shows a saving too small for its currency as less than the least it shows", () => {
    const stats = { answeredCount: 1, selfAnsweredCount: 1, savedUsdMicros: 30, unknownSavingCount: 0 };
    const shown = (currency: "THB" | "USD") => savingFigures(stats, { currency, fxRate: 36 }).saving.value;

    expect([shown("THB"), shown("USD")]).toEqual(["<฿0.01", "<$0.001"]);
  });

  it("says what is in the total and what is not taken off", () => {
    const { share, saving } = figures({});

    expect(share.hint).toContain("สะสม รวมแชตที่นำเข้า");
    expect(saving.hint).toContain("ยอดสะสม");
    expect(saving.hint).toContain("ไม่ได้หักส่วนลดแคช");
  });

  it("says how many answers have no known price", () => {
    const { saving } = figures({ unknownSavingCount: 3 });

    expect(saving.value).toBe("$1.25");
    expect(saving.hint).toContain("ไม่นับ 3 ข้อความ");
  });

  it("shows no amount when no price is known", () => {
    const { saving } = figures({ savedUsdMicros: 0, unknownSavingCount: 16 });

    expect(saving.value).toBe("ไม่ทราบราคา");
    expect(saving.hint).toContain("ไม่นับ 16 ข้อความ");
  });
});
