/** "เครื่องมือของแชตนี้" (FR-TOOL-11, mockup round 23): a switch per group and what its schemas cost. */
import { failureText } from "./failure-text";
import { useEffect, useState } from "react";
import type { ToolGroup } from "../../core/tools/commands";
import { appChats } from "../chat/live/chat-store";
import { useStore } from "../store";

const GROUP: Record<string, string> = {
  "builtin:fs": "อ่าน/เขียนไฟล์",
  "builtin:shell": "รันคำสั่ง",
  "builtin:web": "เปิดหน้าเว็บ",
  "builtin:code": "รันโปรแกรม",
};

const asks = (functions: ToolGroup["functions"]) =>
  functions.every((f) => f.policy === "allow_always") ? "อนุมัติอัตโนมัติ" : "ถามทุกครั้ง";

function policyText({ functions }: ToolGroup) {
  const reading = functions.filter((f) => !f.changes);
  const changing = functions.filter((f) => f.changes);
  if (reading.length && changing.length) return `อ่าน: ${asks(reading)} · เขียน: ${asks(changing)}`;
  return asks(functions);
}

export function ToolSwitches({ chatId, onGo }: { chatId: string; onGo: (page: string) => void }) {
  const { store, loadTools, setTool } = appChats().tools;
  const list = useStore(store).chats[chatId || "new"];
  const [error, setError] = useState("");
  const show = (failure: unknown) => setError(failureText(failure));
  useEffect(() => void loadTools(chatId || undefined).catch(show), [chatId]);

  const total = list?.tools.filter((g) => g.enabled).reduce((n, g) => n + g.schemaTokens, 0) ?? 0;
  return (
    <details className="fold">
      <summary>เครื่องมือของแชตนี้</summary>
      {list?.tools.map((group) => (
        <div key={group.toolKey} className="tog">
          <div>
            <b>{GROUP[group.toolKey] ?? group.toolKey}</b>
            <small>
              schema {group.schemaTokens} โทเค็น · {policyText(group)}
            </small>
          </div>
          <button
            type="button"
            role="switch"
            className="sw"
            aria-checked={group.enabled}
            aria-label={GROUP[group.toolKey] ?? group.toolKey}
            disabled={!chatId}
            onClick={() => setTool(chatId, group.toolKey, !group.enabled).then(() => setError(""), show)}
          />
        </div>
      ))}
      {list && <p className="hint r14-flat">Schema ที่เปิด: {total} โทเค็น</p>}
      {list && (
        <p className="hint r14-flat">
          schema = คำอธิบายเครื่องมือที่ส่งให้โมเดลทุกครั้ง · โทเค็น = หน่วยนับข้อความของโมเดล
        </p>
      )}
      {!chatId && <p className="hint">ส่งข้อความแรกของแชตก่อน จึงปิดเปิดเครื่องมือของแชตนี้ได้</p>}
      {error && (
        <p className="note warm" role="alert">
          {error}
        </p>
      )}
      <button type="button" className="btn sm ghost" onClick={() => onGo("policy")}>
        ตั้งนโยบายการอนุมัติ
      </button>
    </details>
  );
}
