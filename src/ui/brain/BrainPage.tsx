/** Mockup round 23, page "Mini Brain" (FR-BRAIN). Only what runs today; only in the app. */
import { useState } from "react";
import type { BrainChange, BrainConfig, BrainStatus } from "../../core/brain/brain";
import { appChats } from "../chat/live/chat-store";
import { useLoad } from "../obs/use-load";
import { PageHead } from "../shell/PageHead";
import { Loading, ReadError } from "../shell/PageState";
import { MAIN_SWITCH, NOTICE_KEY, PAUSED, REASONS, SENT_HERE, wasSentHere } from "./brain-text";
import { BrainAnswerMin } from "./BrainAnswerMin";
import { BrainEvals } from "./BrainEvals";
import { BrainFunctions } from "./BrainFunctions";
import { BrainModel } from "./BrainModel";
import { BrainSavings } from "./BrainSavings";
import { BrainTimes } from "./BrainTimes";

const LAST_RUN = "ครั้งล่าสุดที่ Mini Brain ทำงาน";
const NONE = "ยังไม่มีข้อมูล";
const SUB = "โมเดลเล็กในเครื่องที่ช่วยดูข้อความก่อนส่งให้โมเดลใหญ่";

const RULES: [string, string][] = [
  ["ห้ามเติมข้อเท็จจริงที่คุณไม่ได้ระบุ", "จัดโครงสร้าง ชี้จุดกำกวม และดึงบริบทที่มีอยู่จริงเท่านั้น"],
  ["แสดงส่วนต่างก่อนส่งเสมอ", "คุณเห็นสิ่งที่ถูกแก้และปฏิเสธได้ ยกเว้นแชตที่คุณสั่งไว้ว่าไม่ต้องถามอีก"],
  ["ยกระดับความเสี่ยงได้ ลดไม่ได้", "เป็นชั้นให้คำแนะนำ ไม่ใช่ด่านความปลอดภัย"],
];

function Stats({ status, timeoutMs }: { status: BrainStatus; timeoutMs: number }) {
  const { last, p95Ms, sampleCount } = status;
  const skipped = last?.reason === "cancelled" ? "หยุดก่อนเสร็จ" : "ข้ามรอบนั้น";
  const result = last && (last.reason ? skipped : "สำเร็จ");
  const cards = [
    { label: "โมเดลที่ใช้", value: last?.model ?? NONE, hint: LAST_RUN },
    {
      label: "เวลาที่ใช้ (p95)",
      value: p95Ms === null ? NONE : `${p95Ms.toLocaleString("en-US")} มิลลิวินาที`,
      hint: `95 ใน 100 ข้อความใช้เวลาไม่เกินนี้ · เวลารอสูงสุด ${timeoutMs} มิลลิวินาที · จาก ${sampleCount} ครั้งล่าสุด`,
    },
    { label: "ผลล่าสุด", value: result ?? NONE, hint: last?.reason ? REASONS[last.reason] : "การแยกแยะเจตนา" },
  ];
  return (
    <div className="grid g3">
      {cards.map((card) => (
        <div key={card.label} className="card">
          <p className="hint">{card.label}</p>
          <p className="stat">{card.value}</p>
          <p className="hint">{card.hint}</p>
        </div>
      ))}
    </div>
  );
}

function Rules() {
  return (
    <div className="card">
      {RULES.map(([title, text]) => (
        <div key={title} className="tog">
          <div>
            <b>{title}</b>
            <small>{text}</small>
          </div>
        </div>
      ))}
    </div>
  );
}

export function BrainPage({ onGo }: { onGo: (page: string) => void }) {
  const { brain } = appChats();
  const api = brain.api;
  const page = useLoad(() => Promise.all([api.config(), api.status()]), "brain");
  const stats = useLoad(api.stats, "brain");
  /** What the last save returned: the page shows it at once, before it has read again. */
  const [saved, setSaved] = useState<BrainConfig>();
  const [read, status] = page.data ?? [];
  const config = saved ?? read;
  const isSaidLocal = !!status?.last && wasSentHere(status.last);

  const change = async (next: BrainChange) => {
    setSaved(await brain.saveConfig(next));
    page.reload();
  };

  return (
    <>
      <PageHead
        page="brain"
        sub={isSaidLocal ? `${SUB} — ${LAST_RUN} ${SENT_HERE} (Ollama หรือ LM Studio)` : SUB}
        onGo={onGo}
      />
      <div className="col">
        {page.isFailed && (
          <ReadError
            title="อ่านค่าของ Mini Brain ไม่ได้"
            text="ระบบส่งข้อความต้นฉบับต่อให้ตามปกติ ลองอีกครั้ง"
            onRetry={page.reload}
            onGo={onGo}
          />
        )}
        {!page.data && !page.isFailed && <Loading />}
        {config && status && (
          <Loaded config={config} status={status} stats={stats} list={api.models} onChange={change} onGo={onGo} />
        )}
      </div>
    </>
  );
}

type LoadedProps = Omit<Parameters<typeof BrainModel>[0], "config"> &
  Parameters<typeof BrainSavings>[0] & {
    config: BrainConfig;
    status: BrainStatus;
  };

function Loaded({ config, status, stats, list, onChange, onGo }: LoadedProps) {
  const { enabled } = config;
  const [switchError, setSwitchError] = useState("");
  const reason = status.last?.reason;
  const { paused } = status;
  const isTrouble = !!reason && !paused && reason !== "cancelled" && reason !== "too_slow";
  const toggle = () => {
    setSwitchError("");
    onChange({ enabled: !enabled }).catch(() =>
      setSwitchError("บันทึกไม่สำเร็จ — Mini Brain ยังเป็นค่าเดิม ลองกดอีกครั้ง"),
    );
  };
  return (
    <>
      {status.isKeyUnreadable && (
        <p className="note warm" role="alert">
          {NOTICE_KEY}
        </p>
      )}
      {paused && (
        <div className="note" role="status">
          <p>{PAUSED}</p>
          <div className="hint">
            ตอบทัน {paused.inTimeCount} จาก {paused.count} ครั้งล่าสุด · ค่ากลางของเวลาที่วัดได้{" "}
            {paused.medianMs.toLocaleString("en-US")} มิลลิวินาที · เวลารอที่ตั้งไว้{" "}
            {config.timeoutMs.toLocaleString("en-US")} มิลลิวินาที · ครั้งที่ตอบไม่ทันนับอย่างน้อยเท่าเวลารอ
          </div>
        </div>
      )}
      {isTrouble && !status.isKeyUnreadable && (
        <p className="note warm" role="alert">
          {LAST_RUN}: {REASONS[reason]} — ส่งข้อความเดิมให้แล้ว
        </p>
      )}
      <div className="card brainswitch">
        <div className="tog">
          <div>
            <b>{MAIN_SWITCH}</b>
            <small>สวิตช์หลัก — ปิดแล้วทุกข้อความส่งตรงถึงโมเดลใหญ่ หน้าที่ด้านล่างทั้งหมดหยุด · ค่าเริ่มต้นเปิด</small>
          </div>
          <button
            type="button"
            role="switch"
            className="sw"
            aria-checked={enabled}
            aria-label={MAIN_SWITCH}
            onClick={toggle}
          />
        </div>
        {switchError && (
          <p className="hint fx-error" role="alert">
            {switchError}
          </p>
        )}
      </div>
      <BrainSavings stats={stats} />
      <div className="card">
        <BrainTimes saved={config} onSave={onChange}>
          <BrainModel config={config} list={list} onChange={onChange} onGo={onGo} />
        </BrainTimes>
      </div>
      <BrainEvals config={config} isKeyUnreadable={status.isKeyUnreadable} />
      <details className="adv">
        <summary>
          ตั้งค่าขั้นสูง <small>สถิติ · หน้าที่แต่ละข้อ · กติกา</small>
        </summary>
        <div className="adv-in">
          <Stats status={status} timeoutMs={config.timeoutMs} />
          <p className="sect">หน้าที่ของ Mini Brain</p>
          <p className="hint brainhint">
            ปิดเปิดแต่ละหน้าที่ที่ทำงานแล้วได้ — ถ้าล้มเหลวจะส่งข้อความต้นฉบับต่อทันที
            ส่วนการประเมินความเสี่ยงที่ล้มเหลวถือว่าเสี่ยงสูงสุด
          </p>
          <BrainFunctions config={config} onChange={onChange} />
          <p className="sect">กติกาที่บังคับกับ Mini Brain</p>
          <Rules />
          <div className="card brainmincard">
            <BrainAnswerMin saved={config.answerMin} onSave={(answerMin) => onChange({ answerMin })} />
          </div>
        </div>
      </details>
    </>
  );
}
