/** The share of a question's reference facts that an answer holds. Code compares words; no model judges. */

/** Ways to write one fact; one of them is enough. */
export type Fact = readonly string[];

const THAI_ZERO = "๐".charCodeAt(0);

const THAI_UNIT = "(?:หนึ่ง|สอง|สาม|สี่|ห้า|หก|เจ็ด|แปด|เก้า)";
const THAI_NUMBER = `(?:${THAI_UNIT}|สิบ|เอ็ด|ยี่|ร้อย|พัน|หมื่น)`;
/** คนที่หนึ่งสองร้อย: two units in a row are two numbers. */
const BETWEEN_NUMBERS = new RegExp(`(?<=${THAI_UNIT})(?=${THAI_UNIT}|ยี่)`, "g");

const plain = (text: string) =>
  text
    .normalize("NFKC")
    .toLowerCase()
    .replace(/[๐-๙]/g, (digit) => String(digit.charCodeAt(0) - THAI_ZERO))
    .replace(/[\u200b-\u200d\u2060\ufeff*`]|\\(?=[_,.#])/g, "")
    .replaceAll("{,}", ",")
    .replace(/[\u2010-\u2015\u2212]/g, "-")
    .replace(BETWEEN_NUMBERS, " ")
    // 200,300,500 is a list: no fact is a number of six digits or more.
    .replace(/(?<![\d,])\d{1,2}(?:,\d{3})+(?!\d)/g, (number) => number.replaceAll(",", ""));

const starts = (text: string, kind: string) => new RegExp(`^${kind}`).test(text);
const ends = (text: string, kind: string) => new RegExp(`${kind}$`).test(text);
/** "Not 8443" is no 8443, unless the question is what may not be: one of its ways then starts with "not". */
const NOT = "(?<!(?:\\bnot|n['’]t|rather than|instead of|ไม่ใช่)\\s*(?:(?:port|the|a|on|at)\\s+|พอร์ต\\s*)?)";

function startOf(way: string) {
  if (starts(way, "\\d")) return "(?<!\\d)(?<!\\d[.:])";
  if (starts(way, "[a-z]")) return "(?<![a-z0-9])";
  return starts(way, THAI_NUMBER) ? `(?<!${THAI_NUMBER})` : "";
}
function endOf(way: string) {
  if (ends(way, "\\d")) {
    const zeros = /^\d+\.\d+$/.test(way) ? "0*" : /^\d+$/.test(way) ? "(?:\\.0+)?" : "";
    return `${zeros}(?!\\d|[.:]\\d)`;
  }
  if (ends(way, "[a-z]")) return "(?:e?s)?(?![a-z0-9])";
  return ends(way, THAI_NUMBER) ? `(?!${THAI_NUMBER})` : "";
}
/** 12 is not in 120, 12.5 or 12:30; "lint" is not in "splint". Thai puts no spaces between words. */
function patternOf(way: string, not: string) {
  const text = plain(way);
  const words = text.split(/[\s-]+/).map((word) => word.replace(/[\\^$.*+?()[\]{}|/]/g, "\\$&"));
  return new RegExp(not + startOf(text) + words.join("[\\s-]*") + endOf(text), "u");
}

// simple: an answer that says the fact counts, also when it says something wrong beside it.
export function scoreOf(answer: string, facts: readonly Fact[]) {
  const text = plain(answer);
  const isIn = (ways: Fact) => {
    const not = ways.some((way) => way.startsWith("not ")) ? "" : NOT;
    return ways.some((way) => patternOf(way, not).test(text));
  };
  const found = facts.filter(isIn);
  return found.length / facts.length;
}
