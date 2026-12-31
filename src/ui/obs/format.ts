import type { UsageRow } from "../../core/obs/store";
import type { LedgerCategory } from "../../core/schema/context-item";
import { formatMoney, type MoneySetting } from "../chat/logic/currency";

const NONE = "—";
const number = (n: number | null) => (n === null ? NONE : n.toLocaleString("en-US"));
export const count = (n: number) => n.toLocaleString("en-US");
export const percent = (share: number) => `${Number((share * 100).toFixed(1))}%`;
const seconds = (ms: number | null) => (ms === null ? NONE : `${(ms / 1000).toFixed(2)} วิ`);

const STATUS: Record<UsageRow["status"], string> = { ok: "สำเร็จ", error: "ไม่สำเร็จ", cancelled: "หยุดกลางทาง" };

export function usageCells(row: UsageRow, money: MoneySetting) {
  const mark = row.estimated ? "≈ " : "";
  return {
    tokens: `${mark}${number(row.tokensIn)} / ${number(row.tokensOut)}`,
    cost: row.costUsdMicros === null ? "ไม่ทราบราคา" : mark + formatMoney(row.costUsdMicros, money),
    ttft: seconds(row.ttftMs),
    total: seconds(row.totalMs),
    status: STATUS[row.status],
  };
}

export const CATEGORY: Record<LedgerCategory, string> = {
  system_preset: "คำสั่งระบบ / ชุดตั้งค่า",
  long_term_memory: "ความจำระยะยาว",
  memory_items: "รายการความจำ",
  skill_instructions: "ทักษะ (skill) ที่โหลด",
  tool_schemas: "คำอธิบายเครื่องมือ (schema)",
  attachments: "ไฟล์แนบ",
  reasoning_trace: "ร่องรอยเหตุผล",
  history: "ประวัติแชต",
};

/** Shown where these words are, for people who do not know them (FR-EASE-09). */
export const TERMS = "TTFT = เวลาที่รอคำแรก · โทเค็น = หน่วยนับข้อความของโมเดล";
