import type { BrainStats } from "../../core/brain/brain";
import type { useLoad } from "../obs/use-load";
import { useMoneySetting } from "../settings/money-setting";
import { PartlyRead } from "../shell/PageState";
import { savingFigures } from "./brain-savings";

/** Mockup round 23, the third figure of the page "Mini Brain" (FR-BRAIN-15). */
export function BrainSavings({ stats }: { stats: ReturnType<typeof useLoad<BrainStats>> }) {
  const [money] = useMoneySetting();
  if (stats.isFailed) return <PartlyRead what="สัดส่วนที่ตอบเองและยอดประหยัด" onRetry={stats.reload} />;
  if (!stats.data) return null;
  const { share, saving } = savingFigures(stats.data, money);
  return (
    <div className="grid brainsavings">
      <div className="card">
        <p className="hint">ตอบเองโดยไม่เรียกโมเดลใหญ่</p>
        <p className="stat">{share.value}</p>
        <p className="hint">{share.hint}</p>
        <div className="meter">
          <i style={{ width: `${share.percent}%` }} />
        </div>
      </div>
      <div className="card">
        <p className="hint">ประหยัดได้โดยประมาณ</p>
        <p className="stat">{saving.value}</p>
        <p className="hint">{saving.hint}</p>
      </div>
    </div>
  );
}
