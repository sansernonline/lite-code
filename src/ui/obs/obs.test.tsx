import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import type { UsageRow } from "../../core/obs/store";
import { costSummary, CostTable } from "./CostTable";
import { RequestList } from "./RequestList";

const money = { currency: "THB", fxRate: 36 } as const;
const row = (i: number): UsageRow => ({
  id: `u${i}`,
  conversationId: "c1",
  turnId: null,
  routeId: "r",
  routeLabel: "yolo1",
  modelLabel: `Model ${i}`,
  tokensIn: 1000 + i,
  tokensOut: 500 + i,
  estimated: false,
  costUsdMicros: 30_000,
  ttftMs: 410,
  totalMs: 2500,
  status: "ok",
  createdAt: 0,
});
const nothing = () => {};

describe("FR-OBS-01_TC-OBS-018_account_cannot_be_read_but_the_app_records_are_complete", () => {
  const html = renderToStaticMarkup(
    <RequestList rows={[1, 2, 3, 4, 5].map(row)} money={money} unreadableAccount="yolo1" onRetry={nothing} />,
  );

  it("shows the message and both buttons", () => {
    expect(html).toContain(
      "อ่านยอดค่าใช้จ่ายไม่ได้ เพราะต่อบัญชี yolo1 ไม่ติด — งานที่กำลังทำไม่กระทบ แค่ตัวเลขยังไม่อัปเดต ลองเชื่อมอีกครั้ง หรือดูจากหน้า “ประวัติงาน” แทน",
    );
    expect(html).toContain("ลองอีกครั้ง</button>");
    expect(html).toContain("ดูจากหน้า “ประวัติงาน”</button>");
  });

  it("still lists all 5 requests with model, tokens, cost, TTFT and total time", () => {
    for (let i = 1; i <= 5; i++) {
      expect(html).toContain(`Model ${i}`);
      expect(html).toContain(`${(1000 + i).toLocaleString("en-US")} / ${500 + i}`);
    }
    for (const cell of ["฿1.08", "0.41 วิ", "2.50 วิ"]) expect(html.split(cell)).toHaveLength(6);
  });

  it("never shows an unknown cost as zero", () => {
    const unknown = renderToStaticMarkup(
      <RequestList rows={[{ ...row(1), costUsdMicros: null }]} money={money} onRetry={nothing} />,
    );

    expect(unknown).toContain("ไม่ทราบราคา");
    expect(unknown).not.toContain("฿0.00");
  });

  it.each([
    [100, "&lt;฿0.01"],
    [0, "฿0.00"],
  ])("shows a cost of %i micro US dollars as %s", (costUsdMicros, text) => {
    const html = renderToStaticMarkup(
      <RequestList rows={[{ ...row(1), costUsdMicros }]} money={money} onRetry={nothing} />,
    );

    expect(html).toContain(text);
  });
});

const cost = (modelLabel: string, requests: number, costUsdMicros: number, unknownCost = 0) => ({
  modelLabel,
  requests,
  costUsdMicros,
  unknownCost,
});

describe("FR-OBS-07_an_unknown_cost_is_never_shown_as_zero", () => {
  it.each([
    ["still loading", undefined, { text: "—" }],
    ["no request", [], { text: "฿0.00" }],
    ["too small to show", [cost("A", 1, 100)], { text: "<฿0.01" }],
    ["all unknown", [cost("A", 2, 0, 2)], { text: "ไม่ทราบราคา" }],
    [
      "partly unknown",
      [cost("A", 2, 36_111, 1), cost("B", 1, 0, 1)],
      { text: "฿1.30", hint: "ไม่นับ 2 ครั้งที่ไม่ทราบราคา" },
    ],
  ])("%s", (_name, models, expected) => {
    expect(costSummary(models, money)).toEqual(expected);
  });

  it("shows a tiny cost of one model as more than nothing", () => {
    const html = renderToStaticMarkup(<CostTable models={[cost("A", 1, 100)]} money={money} />);

    expect(html).not.toContain("฿0.00");
  });

  it("uses the same words in the table's total", () => {
    const allUnknown = renderToStaticMarkup(<CostTable models={[cost("A", 1, 0, 1)]} money={money} />);
    const partly = renderToStaticMarkup(<CostTable models={[cost("A", 2, 36_111, 1)]} money={money} />);

    expect(allUnknown).not.toContain("฿0.00");
    expect(allUnknown).toContain("<b>ไม่ทราบราคา</b>");
    expect(partly).toContain("<b>฿1.30</b>");
    expect(partly).toContain("ไม่นับ 1 ครั้งที่ไม่ทราบราคา");
  });
});
