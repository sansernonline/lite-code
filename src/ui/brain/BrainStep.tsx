/** The Mini Brain step of one turn's trace (FR-BRAIN-10). A turn that was off or raw has none. */
import type { BrainDecision, BrainNotRun } from "../../core/brain/brain";
import { useLoad } from "../obs/use-load";
import { intentText, modelText, NOT_RUNNING, NOT_WAITED, REASONS, SENT_HERE, SKIPPED, wasSentHere } from "./brain-text";

const NOT_RUN: Record<BrainNotRun, string> = {
  rewrite: "ข้อความที่ปรับ",
  route: "เส้นทาง",
  skill: "Skill ที่จับคู่",
  context: "บริบทที่ตัด",
  risk: "ระดับความเสี่ยง",
};

function intentLines({ reason, intent }: BrainDecision) {
  if (reason === "cancelled") return [REASONS.cancelled];
  return reason ? [SKIPPED, `สาเหตุ: ${REASONS[reason]}`] : [intentText(intent ?? "other")];
}

function facts(d: BrainDecision): [string, string[]][] {
  const where = wasSentHere(d) ? [SENT_HERE] : [];
  const notSent = d.reason === "too_slow" ? NOT_WAITED : "ไม่ได้ส่งให้โมเดล";
  return [
    ["โมเดล", [modelText(d), ...where]],
    ["เจตนา", intentLines(d)],
    ["เวลาที่ใช้", [`${d.durationMs.toLocaleString("en-US")} มิลลิวินาที`]],
    ["รุ่นของคำสั่ง", [d.promptVersions.intent ?? notSent]],
    ...d.notRun.map((name): [string, string[]] => [NOT_RUN[name], [NOT_RUNNING]]),
  ];
}

type Props = { turnId: string; decision: (turnId: string) => Promise<BrainDecision | null> };

export function BrainStep({ turnId, decision }: Props) {
  const { data, isFailed } = useLoad(() => decision(turnId), turnId);
  if (isFailed) return <p className="hint">อ่านขั้นตอนของ Mini Brain ไม่ได้</p>;
  if (!data) return null;
  return (
    <section aria-label="Mini Brain" className="brainstep">
      <b>Mini Brain</b>
      <dl className="kv">
        {facts(data).map(([term, values]) => (
          <div key={term}>
            <dt>{term}</dt>
            {values.map((value) => (
              <dd key={value}>{value}</dd>
            ))}
          </div>
        ))}
      </dl>
    </section>
  );
}
