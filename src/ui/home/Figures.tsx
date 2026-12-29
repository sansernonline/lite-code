/** What to expect of the job: time, money and what will be asked (D182). */
import { useEffect, useState } from "react";
import { tauriObs, type UsageRow } from "../../core/obs/store";
import { appLog } from "../app-log";
import { liveCore } from "../app-source";
import { appChats } from "../chat/live/chat-store";
import { formatMoney, type MoneySetting } from "../chat/logic/currency";
import { useStore } from "../store";
import { estimate, timeText } from "./estimate";
import { askNote } from "./styles";
import type { Plan } from "./use-plan";

// As many requests as the estimates look back on.
const HISTORY_ROWS = 500;
// Also after turns that failed, are older than that, or took more than one request for the fast style.
const NO_PAST = "ยังไม่ทราบ — ยังไม่มีรอบที่ใช้ประมาณได้ในประวัติล่าสุด";

/** Read once for each visit of the page. */
function useHistory() {
  const [history, setHistory] = useState<{ load: "loading" | "ready" | "failed"; rows: UsageRow[] }>({
    load: "loading",
    rows: [],
  });
  const read = async () => {
    setHistory({ load: "loading", rows: [] });
    try {
      const rows = await tauriObs(liveCore()!.invoke).requests(HISTORY_ROWS);
      setHistory({ load: "ready", rows: rows ?? [] });
    } catch (error) {
      appLog.error("usage not read", { code: String(error) });
      setHistory({ load: "failed", rows: [] });
    }
  };
  useEffect(() => void read(), []);
  return { ...history, read };
}

/** The tools a new chat would have; `undefined` while they are read, `null` when they cannot be. */
function useNewChatTools() {
  const tools = appChats().tools;
  const list = useStore(tools.store).chats.new;
  const [load, setLoad] = useState<"loading" | "done" | "failed">("loading");
  useEffect(() => {
    tools.loadTools().then(
      () => setLoad("done"),
      (error) => {
        appLog.error("tools not read", { code: String(error) });
        setLoad("failed");
      },
    );
  }, []);
  if (load === "failed") return null;
  return list ?? (load === "done" ? null : undefined);
}

export function Figures({ plan, money }: { plan: Plan; money: MoneySetting }) {
  const history = useHistory();
  const tools = useNewChatTools();
  const { style, choice } = plan;
  if (history.load === "failed") {
    return (
      <div className="err" role="alert">
        <b>ประเมินแผนไม่สำเร็จ</b>
        <p>อ่านประวัติในเครื่องไม่ได้ จึงยังบอกเวลาและค่าใช้จ่ายที่คาดไม่ได้ — ยังเริ่มงานได้ หรือลองอ่านอีกครั้ง</p>
        <div className="row">
          <button type="button" className="btn sm" onClick={() => void history.read()}>
            ลองอ่านอีกครั้ง
          </button>
        </div>
      </div>
    );
  }
  if (history.load === "loading") {
    return (
      <div className="est" aria-busy="true">
        <div>กำลังอ่านข้อมูล…</div>
      </div>
    );
  }
  const figures = choice && estimate(history.rows, choice.route, style);
  const noModel = "ยังไม่ทราบ — ยังไม่ได้เลือกโมเดล";
  const time = () => {
    if (!figures) return noModel;
    if (figures.timeMs === null) return NO_PAST;
    return `≈ ${timeText(figures.timeMs)}`;
  };
  const cost = () => {
    if (!figures) return noModel;
    if (figures.costUsdMicros !== null) return `≈ ${formatMoney(figures.costUsdMicros, money)}`;
    const isPriced = choice.route.priceInMicros !== null && choice.route.priceOutMicros !== null;
    return isPriced ? NO_PAST : "ยังไม่ทราบ — ไม่รู้ราคาของโมเดลนี้";
  };
  return (
    <div className="est">
      <div>
        เวลาที่คาด<b>{time()}</b>
      </div>
      <div>
        ค่าใช้จ่ายที่คาด<b>{cost()}</b>
      </div>
      <div>
        จะขออนุญาตกี่ครั้ง<b className="say">{askNote(style, tools)}</b>
      </div>
      {!!figures?.turns && (
        <p className="hint">ประมาณจาก {figures.turns} รอบที่โมเดลนี้เคยตอบในเครื่องนี้ เวลาและยอดจริงอาจต่างจากนี้</p>
      )}
    </div>
  );
}
