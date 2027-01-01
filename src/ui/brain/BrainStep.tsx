/** The Mini Brain step of one turn's trace (FR-BRAIN-10). A turn that was off or raw has none. */
import type { BrainDecision, BrainFunctions, BrainNotRun } from "../../core/brain/brain";
import { useLoad } from "../obs/use-load";
import {
  contextLines,
  intentText,
  modelText,
  NOT_RUNNING,
  NOT_WAITED,
  REASONS,
  SENT_HERE,
  SKIPPED,
  wasSentHere,
} from "./brain-text";

const NOT_RUN: Record<BrainNotRun, string> = {
  skill: "Skill ที่จับคู่",
};

function intentLines({ reason, intent }: BrainDecision) {
  if (reason === "cancelled") return [REASONS.cancelled];
  return reason ? [SKIPPED, `สาเหตุ: ${REASONS[reason]}`] : [intentText(intent ?? "other")];
}

const TO_MODEL = "ส่งให้โมเดลที่เลือกไว้";

const CHOICES: Record<BrainDecision["rewriteResult"], string> = {
  none: "ยังไม่ได้เลือก",
  accepted: "ส่งข้อความที่ปรับให้แล้ว",
  edited: "คุณแก้ก่อนส่ง",
  rejected: "คุณเลือกใช้ต้นฉบับ",
};

function rewriteLines(d: BrainDecision) {
  if (d.rewriteMs === null) return ["ไม่ได้ปรับ"];
  const took = `${d.rewriteMs.toLocaleString("en-US")} มิลลิวินาที`;
  if (d.rewriteReason === "cancelled") return [REASONS.cancelled];
  if (d.rewriteReason) return [SKIPPED, `สาเหตุ: ${REASONS[d.rewriteReason]}`, took];
  if (!d.rewrittenText) return ["ข้อความชัดพอแล้ว จึงไม่ได้ปรับ", took];
  return [d.editedText ?? d.rewrittenText, CHOICES[d.rewriteResult], took];
}

const sure = (n: number | null) => (n ?? 0).toFixed(2);
function routeLines(d: BrainDecision) {
  if (d.routeMs === null) return [TO_MODEL];
  const took = `${d.routeMs.toLocaleString("en-US")} มิลลิวินาที`;
  if (d.isAnsweredHere) return [`ตอบเองในเครื่อง — ไม่เรียกโมเดลใหญ่ (ความมั่นใจ ${sure(d.routeConfidence)})`, took];
  if (d.routeReason === "cancelled") return [REASONS.cancelled];
  if (d.routeReason) return [TO_MODEL, `สาเหตุ: ${REASONS[d.routeReason]}`, took];
  // Sure enough, yet the core found that the note speaks of something else.
  if ((d.routeConfidence ?? 0) >= (d.routeMin ?? 1))
    return [`${TO_MODEL} เพราะความจำที่ใกล้ที่สุดไม่ได้พูดถึงสิ่งที่ถามครบ`, took];
  return [`${TO_MODEL} เพราะไม่พบคำตอบในความจำที่มั่นใจถึงเกณฑ์ ${sure(d.routeMin)}`, took];
}

function facts(d: BrainDecision): [string, string[]][] {
  const where = wasSentHere(d) ? [SENT_HERE] : [];
  const { intent, rewrite, route, context } = d.promptVersions;
  const wasOn = (name: keyof BrainFunctions) => name in d.promptVersions;
  const notSent = d.reason === "too_slow" ? NOT_WAITED : "ไม่ได้ส่งให้โมเดล";
  const lines: [string, string[], (keyof BrainFunctions)?][] = [
    ["โมเดล", [modelText(d), ...where]],
    ["เจตนา", intentLines(d)],
    ["เวลาที่ใช้", [`${d.durationMs.toLocaleString("en-US")} มิลลิวินาที`]],
    ["ข้อความที่ปรับ", rewriteLines(d), "rewrite"],
    ["เส้นทาง", routeLines(d), "route"],
    ["ช่วงเก่าที่เพิ่มกลับ", contextLines(d), "context"],
    ["รุ่นของคำสั่ง", [intent ?? notSent, rewrite ?? "", route ?? "", context ?? ""].filter(Boolean)],
    // Judged for each command, not once a turn.
    ["ระดับความเสี่ยง", ["ประเมินทีละคำสั่งที่จะรัน ไม่ใช่ทีละข้อความ"], "risk"],
  ];
  return [
    ...lines.filter(([, , name]) => !name || wasOn(name)).map(([term, values]): [string, string[]] => [term, values]),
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
