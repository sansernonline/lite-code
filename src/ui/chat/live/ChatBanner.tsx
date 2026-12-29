/** What the user has to know, or do, before a message can go. */
import type { ReactNode } from "react";
import type { Thread } from "./chat-store";
import type { useModels } from "./use-models";

type Props = {
  models: ReturnType<typeof useModels>;
  threadLoad: Thread["load"];
  onReopen: () => void;
  /** The chosen model is not there. */
  missingNote?: string;
  /** Given while an answer of this chat is not stored. */
  onSaveAgain?: () => void;
  onGo: (page: string) => void;
  /** What keeps the tools from working. */
  tools?: ReactNode;
};

type NoteProps = { text: string; action?: string; onAction?: () => void };

const Note = ({ text, action, onAction }: NoteProps) => (
  <div className="note warm cnote" role="status">
    <span>{text}</span>{" "}
    {action && (
      <button type="button" className="btn sm" onClick={onAction}>
        {action}
      </button>
    )}
  </div>
);

export function ChatBanner({ models, threadLoad, missingNote, onSaveAgain, onReopen, onGo, tools }: Props) {
  const { load, hasConnections, choices, searching, failed } = models;
  return (
    <div className="cbanner">
      {tools}
      {threadLoad === "loading" && <p className="hint">กำลังอ่านข้อความของแชตนี้…</p>}
      {threadLoad === "failed" && (
        <Note text="อ่านข้อความของแชตนี้ไม่ได้ — ข้อมูลยังอยู่ในเครื่อง" action="ลองอีกครั้ง" onAction={onReopen} />
      )}
      {onSaveAgain && <Note text="มีคำตอบที่ยังไม่ได้บันทึก" action="บันทึกอีกครั้ง" onAction={onSaveAgain} />}
      {missingNote && <Note text={missingNote} />}
      {models.checking && <p className="hint">กำลังตรวจว่า {models.checking} พร้อมใช้หรือไม่…</p>}
      {load === "loading" && <p className="hint">กำลังอ่านการเชื่อมต่อ…</p>}
      {load === "failed" && (
        <Note text="อ่านรายการเชื่อมต่อไม่ได้" action="ลองอีกครั้ง" onAction={() => void models.reload()} />
      )}
      {load === "ready" && !hasConnections && (
        <Note
          text="ยังไม่มีการเชื่อมต่อ จึงยังส่งข้อความไม่ได้ — ข้อความที่พิมพ์ไว้จะยังอยู่"
          action="เพิ่มการเชื่อมต่อ"
          onAction={() => onGo("conn")}
        />
      )}
      {searching.length > 0 && <p className="hint">กำลังค้นหาโมเดลของ {searching.map((c) => c.name).join(", ")}…</p>}
      {failed.map((c) => (
        <Note
          key={c.id}
          text={`ค้นหาโมเดลของ ${c.name} ไม่สำเร็จ — ตรวจว่าปลายทางเปิดอยู่`}
          action="ลองอีกครั้ง"
          onAction={() => void models.discover(c.id)}
        />
      ))}
      {hasConnections && choices.length === 0 && searching.length === 0 && failed.length === 0 && (
        <Note text="ปลายทางไม่มีโมเดลให้เลือก" action="ไปที่การเชื่อมต่อ" onAction={() => onGo("conn")} />
      )}
    </div>
  );
}
