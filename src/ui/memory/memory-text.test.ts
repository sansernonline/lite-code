import { expect, it } from "vitest";
import { editedText, importedText, memoryFailure, noteText, usedText } from "./memory-text";

const NOW = Date.UTC(2026, 11, 30, 12);

it("FR-MEM-04_says_when_an_item_was_last_used", () => {
  expect(usedText(null, NOW)).toBe("ยังไม่ได้ใช้");
  expect(usedText(NOW - 5_000, NOW)).toBe("เมื่อครู่");
  expect(usedText(NOW - 5 * 60_000, NOW)).toBe("5 นาทีก่อน");
  expect(usedText(NOW - 3 * 3_600_000, NOW)).toBe("3 ชั่วโมงก่อน");
  expect(usedText(NOW - 48 * 3_600_000, NOW)).toContain("2569");
});

it("FR-MEM-04_TC-MEM-012_020_says_what_went_wrong_in_the_words_of_the_spec", () => {
  expect(memoryFailure("memory_unreadable")).toBe(
    "อ่านไฟล์ความจำนี้ไม่ได้ — ต้องเป็นไฟล์ข้อความที่ส่งออกจาก Lite Code",
  );
  expect(memoryFailure("memory_conflict")).toBe(
    "รายการนี้ถูกปรับปรุงพร้อมกัน — โหลดเวอร์ชันล่าสุดให้แล้ว ตรวจแล้วแก้ซ้ำอีกครั้ง",
  );
});

it("FR-MEM-04_says_what_came_in", () => {
  expect(importedText({ added: 2, skipped: 0 })).toBe("นำเข้าแล้ว 2 รายการ");
  expect(importedText({ added: 2, skipped: 1 })).toBe("นำเข้าแล้ว 2 รายการ · ข้าม 1 รายการที่มีอยู่แล้ว");
  expect(editedText({ changed: 0, refused: 0 })).toBe("");
  expect(editedText({ changed: 1, refused: 1 })).toContain("รับการแก้จากไฟล์แล้ว 1 รายการ · รับไม่ได้ 1 รายการ");
});

it("FR-BRAIN-03_FR-MEM-02_claims_that_mini_brain_writes_only_while_it_does", () => {
  const functions = { intent: true, rewrite: true, route: true, memory: true, risk: true, context: false };
  const said = (enabled: boolean, memory: boolean, chatEnabled: boolean | null = null) =>
    noteText({ enabled, functions: { ...functions, memory }, chatEnabled });

  expect(said(true, true).sub).toContain("Mini Brain เขียนให้อัตโนมัติ");
  expect(said(true, true, true).empty).toContain("Mini Brain จะจด");
  const MAIN = "เปิดสวิตช์ “เปิด Mini Brain ทั้งระบบ” ที่หน้า “Mini Brain”";
  const NOTES = "เปิดสวิตช์ “เขียนความจำ” ที่หน้า “Mini Brain” ใน “ตั้งค่าขั้นสูง”";
  const CHAT = "เลือก “เปิด” ที่แถว Mini Brain ในเมนู “ตัวเลือกเพิ่มเติม” ของแชตนี้";
  for (const [enabled, memory, chat, where, page] of [
    [true, false, null, NOTES, "brain"],
    [false, true, null, MAIN, "brain"],
    [
      false,
      false,
      null,
      "เปิดสวิตช์ “เปิด Mini Brain ทั้งระบบ” และ “เขียนความจำ” ที่หน้า “Mini Brain” ใน “ตั้งค่าขั้นสูง”",
      "brain",
    ],
    [true, true, false, CHAT, "home"],
    [true, false, false, `${NOTES} แล้ว${CHAT}`, "brain"],
  ] as const) {
    const { sub, empty, goTo } = said(enabled, memory, chat);
    expect(sub).toContain("ตอนนี้ Mini Brain ไม่ได้เขียนให้");
    expect(sub).toContain(`— ${where}`);
    expect(empty).toContain(where);
    expect(sub + empty).not.toMatch(/เขียนให้อัตโนมัติ|จะจด/);
    expect(goTo).toBe(page);
  }
  // Not read yet, or it could not be read.
  expect(noteText(undefined).sub + noteText(undefined).empty).not.toContain("Mini Brain");
});
