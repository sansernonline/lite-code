export type Currency = "THB" | "USD";
export type MoneySetting = { currency: Currency; fxRate: number };

export const DEFAULT_FX_RATE = 36;
const MICROS = 1_000_000;

// The rate is typed by the user only; nothing here ever fetches one (CON-06).
export function parseFxRate(input: string): number | null {
  const rate = input.trim() === "" ? NaN : Number(input);
  return rate > 0 && Number.isFinite(rate) ? rate : null;
}

// Number shapes follow mockup round 23 (fxFmt); stored cost is always USD micros.
export function formatMoney(usdMicros: number, { currency, fxRate }: MoneySetting): string {
  const usd = usdMicros / MICROS;
  return currency === "USD" ? "$" + usdText(usd) : "฿" + thbText(usd * fxRate);
}

/** As `formatMoney`, but an amount too small to show is never shown as nothing. */
export function amountText(usdMicros: number, money: MoneySetting) {
  const text = formatMoney(usdMicros, money);
  const isTiny = usdMicros > 0 && Number(text.slice(1)) === 0;
  if (!isTiny) return text;
  return money.currency === "USD" ? "<$0.001" : "<฿0.01";
}

// Round first, then pick the shape, so 9.996 shows as "10" and not "10.00".
const round = (n: number, digits: number) => Number(n.toFixed(digits));
const whole = (n: number) => Math.round(n).toLocaleString("en-US");

function usdText(usd: number): string {
  if (usd > 0 && round(usd, 3) < 0.1) return usd.toFixed(3);
  return round(usd, 2) < 10 ? usd.toFixed(2) : whole(usd);
}

function thbText(thb: number): string {
  return round(thb, 2) < 100 ? thb.toFixed(2) : whole(thb);
}

export function fxNote({ currency, fxRate }: MoneySetting): string {
  const rate = `1 USD = ${fxRate} THB`;
  if (currency === "USD") {
    return `แสดงเป็นดอลลาร์ (USD) · อัตราแปลง ${rate} ใช้แสดงผลอย่างเดียว · ยอดจริงคิดตามใบเรียกเก็บของผู้ให้บริการ`;
  }
  return `แสดงเป็นบาท (THB) · ค่าประมาณ แปลงที่อัตรา ${rate} ที่คุณกรอกเอง · ยอดจริงคิดตามใบเรียกเก็บของผู้ให้บริการ`;
}
