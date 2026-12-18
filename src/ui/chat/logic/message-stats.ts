import { formatMoney, type MoneySetting } from "./currency";

export type MessageUsage = {
  tokensIn: number;
  tokensOut: number;
  estimated: boolean;
  ttftMs: number;
  totalMs: number;
  costUsdMicros: number;
};
export type MessageStatus = "complete" | "stream_dropped";
export type StatsMessage = { modelLabel: string; usage?: MessageUsage; status: MessageStatus };

export const STREAM_DROPPED_NOTICE =
  "การเชื่อมต่อหลุดระหว่างรับคำตอบ — เก็บส่วนที่ได้แล้วไว้ให้ กด “ลองต่อ” หรือสลับเส้นทาง";

const number = (n: number) => n.toLocaleString("en-US");

export function messageStats(message: StatsMessage, money: MoneySetting) {
  const isPartial = message.status === "stream_dropped";
  const parts = [message.modelLabel];
  if (message.usage) parts.push(...usageParts(message.usage, money));
  if (isPartial) parts.push("บางส่วน");
  return { text: parts.join(" · "), isPartial, notice: isPartial ? STREAM_DROPPED_NOTICE : undefined };
}

function usageParts(usage: MessageUsage, money: MoneySetting): string[] {
  const speed = usage.totalMs > 0 ? Math.round(usage.tokensOut / (usage.totalMs / 1000)) : 0;
  const mark = usage.estimated ? "≈ " : "";
  return [
    `${mark}${number(usage.tokensIn + usage.tokensOut)} โทเค็น`,
    `${number(speed)} โทเค็น/วินาที`,
    `TTFT ${(usage.ttftMs / 1000).toFixed(2)} วิ`,
    `≈ ${formatMoney(usage.costUsdMicros, money)}`,
  ];
}
