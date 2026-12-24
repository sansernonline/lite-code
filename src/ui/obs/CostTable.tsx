import type { ModelCost } from "../../core/obs/store";
import { formatMoney, type MoneySetting } from "../chat/logic/currency";

const sum = (models: ModelCost[], of: (m: ModelCost) => number) => models.reduce((total, m) => total + of(m), 0);

/** A conversation's total as shown: an unknown cost is never ฿0.00. `undefined` is still loading. */
export function costSummary(models: ModelCost[] | undefined, money: MoneySetting): { text: string; hint?: string } {
  if (!models) return { text: "—" };
  const unknown = sum(models, (m) => m.unknownCost);
  if (unknown && unknown === sum(models, (m) => m.requests)) return { text: "ไม่ทราบราคา" };
  const text = formatMoney(
    sum(models, (m) => m.costUsdMicros),
    money,
  );
  return unknown ? { text, hint: `ไม่นับ ${unknown} ครั้งที่ไม่ทราบราคา` } : { text };
}

/** Mockup round 23 "ค่าใช้จ่ายของแชตนี้" (FR-OBS-07). */
export function CostTable({ models, money }: { models: ModelCost[]; money: MoneySetting }) {
  const total = costSummary(models, money);
  return (
    <>
      <div className="tbl-scroll">
        <table>
          <thead>
            <tr>
              <th>โมเดล</th>
              <th>เรียก</th>
              <th>ค่าใช้จ่าย</th>
            </tr>
          </thead>
          <tbody>
            {models.map((m) => (
              <tr key={m.modelLabel}>
                <td>{m.modelLabel}</td>
                <td>{m.requests} ครั้ง</td>
                <td>{m.unknownCost === m.requests ? "ไม่ทราบราคา" : formatMoney(m.costUsdMicros, money)}</td>
              </tr>
            ))}
            <tr>
              <td>
                <b>รวม</b>
              </td>
              <td />
              <td>
                <b>{total.text}</b>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
      {total.hint && <p className="hint">{total.hint}</p>}
    </>
  );
}
