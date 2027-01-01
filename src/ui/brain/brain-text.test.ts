import { expect, it } from "vitest";
import type { BrainDecision } from "../../core/brain/brain";
import { contextLines, riskText } from "./brain-text";

it("FR-BRAIN-03_16_says_whether_commands_are_looked_at_as_the_switches_are", () => {
  const functions = { intent: true, rewrite: true, route: true, memory: true, risk: true, context: false };
  const said = (enabled: boolean, risk: boolean) => riskText({ enabled, functions: { ...functions, risk } });

  expect(said(true, true)).toMatch(/^Mini Brain ช่วยประเมินคำสั่งที่จะรันด้วย/);
  for (const text of [said(false, true), said(true, false)]) {
    expect(text).toMatch(/^ตอนนี้ Mini Brain ไม่ได้ช่วยประเมินคำสั่ง/);
    expect(text).toContain("ยังทำงานเหมือนเดิม");
  }
  expect(said(false, true)).toContain("เปิดสวิตช์ “เปิด Mini Brain ทั้งระบบ” ที่หน้า “Mini Brain”");
  expect(riskText(undefined)).toMatch(/^เมื่อเปิด “ประเมินความเสี่ยง \(แนะนำเท่านั้น\)” ไว้/);
});

it("FR-BRAIN-08_10_the_trace_says_why_the_older_turns_were_not_asked_about", () => {
  const said = (contextReason: string | null, contextMs: number | null) =>
    contextLines({ contextReason, contextMs, contextCount: null } as BrainDecision);

  expect(said(null, null)).toEqual(["ไม่ได้ถาม Mini Brain ในรอบนี้"]);
  const paused = said("paused", 0);
  expect(paused.join(" ")).toContain("ตอบไม่ทันสองครั้งติดกัน จึงหยุดถามไว้ก่อน");
  expect(paused.join(" ")).not.toContain("มิลลิวินาที");
  const off = said("switched_off", 300);
  expect(off).toEqual(["ส่งตามที่ระบบเลือก", "สาเหตุ: คุณปิดสวิตช์ระหว่างที่ถาม จึงไม่ใช้คำตอบ", "300 มิลลิวินาที"]);
});
