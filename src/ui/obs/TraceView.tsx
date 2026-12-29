import { useState } from "react";
import { tauriBrain } from "../../core/brain/brain";
import { COMPACTION_FAILED } from "../../core/obs/turn";
import type { TurnTrace } from "../../core/obs/store";
import type { LedgerCategory } from "../../core/schema/context-item";
import { BrainStep } from "../brain/BrainStep";
import { liveCore } from "../app-source";
import type { MoneySetting } from "../chat/logic/currency";
import { TERMS, usageCells } from "./format";

const CATEGORY: Record<LedgerCategory, string> = {
  system_preset: "คำสั่งระบบ / ชุดตั้งค่า",
  long_term_memory: "ความจำระยะยาว",
  memory_items: "รายการความจำ",
  skill_instructions: "ทักษะ (skill) ที่โหลด",
  tool_schemas: "คำอธิบายเครื่องมือ (schema)",
  attachments: "ไฟล์แนบ",
  reasoning_trace: "ร่องรอยเหตุผล",
  history: "ประวัติแชต",
};
const MASK = { api_key: "กุญแจ", email: "อีเมล", thai_national_id: "เลขบัตร", other: "อื่น ๆ" };

function facts(trace: TurnTrace, money: MoneySetting): [string, string[]][] {
  const masked = trace.masking.reduce((sum, m) => sum + m.count, 0);
  const kinds = trace.masking.map((m) => `${MASK[m.kind]} ${m.count}`).join(" · ");
  return [
    ["กฎเส้นทาง", [trace.routingRule ?? "ไม่ได้บันทึก"]],
    ["องค์ประกอบบริบท", trace.context.map((c) => `${CATEGORY[c.category]} ${c.tokens.toLocaleString("en-US")} โทเค็น`)],
    ["ปกปิดก่อนส่ง", [masked ? `${masked} รายการ (${kinds})` : "0 รายการ"]],
    ["ปลายทางที่เรียก", trace.destinations.length ? trace.destinations : ["0 รายการ"]],
    [
      "สถิติผลลัพธ์",
      trace.requests.map((r) => {
        const c = usageCells(r, money);
        return `${r.modelLabel} · ${c.tokens} โทเค็น · TTFT ${c.ttft} · รวม ${c.total} · ${c.cost} · ${c.status}`;
      }),
    ],
  ];
}

export function TraceView({ traces, money }: { traces: TurnTrace[]; money: MoneySetting }) {
  const [turnId, setTurnId] = useState("");
  const trace = traces.find((t) => t.turnId === turnId) ?? traces[0];
  const core = liveCore();
  if (!trace) return <p className="hint">ยังไม่มีร่องรอย — ส่งข้อความก่อน</p>;
  return (
    <>
      {traces.length > 1 && (
        <select className="inp" aria-label="ข้อความ" value={trace.turnId} onChange={(e) => setTurnId(e.target.value)}>
          {traces.map((t, i) => (
            <option key={t.turnId} value={t.turnId}>
              ข้อความที่ {traces.length - i}
            </option>
          ))}
        </select>
      )}
      {trace.errorCode === "compaction_failed" && (
        <p className="note warm" role="alert">
          {COMPACTION_FAILED}
        </p>
      )}
      {core && <BrainStep key={trace.turnId} turnId={trace.turnId} decision={tauriBrain(core.invoke).decision} />}
      <dl className="kv">
        {facts(trace, money).map(([term, values]) => (
          <div key={term}>
            <dt>{term}</dt>
            {values.map((value, i) => (
              <dd key={i}>{value}</dd>
            ))}
          </div>
        ))}
      </dl>
      <p className="hint">{TERMS}</p>
    </>
  );
}
