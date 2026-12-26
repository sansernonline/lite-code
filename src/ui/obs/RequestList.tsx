import { useRef } from "react";
import type { UsageRow } from "../../core/obs/store";
import type { MoneySetting } from "../chat/logic/currency";
import { usageCells } from "./format";

type Props = {
  rows: UsageRow[];
  money: MoneySetting;
  /** Name of the account whose balance could not be read; the account reader gives it. */
  unreadableAccount?: string;
  onRetry: () => void;
};

// Shape, colour and word together, as in the mockup's result column.
const RESULT: Record<UsageRow["status"], { mark: string; color: string }> = {
  ok: { mark: "✓", color: "--c-ok-ink" },
  error: { mark: "✕", color: "--c-err-ink" },
  cancelled: { mark: "■", color: "--ink-2" },
};

const time = (ms: number) => new Date(ms).toLocaleString("th-TH", { dateStyle: "short", timeStyle: "short" });

export function RequestList({ rows, money, unreadableAccount, onRetry }: Props) {
  const listRef = useRef<HTMLDivElement>(null);
  return (
    <>
      {unreadableAccount && (
        <div className="note warm" role="alert">
          <p>
            {`อ่านยอดค่าใช้จ่ายไม่ได้ เพราะต่อบัญชี ${unreadableAccount} ไม่ติด — งานที่กำลังทำไม่กระทบ แค่ตัวเลขยังไม่อัปเดต ลองเชื่อมอีกครั้ง หรือดูจากหน้า “ประวัติงาน” แทน`}
          </p>
          <button type="button" className="btn sm" onClick={onRetry}>
            ลองอีกครั้ง
          </button>{" "}
          <button type="button" className="btn sm ghost" onClick={() => listRef.current?.focus()}>
            ดูจากหน้า “ประวัติงาน”
          </button>
        </div>
      )}
      <div className="tbl-scroll" ref={listRef} tabIndex={-1} aria-label="รายการคำขอ" role="region">
        <table>
          <thead>
            <tr>
              <th>เวลา</th>
              <th>โมเดล</th>
              <th>เส้นทาง</th>
              <th>โทเค็นเข้า / ออก</th>
              <th>ค่าใช้จ่าย</th>
              <th>TTFT</th>
              <th>เวลารวม</th>
              <th>ผล</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((row) => {
              const cells = usageCells(row, money);
              const result = RESULT[row.status];
              return (
                <tr key={row.id}>
                  <td className="mono mut">{time(row.createdAt)}</td>
                  <td>{row.modelLabel}</td>
                  <td>{row.routeLabel}</td>
                  <td className="nowrap">{cells.tokens}</td>
                  <td className="mono">{cells.cost}</td>
                  <td className="nowrap">{cells.ttft}</td>
                  <td className="nowrap">{cells.total}</td>
                  <td>
                    <span className="st" style={{ ["--st-c" as string]: `var(${result.color})` }}>
                      <span aria-hidden="true">{result.mark}</span>
                      {cells.status}
                    </span>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </>
  );
}
