import { latestSent } from "../../core/context/ledger/ledger";
import { TRACE_SAVED, type ModelCost } from "../../core/obs/store";
import type { MoneySetting } from "../chat/logic/currency";
import { liveCore } from "../app-source";
import { ToolSwitches } from "../tools/ToolSwitches";
import { appObs } from "./app-obs";
import { CostTable } from "./CostTable";
import { CompactNow } from "./CompactNow";
import { ContextFold } from "./ContextFold";
import { SentAndCut } from "./SentAndCut";
import { TraceView } from "./TraceView";
import { useLoad, useReloadOn } from "./use-load";

type Props = {
  chatId: string;
  money: MoneySetting;
  models?: ModelCost[];
  isFailed?: boolean;
  onGo: (page: string) => void;
};

/** The "รายละเอียด" view of the overview panel (mockup round 23). */
export function ChatDetail({ chatId, money, models, isFailed, onGo }: Props) {
  const traces = useLoad(() => appObs().traces(chatId), chatId);
  useReloadOn(TRACE_SAVED, traces.reload);
  const latest = latestSent(traces.data ?? []);
  return (
    <>
      <details className="fold">
        <summary>บริบทที่ใช้อยู่</summary>
        {traces.isFailed && <p className="hint">อ่านบัญชีบริบทไม่ได้</p>}
        {traces.data && <ContextFold traces={traces.data} />}
        {liveCore() && <CompactNow key={chatId} chatId={chatId} />}
        {liveCore() && latest && <SentAndCut key={`items-${chatId}`} chatId={chatId} turnId={latest.turnId} />}
      </details>
      {liveCore() && <ToolSwitches chatId={chatId} onGo={onGo} />}
      <details className="fold">
        <summary>ค่าใช้จ่ายแชต</summary>
        {isFailed && <p className="hint">อ่านค่าใช้จ่ายไม่ได้</p>}
        {models && <CostTable models={models} money={money} />}
        <button type="button" className="btn sm ghost" onClick={() => onGo("hist")}>
          ดูจากหน้า “ประวัติงาน”
        </button>
      </details>
      <details className="fold">
        <summary>ร่องรอยของข้อความนี้</summary>
        {traces.isFailed && <p className="hint">อ่านร่องรอยไม่ได้</p>}
        {traces.data && <TraceView traces={traces.data} money={money} />}
      </details>
    </>
  );
}
