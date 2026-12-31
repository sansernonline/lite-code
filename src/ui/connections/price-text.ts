import { priceMicros, type priceOf, type PriceSource } from "../../core/providers/connections/price";
import type { MoneySetting } from "../chat/logic/currency";

const SOURCE_TEXT: Record<PriceSource, string> = {
  on_device: "รันในเครื่องนี้",
  user: "คุณใส่เอง",
  provider: "จากผู้ให้บริการ",
  varies: "ราคาไม่คงที่",
  unknown: "ไม่ทราบราคา",
};

/** Typed per million tokens in the shown currency; `null`: not a price. */
export const parsePrice = (text: string, { currency, fxRate }: MoneySetting) =>
  priceMicros(text.trim(), currency === "USD" ? 1 : 1 / fxRate);

/** A stored price in full. Baht has 4 decimals when they read back as the same price, so 100 is not 100.000008. */
export function priceField(micros: number, money: MoneySetting) {
  const usd = micros / 1_000_000;
  if (money.currency === "USD") return String(usd);
  const baht = usd * money.fxRate;
  const short = String(Number(baht.toFixed(4)));
  return parsePrice(short, money) === micros ? short : String(Number(baht.toFixed(8)));
}

/** To read, not to type: decimals that only the exchange rate made are cut, but never down to 0. */
function shownPrice(micros: number, money: MoneySetting) {
  const exact = Number(priceField(micros, money));
  const amount = money.currency === "THB" ? Number(exact.toFixed(4)) || exact : exact;
  const sign = money.currency === "USD" ? "$" : "฿";
  return sign + amount.toLocaleString("en-US", { maximumFractionDigits: 8 });
}

export function priceText({ price, source }: ReturnType<typeof priceOf>, money: MoneySetting) {
  if (!price) return SOURCE_TEXT[source];
  const { inMicros, outMicros, dearerFromTokens } = price;
  const isFree = inMicros === 0 && outMicros === 0;
  const amount = isFree ? "ฟรี" : `เข้า ${shownPrice(inMicros, money)} · ออก ${shownPrice(outMicros, money)}`;
  const more = dearerFromTokens
    ? ` · ส่งตั้งแต่ ${dearerFromTokens.toLocaleString("en-US")} โทเค็นขึ้นไปแพงกว่านี้`
    : "";
  return `${amount} · ${SOURCE_TEXT[source]}${more}`;
}
