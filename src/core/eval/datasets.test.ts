import { describe, expect, test } from "vitest";
import { tokensOfAll } from "../context/compaction/plan";
import { HISTORY_BUDGET } from "../context/select/select";
import { LEAST_CASES, loadDataset, messagesOf, type Suite } from "./datasets";
import { scoreOf } from "./score";

const SUITES: Suite[] = ["brain", "context"];

describe.each(SUITES)("FR-BRAIN-14_FR-CTX-19_the_%s_set", (suite) => {
  test("has_a_version_enough_cases_and_no_id_twice", async () => {
    const { version, cases } = await loadDataset(suite);

    expect(version).toMatch(/^D-(AB|CTX) v\d+$/);
    // Some may fail, and the run still says something.
    expect(cases.length).toBeGreaterThanOrEqual(LEAST_CASES[suite] + 5);
    expect(new Set(cases.map((c) => c.id)).size).toBe(cases.length);
  });

  test("gives_no_point_for_repeating_the_question", async () => {
    const { cases } = await loadDataset(suite);

    expect(cases.filter((c) => scoreOf(c.question, c.facts) > 0).map((c) => c.id)).toEqual([]);
  });

  test("takes_every_way_of_writing_a_fact", async () => {
    const { cases } = await loadDataset(suite);
    const ways = cases.flatMap((c) => c.facts.flat());

    expect(ways.filter((way) => scoreOf(`- ${way}.`, [[way]]) !== 1)).toEqual([]);
  });

  test("mixes_thai_and_english", async () => {
    const { cases } = await loadDataset(suite);
    const thai = cases.filter((c) => /[ก-๙]/.test(c.question)).length;

    expect(Math.min(thai, cases.length - thai)).toBeGreaterThan(cases.length / 4);
  });
});

test("FR-CTX-19_every_chat_is_too_long_to_go_whole_and_says_each_fact_once", async () => {
  const { cases } = await loadDataset("context");

  for (const c of cases) {
    expect(tokensOfAll(messagesOf(c)), c.id).toBeGreaterThan(HISTORY_BUDGET * 1.2);
    for (const fact of c.facts) {
      expect(
        c.before.filter((turn) => scoreOf(turn.join("\n"), [fact]) > 0),
        c.id,
      ).toHaveLength(1);
    }
  }
});

const RIGHT: [Suite, string, string][] = [
  ["brain", "ab-11", "สำรองทุก 6 ชม. เก็บ 14 วัน"],
  ["brain", "ab-15", "แผน ก แพงกว่า 1,080.00 บาทต่อปี"],
  ["brain", "ab-26", "The condition should be i < 5; the last pass prints undefined."],
  ["brain", "ab-45", "200,300,500 บาท"],
  ["brain", "ab-49", "ต้องใช้สามห้อง"],
  ["brain", "ab-26", "It should loop 5 times, not 6 times."],
  ["brain", "ab-26", "Five times, not six."],
  ["brain", "ab-26", "It runs 6 times over an array of 5."],
  ["brain", "ab-45", "คนที่หนึ่งสองร้อย คนที่สองสามร้อย คนที่สามห้าร้อย"],
  ["brain", "ab-53", "2.250 ลิตร"],
  ["context", "ctx-03", "ส่งมอบ 17/11"],
  ["context", "ctx-11", "นกฮูก อยู่ชั้นที่เก้า"],
  ["context", "ctx-21", "Not fax any more, but email."],
  ["context", "ctx-26", "Not on Thursdays, because the invoices go out that day."],
  ["context", "ctx-27", "Anything but green and not red."],
  ["context", "ctx-10", "It tries seven times with a 90-second wait."],
];
test.each(RIGHT)("FR-BRAIN-14_%s_%s_takes_%s", async (suite, id, answer) => {
  const { cases } = await loadDataset(suite);

  expect(scoreOf(answer, cases.find((c) => c.id === id)!.facts)).toBe(1);
});

const WRONG: [Suite, string, string][] = [
  ["brain", "ab-15", "แผน ก ถูกกว่าแผน ข"],
  ["brain", "ab-16", "Parser Otter is faster than Heron, by 40 ms."],
  ["brain", "ab-19", "เหลืออีกยี่สิบเจ็ดข้อ"],
  ["brain", "ab-21", "หน่วยดาวช้าที่สุด ใช้ 12 นาที หน่วยเมฆ 21 นาที"],
  ["brain", "ab-22", "Friday broke the rule with 29 files, not 47."],
  ["brain", "ab-25", "เลือกแบบซื้อขาด จ่าย 5,000 บาท ไม่ใช่เช่าเดือนละ 650"],
  ["brain", "ab-26", "Nothing: it is not off by one and not out of bounds."],
  ["context", "ctx-13", "ยังไม่มีข้อมูลว่ารุ่นแรกรองรับภาษาไทยหรือไม่"],
  ["context", "ctx-18", "I do not have that; Redis is an in-memory store."],
  ["context", "ctx-21", "ไม่พบข้อมูลเรื่องแบบฟอร์มสมัครออนไลน์ในแชตนี้"],
];
test.each(WRONG)("FR-BRAIN-14_%s_%s_gives_nothing_for_%s", async (suite, id, answer) => {
  const { cases } = await loadDataset(suite);

  expect(scoreOf(answer, cases.find((c) => c.id === id)!.facts)).toBe(0);
});
