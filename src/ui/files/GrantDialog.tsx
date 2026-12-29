/** Level and expiry are chosen here; the folder is chosen in the box core opens (D159). */
import { failureText } from "../tools/failure-text";
import { useState } from "react";
import type { GrantExpiry, GrantLevel } from "../../core/tools/commands";
import { Dialog } from "../connections/Dialog";
import { appChats } from "../chat/live/chat-store";
import { useChatTitle } from "./use-chat-title";
import { EXPIRIES, expiryLabel, LEVELS } from "./grant-text";

export function GrantDialog({ chatId, onClose }: { chatId: string | null; onClose: () => void }) {
  const [level, setLevel] = useState<GrantLevel>("rw_ask");
  const [expiry, setExpiry] = useState<GrantExpiry>(chatId ? "conversation" : "1h");
  const [localOnly, setLocalOnly] = useState(false);
  const [error, setError] = useState("");
  const [isWaiting, setIsWaiting] = useState(false);
  const chatTitle = useChatTitle()(chatId);
  // Without an open chat there is no chat whose end could end the grant.
  const expiries = EXPIRIES.filter(([id]) => chatId || id !== "conversation");

  const grant = () => {
    setError("");
    setIsWaiting(true);
    appChats()
      .tools.createGrant({ level, expiry, localOnly, ...(chatId && { conversationId: chatId }) })
      // `null`: the folder box was closed, so the choices stay.
      .then((made) => (made ? onClose() : setIsWaiting(false)))
      .catch((failure) => {
        setError(failureText(failure));
        setIsWaiting(false);
      });
  };

  return (
    <Dialog title="ให้สิทธิ์โฟลเดอร์" onClose={onClose}>
      <p className="hint">ผู้ช่วยเห็นได้เฉพาะที่คุณให้สิทธิ์ · ถอนได้ทุกเมื่อ มีผลทันที</p>
      <div className="r14-form">
        <div className="fld">
          <label htmlFor="glv">ระดับสิทธิ์</label>
          <select id="glv" className="inp" value={level} onChange={(e) => setLevel(e.target.value as GrantLevel)}>
            {LEVELS.map(([id, label]) => (
              <option key={id} value={id}>
                {label}
              </option>
            ))}
          </select>
          <p className="hint">
            “ไม่ถาม” ควรใช้เฉพาะโฟลเดอร์งานที่อยู่ใต้ git — ไฟล์ความลับ (.env, *.pem, id_rsa, credentials.json)
            ยังอ่านไม่ได้เสมอ
          </p>
        </div>
        <div className="fld">
          <label htmlFor="gexp">อายุสิทธิ์</label>
          <select id="gexp" className="inp" value={expiry} onChange={(e) => setExpiry(e.target.value as GrantExpiry)}>
            {expiries.map(([id, label]) => (
              <option key={id} value={id}>
                {expiryLabel(id, label, chatTitle)}
              </option>
            ))}
          </select>
          <p className="hint">หมดอายุแล้วผู้ช่วยต้องขอใหม่ — เปลี่ยนทีหลังได้ในตาราง</p>
          {expiry === "conversation" && <p className="hint">แบบจบแชตใช้ได้เฉพาะแชตนี้ และหมดเมื่อปิดแอปด้วย</p>}
        </div>
        <label className="r14-chk">
          <input type="checkbox" checked={localOnly} onChange={(e) => setLocalOnly(e.target.checked)} />
          ส่งเนื้อหาใต้ path นี้ให้เฉพาะโมเดลในเครื่อง (LM Studio / Ollama)
        </label>
        <p className="hint">กด “เลือกโฟลเดอร์…” แล้วเลือกในหน้าต่างของระบบ</p>
      </div>
      {error && (
        <p className="note warm" role="alert">
          {error}
        </p>
      )}
      <div className="batch-actions">
        <button type="button" className="btn ghost" autoFocus onClick={onClose}>
          ยกเลิก
        </button>
        <button type="button" className="btn pri" disabled={isWaiting} onClick={grant}>
          เลือกโฟลเดอร์…
        </button>
      </div>
    </Dialog>
  );
}
