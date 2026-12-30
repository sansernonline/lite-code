/** What has to be seen before deciding: the tool, everything it was given, where, and since when. */
import { useEffect, useState } from "react";
import type { PendingRequest } from "../../core/tools/commands";
import { Icon } from "../shell/icons";
import { Args } from "./Args";
import { adviceLines, levelOf, nameOf, toolLabel, visible } from "./request-view";

export const RISK_LABEL: Record<number, string> = { 1: "ต่ำ", 2: "ปานกลาง", 3: "สูง", 4: "สูงมาก" };

export function formatWait(seconds: number) {
  // The clock on screen can be a tick behind the moment the request was made.
  const s = Math.max(seconds, 0);
  return s < 60 ? `รอมา ${s} วินาที` : `รอมา ${Math.floor(s / 60)} นาที ${String(s % 60).padStart(2, "0")} วิ`;
}

export function useNow() {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  return now;
}

type Props = { request: PendingRequest; argsBox?: Pick<Parameters<typeof Args>[0], "boxRef" | "onScroll"> };

export function RequestDetail({ request, argsBox }: Props) {
  const isWeb = nameOf(request.toolKey) === "web";
  return (
    <>
      {request.outside && (
        <div className="r5-ext">
          <Icon name="ask" />
          <span>
            คำขอนี้เกิดหลังแชตอ่าน<b>เนื้อหาภายนอก</b> — ไม่รวมในการอนุมัติเป็นชุด อ่านให้ครบก่อนอนุญาต
          </span>
        </div>
      )}
      {adviceLines(request).map((line) => (
        <div key={line} className="r5-ext">
          <Icon name="ask" />
          <span>{line}</span>
        </div>
      ))}
      <dl className="r14-facts">
        <dt>เครื่องมือ</dt>
        <dd>
          {toolLabel(request.toolKey)} <span className="mono">{nameOf(request.toolKey)}</span>
        </dd>
        <dt>{isWeb ? "ที่อยู่ปลายทาง" : "ตำแหน่งจริง"}</dt>
        <dd className="mono">{visible(request.target) || "—"}</dd>
      </dl>
      <Args args={request.args} {...argsBox} />
    </>
  );
}

/** Why it asks and what judged it; `request` only in the app. */
export function RequestWhy({ why, request }: { why: string; request?: PendingRequest }) {
  return (
    <details className="why">
      <summary>ทำไมต้องขออนุญาต และตัดสินจากอะไร</summary>
      <div className="wb">
        <p>{why}</p>
        {request && (
          <dl className="r14-facts">
            <dt>ที่ประเมินได้</dt>
            <dd>
              {levelText(request)} · ก่อนขอ แชตนี้
              {request.outside ? "อ่านเนื้อหาภายนอกแล้ว" : "ยังไม่ได้อ่านเนื้อหาภายนอก"}
            </dd>
            <dt>ใครตัดสิน</dt>
            <dd>กฎที่คุณตั้งไว้ ตัดสินแบบตายตัว — ไม่ใช่โมเดล{request.advice && " Mini Brain ยกระดับได้ ลดไม่ได้"}</dd>
          </dl>
        )}
      </div>
    </details>
  );
}

function levelText(request: PendingRequest) {
  if (request.risk === null) return "ที่อยู่เว็บไม่มีการวัดระดับ จึงแสดงเป็นความเสี่ยงปานกลาง";
  const level = levelOf(request);
  return `ความเสี่ยงระดับ ${level} จาก 4 (${RISK_LABEL[level]})`;
}

export const riskText = (request: PendingRequest) => `ความเสี่ยง ${RISK_LABEL[levelOf(request)]}`;
export const titleOf = (request: PendingRequest) => visible(`ขอ${toolLabel(request.toolKey)}`);
