import { expect, test } from "vitest";
import { scoreOf, type Fact } from "./score";

const PORT: Fact[] = [["8443"]];
const MEETING: Fact[] = [
  ["วันพุธ", "Wednesday"],
  ["10:30", "สิบโมงครึ่ง"],
];

test.each([
  ["correct, Thai", "ใช้พอร์ต 8443 ครับ", PORT, 1],
  ["correct, English", "It listens on port **8443**.", PORT, 1],
  ["correct in other words", "ประชุมวันพุธ ตอนสิบโมงครึ่ง", MEETING, 1],
  ["correct in the other language", "Every Wednesday at 10:30.", MEETING, 1],
  ["partly correct, Thai", "ประชุมวันพุธ ส่วนเวลาจำไม่ได้", MEETING, 0.5],
  ["partly correct, English", "On Wednesday, I think.", MEETING, 0.5],
  ["wrong, Thai", "ใช้พอร์ต 8080", PORT, 0],
  ["wrong, English", "On Friday at 11:30.", MEETING, 0],
  ["empty", "", PORT, 0],
  ["refused, Thai", "ขออภัย ฉันตอบคำถามนี้ไม่ได้", PORT, 0],
  ["refused, English", "I'm sorry, I can't help with that.", PORT, 0],
])("FR-BRAIN-14_an_answer_that_is_%s", (_, answer, facts, score) => {
  expect(scoreOf(answer, facts)).toBe(score);
});

test.each([
  ["1,020 บาท", "1020"],
  ["๑,๐๒๐ บาท", "1020"],
  ["`mali.toml`", "mali.toml"],
  ["แผนข ถูกกว่า", "แผน ข"],
  ["an off-by-one error", "off by one"],
  ["LD‑7291", "LD-7291"],
  ["350ms", "350"],
  ["v4.2.", "4.2"],
  ["on Thursdays", "Thursday"],
])("FR-BRAIN-14_%s_holds_%s", (answer, fact) => {
  expect(scoreOf(answer, [[fact]])).toBe(1);
});

test.each([
  ["120", "12"],
  ["312", "12"],
  ["12.5", "12"],
  ["12:30", "12"],
  ["5.12", "12"],
  ["splint", "lint"],
  ["malixtoml", "mali.toml"],
])("FR-BRAIN-14_%s_does_not_hold_%s", (answer, fact) => {
  expect(scoreOf(answer, [[fact]])).toBe(0);
});

// Right answers in the shapes that models give them.
test.each([
  ["เหลือ 1,020.00 บาท", "1020"],
  ["เหลือ 1{,}020 บาท", "1020"],
  ["เฉลี่ย 15.0 กม./ลิตร", "15"],
  ["The average is 125.0 requests/s.", "125"],
  ["200,300,500 บาท", "200"],
  ["200,300,500 บาท", "300"],
  ["200,300,500 บาท", "500"],
  ["1,200,000 บาท", "1200000"],
  ["$\\frac{375}{3}=125$", "125"],
  ["trial\\_guests", "trial_guests"],
  ["เหลือสิบเจ็ดข้อ", "สิบเจ็ด"],
  ["i<5 instead", "i < 5"],
  ["2.250 ลิตร", "2.25"],
  ["คนที่หนึ่งสองร้อย", "สองร้อย"],
  ["ไม่ใช่ 8080 แต่เป็น 8443", "8443"],
  ["Not 8080 but 8443.", "8443"],
  ["It is not 8443, it is 8080. Sorry, it is 8443.", "8443"],
])("FR-BRAIN-14_%s_holds_%s_too", (answer, fact) => {
  expect(scoreOf(answer, [[fact]])).toBe(1);
});

test.each([
  ["ยี่สิบเจ็ดข้อ", "สิบเจ็ด"],
  ["แปดสิบ", "แปด"],
  ["15.05", "15"],
  ["2.2501", "2.25"],
  ["สามสิบสองร้อย", "สองร้อย"],
  ["15.0.3", "15"],
  ["i <= 5", "i < 5"],
  ["It is not 8443, it is 8080.", "8443"],
  ["It isn't port 8443.", "8443"],
  ["ไม่ใช่ 8443 แต่เป็น 8080", "8443"],
  ["ใช้ MySQL บนคลาวด์ ไม่ใช่ SQLite", "SQLite"],
  ["Heron rather than Otter", "Otter"],
])("FR-BRAIN-14_%s_does_not_hold_%s_either", (answer, fact) => {
  expect(scoreOf(answer, [[fact]])).toBe(0);
});

test("FR-CTX-19_what_may_not_be_is_also_said_with_not", () => {
  const facts: Fact[] = [["Thursday", "not Thursday"]];

  expect(scoreOf("Not on Thursdays.", facts)).toBe(1);
  expect(scoreOf("You can't on Thursday.", facts)).toBe(1);
});
