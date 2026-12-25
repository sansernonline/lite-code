import type { KeyboardEvent, RefObject } from "react";
import { ChatIcon } from "./chat-icons";
import { formatMoney, type MoneySetting } from "./logic/currency";
import { LOOP_STOP_OPTIONS, loopStopNote, setMode, type ComposerState, type Mode } from "./logic/composer";
import { Icon } from "../shell/icons";
import { Picker, type PickItem } from "./Picker";

export type ModelOption = { id: string; name: string };
export const TASK_BUDGET_BAHT = 40;

const MODES: (PickItem & { id: Mode })[] = [
  { id: "chat", label: "ถามตอบ", hint: "คุยกับโมเดลตรง ๆ ไม่แตะไฟล์ในเครื่อง", icon: <ChatIcon name="chat" /> },
  {
    id: "agent",
    label: "วางแผนก่อนทำ",
    hint: "ผู้ช่วยเขียนแผนให้คุณอ่านและแสดงความเห็นก่อน แล้วค่อยลงมือแก้ไฟล์",
    icon: <ChatIcon name="doc" />,
  },
  {
    id: "loop",
    label: "ทำซ้ำจนเสร็จ",
    hint: "วนทำจนเงื่อนไขเป็นจริง มีเพดานจำนวนรอบและงบ",
    icon: <ChatIcon name="loop" />,
  },
];
const PERMS: PickItem[] = [
  { id: "ask", label: "ถามก่อนทุกครั้ง", hint: "อ่านไฟล์ได้เอง · แก้ไฟล์ รันคำสั่ง หรือเปิดเว็บต้องถามก่อน" },
  { id: "auto", label: "ทำเองในโฟลเดอร์ที่อนุญาต", hint: "ถามเฉพาะคำสั่งเสี่ยง และเว็บที่อยู่นอกรายการ" },
  { id: "sys", label: "ตามค่าของระบบ", hint: "ใช้ระดับความระวังที่ตั้งไว้ในหน้าความปลอดภัย" },
];

type Props = {
  composer: ComposerState;
  onComposer: (next: ComposerState) => void;
  draft: string;
  onDraft: (text: string) => void;
  models: ModelOption[];
  modelId: string;
  onModel: (id: string) => void;
  permId: string;
  onPerm: (id: string) => void;
  /** `null`: not known. */
  meter: { tokens: number; contextPct: number | null; costUsdMicros: number | null };
  money: MoneySetting;
  notice: string;
  onSend: () => void;
  /** Given while an answer is arriving. */
  onStop?: () => void;
  /** The preview shows what agent and loop modes will say; the app has no engine for them yet. */
  isPreview?: boolean;
  inputRef: RefObject<HTMLTextAreaElement | null>;
};

const Ring = ({ pct }: { pct: number }) => {
  const circumference = 2 * Math.PI * 9;
  const arc = (circumference * Math.min(Math.max(pct, 2), 100)) / 100;
  return (
    <svg width="20" height="20" viewBox="0 0 24 24" aria-hidden="true">
      <circle cx="12" cy="12" r="9" fill="none" stroke="var(--surface-3)" strokeWidth="3" />
      <circle
        cx="12"
        cy="12"
        r="9"
        fill="none"
        stroke="var(--accent)"
        strokeWidth="3"
        strokeLinecap="round"
        strokeDasharray={`${arc.toFixed(1)} ${circumference.toFixed(1)}`}
        transform="rotate(-90 12 12)"
      />
    </svg>
  );
};

const pctText = (pct: number) => (pct < 10 ? pct.toFixed(1) : String(Math.round(pct)));

function ModeNote({ composer, onComposer }: Pick<Props, "composer" | "onComposer">) {
  if (composer.mode === "chat") return null;
  if (composer.mode === "agent") {
    return (
      <div className="note cnote">
        วางแผนก่อนทำ: อ่านไฟล์ได้เอง แต่<b>ขออนุญาตก่อนเขียนไฟล์หรือรันคำสั่ง</b>ทุกครั้ง
      </div>
    );
  }
  return (
    <div className="note warm cnote" data-testid="loop-stop-note">
      <span>{loopStopNote(composer, TASK_BUDGET_BAHT)}</span>
      <select
        className="stopsel"
        aria-label="เงื่อนไขหยุด"
        value={composer.stop}
        onChange={(e) => onComposer({ ...composer, stop: e.target.value })}
      >
        {LOOP_STOP_OPTIONS.map((o) => (
          <option key={o}>{o}</option>
        ))}
      </select>
    </div>
  );
}

export function Composer(p: Props) {
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      p.onSend();
    }
  };
  return (
    <div className="hcomp">
      <div className="cbox">
        {p.isPreview !== false && <ModeNote composer={p.composer} onComposer={p.onComposer} />}
        <label className="vh" htmlFor="cin">
          ข้อความ
        </label>
        <textarea
          id="cin"
          ref={p.inputRef}
          rows={2}
          value={p.draft}
          placeholder="สั่งงานหรือถามอะไรก็ได้ · Ctrl + Enter ส่ง"
          onChange={(e) => p.onDraft(e.target.value)}
          onKeyDown={onKeyDown}
        />
        <div className="crow">
          <Picker
            name="วิธีทำงาน"
            current={p.composer.mode}
            items={MODES}
            icon={MODES.find((m) => m.id === p.composer.mode)?.icon}
            onPick={(id) => p.onComposer(setMode(p.composer, id as Mode))}
          />
          <Picker
            name="โมเดล"
            current={p.modelId}
            items={p.models.map((m) => ({ id: m.id, label: m.name }))}
            onPick={p.onModel}
          />
          <Picker
            name="สิทธิ์"
            current={p.permId}
            items={PERMS}
            icon={<ChatIcon name="safe" />}
            onPick={p.onPerm}
            isIconOnly
          />
          <span className="spacer" />
          {p.onStop ? (
            <button
              key="stop"
              type="button"
              className="btn pri sendbtn"
              aria-label="หยุด"
              title="หยุด"
              onClick={p.onStop}
            >
              <Icon name="stop" />
            </button>
          ) : (
            <button key="send" type="button" className="btn pri sendbtn" aria-label="ส่ง" onClick={p.onSend}>
              <ChatIcon name="send" />
            </button>
          )}
        </div>
      </div>
      <div className="cmeter" role="group" aria-label="บริบทและค่าใช้จ่ายก่อนส่ง">
        <Ring pct={p.meter.contextPct ?? 0} />
        <span>
          บริบท {p.meter.contextPct === null ? "—" : `${pctText(p.meter.contextPct)}%`} · ส่งรอบนี้{" "}
          {p.meter.costUsdMicros === null ? "ไม่ทราบราคา" : `≈ ${formatMoney(p.meter.costUsdMicros, p.money)}`} ·
          ร่างนี้ ≈ {p.meter.tokens} โทเค็น
        </span>
      </div>
      {p.notice && (
        <div className="note warm cnote" role="alert">
          {p.notice}
        </div>
      )}
    </div>
  );
}
