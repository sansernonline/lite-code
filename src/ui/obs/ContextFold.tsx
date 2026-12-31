import { contextUse } from "../../core/context/ledger/ledger";
import type { TurnTrace } from "../../core/obs/store";
import type { LedgerCategory } from "../../core/schema/context-item";
import { sendEstimate } from "../chat/send-estimate";
import { useStore } from "../store";
import { CATEGORY } from "./format";

const SCHEMA_WARN_SHARE = 0.08;
const count = (n: number) => n.toLocaleString("en-US");
const percent = (share: number) => `${Number((share * 100).toFixed(1))}%`;

/** Mockup round 23 "บริบทที่ใช้อยู่": what the latest question took along, kind by kind (FR-CTX-02). */
export function ContextFold({ traces }: { traces: TurnTrace[] }) {
  const { model } = useStore(sendEstimate);
  const { rows, total, isSent, isEstimated, warning } = contextUse(traces);
  const shareOf = (tokens: number) => (total ? tokens / total : 0);
  const schemaShare = shareOf(rows.find((r) => r.category === "tool_schemas")!.tokens);
  const isSchemaHigh = schemaShare > SCHEMA_WARN_SHARE;
  const mark = isEstimated ? "≈ " : "";
  const used = model?.window ? total / model.window : null;
  const tag = (category: LedgerCategory) =>
    category === "tool_schemas" && isSchemaHigh && <span className="tag">เกิน 8%</span>;
  return (
    <>
      {used !== null && (
        <div className="meter" role="img" aria-label={`ใช้ ${percent(used)} ของบริบท`}>
          <i style={{ width: `${Math.min(used * 100, 100)}%` }} />
        </div>
      )}
      <p className="hint">
        {mark}
        {count(total)} {model?.window ? `จาก ${count(model.window)} โทเค็น` : "โทเค็น"}
        {model && ` · ${model.label}`}
        {model && !model.window && " · ไม่ทราบว่าโมเดลนี้รับได้เท่าไร"}
      </p>
      {warning && (
        <p className="note warm" role="status">
          {warning}
        </p>
      )}
      <div className="tbl-scroll">
        <table>
          <thead>
            <tr>
              <th>หมวด</th>
              <th>โทเค็น</th>
              <th>สัดส่วน</th>
            </tr>
          </thead>
          <tbody>
            {rows.map(({ category, tokens }) => (
              <tr key={category}>
                <td>
                  {CATEGORY[category]} {tag(category)}
                </td>
                <td>{count(tokens)}</td>
                <td>{percent(shareOf(tokens))}</td>
              </tr>
            ))}
            <tr>
              <td>
                <b>รวม</b>
              </td>
              <td>
                <b>{count(total)}</b>
              </td>
              <td>{total ? "100%" : "0%"}</td>
            </tr>
          </tbody>
        </table>
      </div>
      {isSchemaHigh && (
        <p className="hint">
          คำอธิบายเครื่องมือกิน {percent(schemaShare)} เกินเกณฑ์เตือน 8% — ปิดเครื่องมือที่ไม่ใช้ได้ที่
          “เครื่องมือของแชตนี้”
        </p>
      )}
      <p className="hint">
        {isSent
          ? "ส่งไปกับข้อความล่าสุด · ผู้ให้บริการนับเฉพาะยอดรวม สัดส่วนรายหมวดจึงเป็นค่าประมาณ"
          : "ยังไม่ได้ส่งข้อความ — เครื่องมือและความจำจะนับเมื่อส่ง"}
      </p>
    </>
  );
}
