/** "ไม่ต้องถามเส้นทางนี้อีก" (TC-TOOL-010, D156): the user types the line; core asks again in its own box. */
import { failureText } from "./failure-text";
import { useState, type FormEvent } from "react";
import type { Rule } from "../../core/tools/commands";
import { appChats } from "../chat/live/chat-store";
import { Dialog } from "../connections/Dialog";
import { RuleList } from "./RuleList";

const KINDS: { kind: Rule["kind"]; label: string; hint: string }[] = [
  { kind: "path", label: "เส้นทางไฟล์", hint: "เส้นทางเต็มของโฟลเดอร์หรือไฟล์ เช่น C:\\งาน\\erp\\tests · ไม่รับ *" },
  { kind: "command", label: "คำสั่ง", hint: "พิมพ์เต็มบรรทัด หรือรูปที่ลงท้ายด้วย * เช่น npm test *" },
];

export function RuleDrawer({ onClose }: { onClose: () => void }) {
  const [kind, setKind] = useState<Rule["kind"]>("path");
  const [value, setValue] = useState("");
  const [error, setError] = useState("");
  const chosen = KINDS.find((k) => k.kind === kind)!;

  const add = (event: FormEvent) => {
    event.preventDefault();
    if (!value.trim()) return setError("พิมพ์เส้นทางหรือคำสั่งก่อน");
    setError("");
    appChats()
      .tools.addRule({ kind, value })
      .then(() => setValue(""))
      .catch((failure) => setError(failureText(failure)));
  };

  return (
    <Dialog title="ปิดคำถามนี้เฉพาะเส้นทางนี้" onClose={onClose} isDrawer>
      <p className="hint">
        ปิดคำถามได้เฉพาะรายเส้นทาง และต้องพิมพ์เส้นทางเองด้วยมือ — ปิดทั้งหมดในครั้งเดียวไม่มีให้ทำ
      </p>
      <form className="r14-form" onSubmit={add}>
        <div className="seg" role="group" aria-label="ชนิดรายการ">
          {KINDS.map((k) => (
            <button key={k.kind} type="button" aria-pressed={k.kind === kind} onClick={() => setKind(k.kind)}>
              {k.label}
            </button>
          ))}
        </div>
        <div className="fld">
          <label htmlFor="rule-value">{chosen.label}ที่ไม่ต้องถาม</label>
          <input
            id="rule-value"
            className="inp mono"
            autoComplete="off"
            spellCheck={false}
            value={value}
            onChange={(e) => setValue(e.target.value)}
          />
          <p className="hint">{chosen.hint}</p>
        </div>
        <button type="submit" className="btn sm">
          เพิ่มรายการ
        </button>
      </form>
      {error && (
        <p className="note warm" role="alert">
          {error}
        </p>
      )}
      <p className="note warm">ระบบจะไม่เติมเส้นทางให้เอง และจะไม่มีปุ่ม “ปิดการถามทั้งหมด” ให้กด</p>
      <RuleList />
    </Dialog>
  );
}
