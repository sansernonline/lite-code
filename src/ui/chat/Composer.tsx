import type { KeyboardEvent, ReactNode, RefObject } from "react";
import { ChatIcon } from "./chat-icons";
import { LOOP_STOP_OPTIONS, loopStopNote, setMode, type ComposerState, type Mode } from "./logic/composer";
import { Icon } from "../shell/icons";
import { Picker, type PickItem } from "./Picker";

export type ModelOption = { id: string; name: string; hint?: string };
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
  { id: "sys", label: "ตามค่าของระบบ", hint: "ใช้ระดับความระวังที่ตั้งไว้ในหน้า “ระดับความระวัง”" },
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
  notice: string;
  onSend: () => void;
  /** Given while an answer is arriving. */
  onStop?: () => void;
  /** A turn is running: sending puts the words in the queue (FR-QUEUE-01). */
  isQueueing?: boolean;
  /** The round waits for the words in the box, so they can be sent beside stopping it. */
  isAwaited?: boolean;
  /** The preview shows what loop mode will say; the app has no engine for it yet. */
  isPreview?: boolean;
  /** Attached to the message being written; left out where files cannot be attached. */
  files?: { id: string; name: string; offBecause?: string }[];
  onAttach?: () => void;
  onDetach?: (id: string) => void;
  /** The options menu in the message box and what stays under it. */
  options?: ReactNode;
  below?: ReactNode;
  inputRef: RefObject<HTMLTextAreaElement | null>;
};

function ModeNote({ composer, onComposer, isPreview = true }: Pick<Props, "composer" | "onComposer" | "isPreview">) {
  if (composer.mode === "chat" || (composer.mode === "loop" && !isPreview)) return null;
  if (composer.mode === "agent" && !isPreview) {
    return (
      <div className="note cnote">
        วางแผนก่อนทำ: ข้อความที่ส่งในโหมดนี้จะขอแผนก่อน รอบที่ขอแผนโมเดล<b>อ่านไฟล์ได้อย่างเดียว</b> แล้วรอคุณกด
        “ดำเนินการต่อ” ที่แผนก่อนลงมือ
      </div>
    );
  }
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
        <ModeNote composer={p.composer} onComposer={p.onComposer} isPreview={p.isPreview} />
        {p.files?.length ? (
          <ul className="att" aria-label="ไฟล์ที่แนบ">
            {p.files.map((file) => (
              <li className={file.offBecause ? "chip w" : "chip"} key={file.id}>
                {file.name}
                {file.offBecause && ` · ปิด (${file.offBecause})`}
                <button type="button" aria-label={`เอา ${file.name} ออก`} onClick={() => p.onDetach?.(file.id)}>
                  ×
                </button>
              </li>
            ))}
          </ul>
        ) : null}
        <label className="vh" htmlFor="cin">
          ข้อความ
        </label>
        <textarea
          id="cin"
          ref={p.inputRef}
          rows={2}
          value={p.draft}
          placeholder={
            p.isQueueing
              ? "งานกำลังทำอยู่ — พิมพ์ต่อได้ · Ctrl + Enter เพื่อเข้าคิว"
              : "สั่งงานหรือถามอะไรก็ได้ · Ctrl + Enter ส่ง"
          }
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
            id="model-pick"
            name="โมเดล"
            current={p.modelId}
            items={p.models.map((m) => ({ id: m.id, label: m.name, hint: m.hint }))}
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
          {p.onAttach && (
            <button type="button" className="btn ghost sm" onClick={p.onAttach}>
              แนบไฟล์
            </button>
          )}
          {p.options}
          <span className="spacer" />
          {p.onStop && (
            <button
              key="stop"
              type="button"
              className={p.isAwaited ? "btn sendbtn" : "btn pri sendbtn"}
              aria-label="หยุด"
              title="หยุด"
              onClick={p.onStop}
            >
              <Icon name="stop" />
            </button>
          )}
          {p.isQueueing && (
            <button
              key="queue"
              type="button"
              className="btn sm r12-enq"
              title="เข้าคิว (Ctrl + Enter) — ส่งเองเมื่อรอบนี้จบ"
              onClick={p.onSend}
            >
              <ChatIcon name="queue" />
              เข้าคิว
            </button>
          )}
          {(!p.onStop || p.isAwaited) && !p.isQueueing && (
            <button key="send" type="button" className="btn pri sendbtn" aria-label="ส่ง" onClick={p.onSend}>
              <ChatIcon name="send" />
            </button>
          )}
        </div>
      </div>
      {p.below}
      {p.notice && (
        <div className="note warm cnote" role="alert">
          {p.notice}
        </div>
      )}
    </div>
  );
}
