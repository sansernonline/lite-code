import { useEffect, useState } from "react";
import { batchApprovable, pendingList, waitingSeconds } from "../../core/status/pending";
import type { PendingDecision, PendingOutcome } from "../../core/status/models";
import { Icon } from "../shell/icons";
import { ASK_TEXT, RISK_LABEL, type AskText } from "./ask-data";
import { BatchDialog } from "./BatchDialog";

type Props = {
  decisions: PendingDecision[];
  notice: string[];
  onDecide: (id: string, outcome: PendingOutcome) => void;
  onApproveMany: (ids: string[]) => void;
  onDecideMany: (ids: string[], outcome: PendingOutcome) => void;
  onGo: (id: string) => void;
};

const TABS: [string, string][] = [
  ["run", "งานที่กำลังทำ"],
  ["ask", "คำขอที่รออนุมัติ"],
  ["dag", "ลำดับขั้นของงาน"],
  ["swarm", "ผู้ช่วยหลายตัวทำพร้อมกัน"],
  ["loops", "งานที่ทำซ้ำเอง"],
  ["activity", "บันทึกกิจกรรม"],
];

const NO_BATCH = "ไม่มีคำขอความเสี่ยงระดับ 1 ที่อนุมัติรวมได้ — ที่เหลือต้องอ่านและตอบทีละรายการ";

export const formatWait = (seconds: number) =>
  seconds < 60
    ? `รอมา ${seconds} วินาที`
    : `รอมา ${Math.floor(seconds / 60)} นาที ${String(seconds % 60).padStart(2, "0")} วิ`;

function useNow() {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  return now;
}

const SIGN_CLASS = { "+": "add", "-": "del", " ": "" };
function Diff({ files }: { files: NonNullable<AskText["files"]> }) {
  return (
    <>
      {files.map((f) => (
        <div key={f.path} className="r5-diff">
          <div className="r5-dp">
            <span className="mono">{f.path}</span>
            <span className="hint">
              +{f.lines.filter(([s]) => s === "+").length} −{f.lines.filter(([s]) => s === "-").length}
            </span>
          </div>
          {f.lines.map(([sign, line], n) => (
            <div key={n} className={`dl ${SIGN_CLASS[sign]}`}>
              <span>{sign === "-" ? "−" : sign}</span>
              {line}
            </div>
          ))}
        </div>
      ))}
    </>
  );
}

function Request({ p, now, onDecide }: { p: PendingDecision; now: number; onDecide: Props["onDecide"] }) {
  const text = ASK_TEXT[p.id];
  const isHard = p.risk >= 3;
  return (
    <article className={isHard ? "apv r5-hard" : "apv"} aria-label={text.title}>
      <div className="ah">
        <Icon name="ask" />
        <b>{text.title}</b>
        <span className="hint">ขอโดย {text.agent}</span>
        <span className="hint r5-wait">{formatWait(waitingSeconds(p, now))}</span>
        <span className={isHard ? "chip r" : "chip"}>ความเสี่ยง {RISK_LABEL[p.risk]}</span>
      </div>
      <div className="ab">
        <p>{text.say}</p>
        {text.files ? <Diff files={text.files} /> : <pre className="pre">{text.body}</pre>}
        <details className="why">
          <summary>ทำไมต้องขออนุญาต และตัดสินจากอะไร</summary>
          <div className="wb">{text.why}</div>
        </details>
        <p className="hint">มาจากงาน: {text.job}</p>
      </div>
      <div className="af">
        <button type="button" className="btn sm" onClick={() => onDecide(p.id, "allow")}>
          อนุญาตครั้งนี้
        </button>
        <button type="button" className="btn sm danger" onClick={() => onDecide(p.id, "deny")}>
          ไม่อนุญาต
        </button>
      </div>
    </article>
  );
}

type Dialog = { kind: "batch" | "allow-writes" | "deny-writes"; ids: string[] };

export function AskPage({ decisions, notice, onDecide, onApproveMany, onDecideMany, onGo }: Props) {
  const now = useNow();
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [batchMessage, setBatchMessage] = useState("");
  const list = pendingList(decisions);
  const writes = list.filter((p) => p.kind === "write_approval");
  const writeFiles = writes.reduce((n, p) => n + (ASK_TEXT[p.id].files?.length ?? 0), 0);

  const openBatch = () => {
    const ids = batchApprovable(decisions).map((p) => p.id);
    setBatchMessage(ids.length ? "" : NO_BATCH);
    if (ids.length) setDialog({ kind: "batch", ids });
  };
  const confirm = () => {
    if (!dialog) return;
    if (dialog.kind === "batch") onApproveMany(dialog.ids);
    else onDecideMany(dialog.ids, dialog.kind === "allow-writes" ? "allow" : "deny");
    setDialog(null);
  };
  const dialogProps = (d: Dialog) => {
    const items = d.ids.map((id) => ({ id, title: ASK_TEXT[id].title, sub: ASK_TEXT[id].job }));
    if (d.kind === "batch")
      return {
        title: `อนุมัติครั้งเดียว ${d.ids.length} รายการ ความเสี่ยงระดับ 1?`,
        intro: (
          <>
            รายการที่จะอนุมัติ (ทำงานทันทีหลังกดยืนยัน) · <b>ไม่รวม</b>
            คำขอที่แตะไฟล์นอกโฟลเดอร์ที่อนุญาตหรือใช้เครือข่าย
          </>
        ),
        items,
        confirmLabel: `อนุมัติ ${d.ids.length} รายการ`,
      };
    const isAllow = d.kind === "allow-writes";
    return {
      title: isAllow ? "อนุมัติคิวการเขียนทั้งชุด" : "ปฏิเสธคิวการเขียนทั้งชุด",
      intro: `${d.ids.length} คำขอ · ${writeFiles} ไฟล์ · เฉพาะคำขอเขียนไฟล์ ไม่รวมคำสั่งเชลล์`,
      items,
      confirmLabel: isAllow ? "อนุมัติทั้งชุด" : "ปฏิเสธทั้งชุด",
      isDanger: !isAllow,
    };
  };

  return (
    <>
      <div className="pghead">
        <div className="pgrow">
          <div>
            <h2 className="pgtitle">คำขอที่รออนุมัติ</h2>
            <p className="crumb">งานหยุดรอคำตอบ — อ่านแล้วกดอนุญาตหรือไม่อนุญาต</p>
          </div>
          {list.length > 0 ? (
            <button type="button" className="btn pri" onClick={() => onDecide(list[0].id, "allow")}>
              อนุญาตคำขอแรก
            </button>
          ) : (
            <button type="button" className="btn pri" onClick={() => onGo("run")}>
              ดูงานที่ทำอยู่
            </button>
          )}
        </div>
        <div className="tabs" role="tablist" aria-label="หน้าที่ดูว่างานไปถึงไหน">
          {TABS.map(([id, label]) => (
            <button key={id} type="button" role="tab" aria-selected={id === "ask"} onClick={() => onGo(id)}>
              {label}
            </button>
          ))}
        </div>
      </div>
      <div className="col">
        <div className="askstack" role="status">
          {[...notice, ...(batchMessage ? [batchMessage] : [])].map((m) => (
            <p key={m} className="note warm">
              {m}
            </p>
          ))}
        </div>
        {list.length === 0 ? (
          <div className="note">
            <b>ไม่มีอะไรรอคุณอยู่</b> — ตอบครบแล้ว งานที่เหลือเดินต่อได้เอง จะมาเรียกอีกครั้งเมื่อต้องขออนุญาต
          </div>
        ) : (
          <>
            <p className="note warm askhead">
              <Icon name="ask" />
              มี {list.length} คำขอที่งานหยุดรออยู่ — ตอบแล้วงานเดินต่อทันที ไม่ตอบก็ไม่มีอะไรเกิดขึ้น
            </p>
            {writes.length > 0 && (
              <div className="r5-wq">
                <div>
                  <b>คิวการเขียนที่รออนุมัติ</b>
                  <small>
                    {writes.length} คำขอ · {writeFiles} ไฟล์ · จาก{" "}
                    {[...new Set(writes.map((p) => ASK_TEXT[p.id].agent.split(" · ")[0]))].join(", ")}
                  </small>
                </div>
                <span className="spacer" />
                <button
                  type="button"
                  className="btn sm"
                  onClick={() => setDialog({ kind: "allow-writes", ids: writes.map((p) => p.id) })}
                >
                  อนุมัติทั้งชุด
                </button>
                <button
                  type="button"
                  className="btn sm danger"
                  onClick={() => setDialog({ kind: "deny-writes", ids: writes.map((p) => p.id) })}
                >
                  ปฏิเสธทั้งชุด
                </button>
              </div>
            )}
            {list.map((p) => (
              <Request key={p.id} p={p} now={now} onDecide={onDecide} />
            ))}
            <div className="askbatch">
              <button type="button" className="btn" onClick={openBatch}>
                อนุมัติทั้งหมดที่ความเสี่ยงระดับ 1
              </button>
              <span className="hint">เฉพาะระดับ 1 · จะแสดงรายการให้ดูก่อนกดยืนยัน</span>
            </div>
          </>
        )}
        {dialog && <BatchDialog {...dialogProps(dialog)} onCancel={() => setDialog(null)} onConfirm={confirm} />}
      </div>
    </>
  );
}
