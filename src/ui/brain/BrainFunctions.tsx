/** What Mini Brain does, and the switch of each one that runs (FR-BRAIN-03). */
import { useState } from "react";
import type { BrainChange, BrainConfig, BrainFunctions as Functions } from "../../core/brain/brain";
import { FUNCTION_NAMES, NOT_RUNNING } from "./brain-text";

type Row = { id?: keyof Functions; title: string; text: string };
const ROWS: Row[] = [
  {
    id: "intent",
    title: FUNCTION_NAMES.intent,
    text: `ข้อความนี้เป็นงานแบบไหน — ปิดข้อนี้แล้ว “${FUNCTION_NAMES.rewrite}” “${FUNCTION_NAMES.route}” และ “${FUNCTION_NAMES.context}” หยุดด้วย เพราะต้องใช้ผลจากข้อนี้`,
  },
  { id: "rewrite", title: FUNCTION_NAMES.rewrite, text: "เกลาและขยายคำถาม — แสดงส่วนต่างให้ดูก่อนส่งเสมอ" },
  { id: "route", title: FUNCTION_NAMES.route, text: "ตอบคำถามจากความจำเองเมื่อมั่นใจพอ ไม่งั้นส่งต่อโมเดลใหญ่" },
  { title: "จับคู่ทักษะ (skill)", text: "หาวิธีทำงานที่สอนไว้ซึ่งตรงกับข้อความนี้" },
  {
    id: "context",
    title: FUNCTION_NAMES.context,
    text: "เมื่อแชตยาวจนระบบตัดข้อความเก่าออก ช่วยดูว่าคำถามนี้ต้องใช้ช่วงไหนที่ถูกตัด แล้วส่งเพิ่มให้ ไม่เกิน 3 ช่วง — เพิ่มได้อย่างเดียว ไม่เอาข้อความที่ระบบเลือกแล้วออก และส่งข้อความยาวขึ้นจึงใช้โทเค็นมากขึ้น · ปิดไว้ตั้งแต่แรก เพราะยังไม่ได้วัดผลกับโมเดลจริง",
  },
  { title: "สรุปข้อความเข้าบริบท", text: "ย่อสิ่งที่คุยกันไว้" },
  {
    id: "memory",
    title: FUNCTION_NAMES.memory,
    text: "เขียนความจำระดับแชตให้อัตโนมัติ — ปิดแล้วความจำที่มีอยู่ยังใช้ได้ และยังสั่งให้จำเองได้ ข้อความที่คุยระหว่างปิดจะไม่ถูกย้อนอ่าน",
  },
  {
    id: "risk",
    title: FUNCTION_NAMES.risk,
    text: "ยกระดับได้ ลดไม่ได้ — ปิดแล้วหายไปแค่การยกระดับจาก Mini Brain กฎตายตัวและหน้าขออนุมัติยังทำงานเหมือนเดิม",
  },
];
const NEEDS_INTENT: (keyof Functions)[] = ["rewrite", "route", "context"];
const STOPPED = `หยุดอยู่ เพราะปิด “${FUNCTION_NAMES.intent}” ไว้`;

type Props = { config: BrainConfig; onChange: (change: BrainChange) => Promise<void> };

export function BrainFunctions({ config, onChange }: Props) {
  const { enabled, functions } = config;
  const [failed, setFailed] = useState<keyof Functions>();
  const toggle = (id: keyof Functions) => {
    setFailed(undefined);
    onChange({ functions: { [id]: !functions[id] } }).catch(() => setFailed(id));
  };
  return (
    <>
      {!enabled && (
        <p className="hint brainhint">
          ปิด Mini Brain ทั้งระบบอยู่ หน้าที่ทุกข้อจึงหยุด — สวิตช์ด้านล่างมีผลเมื่อเปิดทั้งระบบอีกครั้ง
        </p>
      )}
      <div className="card">
        {ROWS.map(({ id, title, text }) => {
          const isStopped = !!id && !functions.intent && NEEDS_INTENT.includes(id);
          return (
            <div key={title} className="tog">
              <div>
                <b>{title}</b>
                <small>{text}</small>
                {isStopped && <small>{STOPPED}</small>}
                {failed && failed === id && (
                  <p className="hint fx-error" role="alert">
                    บันทึกไม่สำเร็จ — ข้อนี้ยังเป็นค่าเดิม ลองกดอีกครั้ง
                  </p>
                )}
              </div>
              {id ? (
                <button
                  type="button"
                  role="switch"
                  className="sw"
                  aria-checked={functions[id] && !isStopped}
                  aria-label={title}
                  disabled={isStopped}
                  onClick={() => toggle(id)}
                />
              ) : (
                <span className="chip">{NOT_RUNNING}</span>
              )}
            </div>
          );
        })}
      </div>
    </>
  );
}
