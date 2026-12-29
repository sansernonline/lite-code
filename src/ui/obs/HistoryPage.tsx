import { TRACE_SAVED } from "../../core/obs/store";
import { PageHead } from "../shell/PageHead";
import { Empty, Loading, ReadError } from "../shell/PageState";
import { spendTotals } from "./totals";
import { fxNote, type MoneySetting } from "../chat/logic/currency";
import { appObs } from "./app-obs";
import { TERMS } from "./format";
import { RequestList } from "./RequestList";
import { useLoad, useReloadOn } from "./use-load";

// simple: the newest requests only; paging when someone needs the older ones on screen (export has them all).
const SHOWN = 200;
// The most one call returns (MAX_LISTED in obs.rs); the totals are added up from these.
const READ = 500;

type Props = { money: MoneySetting; unreadableAccount?: string; onGo: (page: string) => void };

export function HistoryPage({ money, unreadableAccount, onGo }: Props) {
  const { data: rows, isFailed, reload } = useLoad(() => appObs().requests(READ), "requests");
  useReloadOn(TRACE_SAVED, reload);
  return (
    <>
      <PageHead page="hist" sub="ย้อนดูได้ว่าเกิดอะไรขึ้น และจ่ายไปเท่าไหร่" onGo={onGo} />
      <div className="col">
        {!rows && !isFailed && <Loading />}
        {isFailed && (
          <ReadError
            title="อ่านประวัติไม่ได้"
            text="ประวัติเก็บแบบเขียนต่อท้ายและยังอยู่ครบ หน้านี้แค่อ่านไม่ได้ชั่วคราว ลองอีกครั้ง"
            onRetry={reload}
            onGo={onGo}
          />
        )}
        {rows?.length === 0 && (
          <Empty
            title="ยังไม่มีประวัติ"
            text="พอเริ่มสั่งงาน ทุกงานจะถูกบันทึกไว้ที่นี่ พร้อมค่าใช้จ่าย"
            action={{ label: "ไปที่แชต", onAct: () => onGo("home") }}
          />
        )}
        {rows && rows.length > 0 && (
          <>
            <div className="grid g3">
              {spendTotals(rows, rows.length < READ, money, Date.now()).map((total) => (
                <div key={total.label} className="card">
                  <p className="hint">{total.label}</p>
                  <p className="stat">{total.value}</p>
                  <p className="hint">{total.hint}</p>
                </div>
              ))}
            </div>
            <p className="sect">ย้อนดูงานที่ผ่านมา</p>
            <p className="hint">{TERMS}</p>
            <RequestList
              rows={rows.slice(0, SHOWN)}
              money={money}
              unreadableAccount={unreadableAccount}
              onRetry={reload}
            />
            {rows.length > SHOWN && <p className="hint">แสดง {SHOWN} รายการล่าสุด</p>}
            <p className="hint foot">บันทึกเขียนต่อท้ายเท่านั้น แก้ย้อนหลังไม่ได้ · ส่งออกได้ทั้งหมด</p>
            <p className="note" role="note">
              {fxNote(money)}
            </p>
          </>
        )}
      </div>
    </>
  );
}
