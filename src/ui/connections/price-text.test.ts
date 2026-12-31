import { describe, expect, it } from "vitest";
import type { MoneySetting } from "../chat/logic/currency";
import { parsePrice, priceField, priceText } from "./price-text";

const baht: MoneySetting = { currency: "THB", fxRate: 36 };
const dollars: MoneySetting = { currency: "USD", fxRate: 36 };

describe("FR-MDL-03_a_price_typed_in_the_shown_currency", () => {
  it.each([
    ["54", baht, 1_500_000],
    [" 0.5 ", baht, 13_889],
    ["1.5", dollars, 1_500_000],
    ["0", baht, 0],
  ])("keeps %s as micro US dollars", (text, money, micros) => {
    expect(parsePrice(text, money)).toBe(micros);
  });

  it.each(["", "-1", "1,500", "สิบ", "10001"])("refuses %s", (text) => {
    expect(parsePrice(text, dollars)).toBeNull();
  });

  it.each([
    ["100", baht],
    ["0.5", baht],
    ["0.01875", dollars],
    ["0.0001", baht],
  ])("shows %s again as it was typed", (text, money) => {
    expect(priceField(parsePrice(text, money)!, money)).toBe(text);
  });
});

describe("FR-MDL-03_a_stored_price_is_shown_exactly", () => {
  it.each([
    [12_500_000, dollars, "12.5"],
    [2, baht, "0.000072"],
    [1_500_001, baht, "54.000036"],
  ])("%i micro US dollars", (micros, money, text) => {
    expect(priceField(micros, money)).toBe(text);
  });
});

describe("FR-MDL-03_the_words_beside_a_model", () => {
  const price = { inMicros: 1_500_000, outMicros: 7_500_000 };
  const free = { inMicros: 0, outMicros: 0 };

  it.each([
    [{ price, source: "provider" as const }, "เข้า ฿54 · ออก ฿270 · จากผู้ให้บริการ"],
    [
      { price: { ...price, dearerFromTokens: 272_000 }, source: "provider" as const },
      "เข้า ฿54 · ออก ฿270 · จากผู้ให้บริการ · ส่งตั้งแต่ 272,000 โทเค็นขึ้นไปแพงกว่านี้",
    ],
    [{ price, source: "user" as const }, "เข้า ฿54 · ออก ฿270 · คุณใส่เอง"],
    [{ price: { inMicros: 0, outMicros: 1 }, source: "user" as const }, "เข้า ฿0 · ออก ฿0.000036 · คุณใส่เอง"],
    [{ price: free, source: "provider" as const }, "ฟรี · จากผู้ให้บริการ"],
    [{ price: free, source: "on_device" as const }, "ฟรี · รันในเครื่องนี้"],
    [{ price: null, source: "unknown" as const }, "ไม่ทราบราคา"],
    [{ price: null, source: "varies" as const }, "ราคาไม่คงที่"],
    [
      { price: { inMicros: 40_000_000, outMicros: 200_000_000 }, source: "user" as const },
      "เข้า ฿1,440 · ออก ฿7,200 · คุณใส่เอง",
    ],
    [{ price: { inMicros: 1_500_001, outMicros: 13_889 }, source: "user" as const }, "เข้า ฿54 · ออก ฿0.5 · คุณใส่เอง"],
  ])("tell the price and where it came from", (known, words) => {
    expect(priceText(known, baht)).toBe(words);
  });

  it("keep every decimal of a dollar price, with its thousands grouped", () => {
    const known = { price: { inMicros: 1_234_567_891, outMicros: 1 }, source: "user" as const };

    expect(priceText(known, dollars)).toBe("เข้า $1,234.567891 · ออก $0.000001 · คุณใส่เอง");
  });

  it("are not rounded in dollars", () => {
    const known = { price: { inMicros: 12_500_000, outMicros: 75_000_000 }, source: "user" as const };

    expect(priceText(known, dollars)).toBe("เข้า $12.5 · ออก $75 · คุณใส่เอง");
  });
});
