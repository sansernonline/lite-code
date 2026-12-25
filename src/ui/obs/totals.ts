import type { UsageRow } from "../../core/obs/store";
import { formatMoney, type MoneySetting } from "../chat/logic/currency";

export type Total = { label: string; value: string; hint: string };

/** `rows` are the newest first. A period that may reach past the oldest row is left out, never shown short. */
export function spendTotals(rows: UsageRow[], isComplete: boolean, money: MoneySetting, now: number): Total[] {
  const today = new Date(now).setHours(0, 0, 0, 0);
  const month = new Date(today).setDate(1);
  const periods = [
    { label: "ใช้ไปวันนี้", since: today },
    { label: "ใช้ไปเดือนนี้", since: month },
  ];
  return periods
    .filter(({ since }) => isComplete || rows[rows.length - 1].createdAt < since)
    .map(({ label, since }) => {
      const inPeriod = rows.filter((r) => r.createdAt >= since);
      const unknown = inPeriod.filter((r) => r.costUsdMicros === null).length;
      const spent = inPeriod.reduce((sum, r) => sum + (r.costUsdMicros ?? 0), 0);
      return {
        label,
        value: unknown && unknown === inPeriod.length ? "ไม่ทราบราคา" : formatMoney(spent, money),
        hint: unknown ? `ไม่นับ ${unknown} ครั้งที่ไม่ทราบราคา` : `${inPeriod.length} คำขอ`,
      };
    });
}
