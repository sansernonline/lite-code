import { TRACE_SAVED } from "../../core/obs/store";
import type { MoneySetting } from "../chat/logic/currency";
import { appObs } from "./app-obs";
import { RequestList } from "./RequestList";
import { useLoad, useReloadOn } from "./use-load";

// simple: the newest requests only; paging when someone needs the older ones on screen (export has them all).
const SHOWN = 200;

type Props = { money: MoneySetting; unreadableAccount?: string; onGo: (page: string) => void };

export function HistoryPage({ money, unreadableAccount, onGo }: Props) {
  const { data: rows, isFailed, reload } = useLoad(() => appObs().requests(SHOWN), "requests");
  useReloadOn(TRACE_SAVED, reload);
  return (
    <div className="col">
      <h2 className="pgtitle">ประวัติ</h2>
      <p className="crumb">ย้อนดูได้ว่าเกิดอะไรขึ้น และจ่ายไปเท่าไหร่</p>
      {isFailed && (
        <div className="note warm" role="alert">
          <p>อ่านประวัติไม่ได้ — ประวัติเก็บแบบเขียนต่อท้ายและยังอยู่ครบ หน้านี้แค่อ่านไม่ได้ชั่วคราว</p>
          <button type="button" className="btn sm" onClick={reload}>
            ลองอีกครั้ง
          </button>
        </div>
      )}
      {rows?.length === 0 && (
        <div className="card">
          <b>ยังไม่มีประวัติ</b>
          <p className="hint">พอเริ่มสั่งงาน ทุกงานจะถูกบันทึกไว้ที่นี่ พร้อมค่าใช้จ่าย</p>
          <button type="button" className="btn" onClick={() => onGo("home")}>
            ไปที่แชต
          </button>
        </div>
      )}
      {rows && rows.length > 0 && (
        <>
          <RequestList rows={rows} money={money} unreadableAccount={unreadableAccount} onRetry={reload} />
          {rows.length === SHOWN && <p className="hint">แสดง {SHOWN} รายการล่าสุด</p>}
        </>
      )}
    </div>
  );
}
