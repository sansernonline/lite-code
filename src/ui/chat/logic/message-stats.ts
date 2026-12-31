import type { BrainAnswer } from "../../../core/chat/history";
import { amountText, formatMoney, type MoneySetting } from "./currency";

export type MessageUsage = {
  tokensIn: number;
  tokensOut: number;
  estimated: boolean;
  /** `null`: nothing arrived. */
  ttftMs: number | null;
  totalMs: number;
  /** `null`: the price is unknown. */
  costUsdMicros: number | null;
};
export type MessageStatus = "complete" | "stream_dropped" | "stopped" | "failed" | "streaming";
export type StatsMessage = {
  modelLabel: string;
  usage?: MessageUsage;
  brainAnswer?: BrainAnswer;
  status: MessageStatus;
  notice?: string;
};

export const STREAM_DROPPED_NOTICE =
  "การเชื่อมต่อหลุดระหว่างรับคำตอบ — เก็บส่วนที่ได้แล้วไว้ให้ กด “ลองต่อ” หรือสลับเส้นทาง";

const number = (n: number) => n.toLocaleString("en-US");

export function messageStats(message: StatsMessage, money: MoneySetting) {
  const isPartial = message.status === "stream_dropped" || message.status === "stopped";
  const parts = [message.modelLabel];
  if (message.usage) parts.push(...usageParts(message.usage, money));
  if (message.brainAnswer) parts.push(...brainParts(message.brainAnswer, money));
  if (isPartial) parts.push("บางส่วน");
  const dropped = message.status === "stream_dropped" ? STREAM_DROPPED_NOTICE : undefined;
  return { text: parts.join(" · "), isPartial, notice: message.notice ?? dropped };
}

const brainParts = ({ tokens, totalMs, confidence }: BrainAnswer, money: MoneySetting) => [
  ...(tokens === null ? [] : [`${number(tokens)} โทเค็น`]),
  `${number(totalMs)} ms`,
  formatMoney(0, money),
  `ความมั่นใจ ${confidence.toFixed(2)}`,
];

function usageParts(usage: MessageUsage, money: MoneySetting): string[] {
  const speed = usage.totalMs > 0 ? usage.tokensOut / (usage.totalMs / 1000) : 0;
  const shownSpeed = speed < 10 ? speed.toFixed(1) : number(Math.round(speed));
  const mark = usage.estimated ? "≈ " : "";
  const cost = usage.costUsdMicros;
  return [
    `${mark}${number(usage.tokensIn + usage.tokensOut)} โทเค็น`,
    ...(shownSpeed === "0.0" ? [] : [`${shownSpeed} โทเค็น/วินาที`]),
    ...(usage.ttftMs === null ? [] : [`รอคำแรก (TTFT) ${(usage.ttftMs / 1000).toFixed(2)} วิ`]),
    cost === null ? "ไม่ทราบราคา" : `≈ ${amountText(cost, money)}`,
  ];
}
