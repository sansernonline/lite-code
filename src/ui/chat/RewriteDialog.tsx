import { useEffect, useRef, useState } from "react";
import { Dialog } from "../connections/Dialog";

type Props = {
  original: string;
  rewritten: string;
  /** Nothing is sent. */
  onClose: () => void;
  onAccept: (isAlways: boolean) => void;
  onEdit: () => void;
  onReject: () => void;
};

/** Mini Brain only adds after the user's own words; anything else is shown as wholly new. */
function parts(original: string, rewritten: string) {
  if (!rewritten.startsWith(original)) return ["", rewritten];
  const added = rewritten.slice(original.length).trimStart();
  return [rewritten.slice(0, rewritten.length - added.length), added];
}

/** The message as typed beside Mini Brain's words for it, before either is sent (FR-BRAIN-05). */
export function RewriteDialog({ original, rewritten, onClose, onAccept, onEdit, onReject }: Props) {
  const [isAlways, setAlways] = useState(false);
  const [kept, added] = parts(original, rewritten);
  const texts = useRef<HTMLDivElement>(null);
  // Not on a button: the dialog comes up while the user may still be typing, and Enter would send.
  useEffect(() => texts.current?.focus(), []);
  return (
    <Dialog title="Mini Brain ปรับคำถามให้ — ดูส่วนต่างก่อนส่ง" onClose={onClose}>
      <p className="hint">ปรับให้ชัดขึ้นเพื่อให้โมเดลตอบตรงกว่า · ต้นฉบับยังเก็บไว้เสมอ</p>
      <div className="r5h-diff" ref={texts} tabIndex={-1}>
        <section aria-label="ต้นฉบับ">
          <b>ต้นฉบับ</b>
          {original}
        </section>
        <section aria-label="ที่ปรับ">
          <b>ที่ปรับ</b>
          {kept}
          <ins className="r5h-ins">{added}</ins>
        </section>
      </div>
      <label className="r14-chk">
        <input type="checkbox" checked={isAlways} onChange={(e) => setAlways(e.target.checked)} />
        <span>
          ไม่ต้องถามอีกในแชตนี้ ใช้ที่ปรับให้เสมอ <small>(เปลี่ยนได้ที่ ตัวเลือก)</small>
        </span>
      </label>
      <div className="batch-actions">
        <button type="button" className="btn pri" onClick={() => onAccept(isAlways)}>
          ใช้ที่ปรับ
        </button>
        <button type="button" className="btn" onClick={onEdit}>
          แก้ก่อนส่ง
        </button>
        <button type="button" className="btn" onClick={onReject}>
          ใช้ต้นฉบับ
        </button>
      </div>
    </Dialog>
  );
}
