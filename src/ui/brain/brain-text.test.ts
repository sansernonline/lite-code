import { expect, it } from "vitest";
import { riskText } from "./brain-text";

it("FR-BRAIN-03_16_says_whether_commands_are_looked_at_as_the_switches_are", () => {
  const functions = { intent: true, rewrite: true, route: true, memory: true, risk: true };
  const said = (enabled: boolean, risk: boolean) => riskText({ enabled, functions: { ...functions, risk } });

  expect(said(true, true)).toMatch(/^Mini Brain ช่วยประเมินคำสั่งที่จะรันด้วย/);
  for (const text of [said(false, true), said(true, false)]) {
    expect(text).toMatch(/^ตอนนี้ Mini Brain ไม่ได้ช่วยประเมินคำสั่ง/);
    expect(text).toContain("ยังทำงานเหมือนเดิม");
  }
  expect(said(false, true)).toContain("เปิดสวิตช์ “เปิด Mini Brain ทั้งระบบ” ที่หน้า “Mini Brain”");
  expect(riskText(undefined)).toMatch(/^เมื่อเปิด “ประเมินความเสี่ยง \(แนะนำเท่านั้น\)” ไว้/);
});
