/** What keeps the tools of this chat from working, and the one click that leads to the fix. */
import { useEffect } from "react";
import { appLog } from "../app-log";
import { appChats } from "../chat/live/chat-store";
import { useStore } from "../store";

/** These work inside a granted folder. */
const IN_FOLDER = ["builtin:fs", "builtin:shell", "builtin:code"];

export function ToolsNotice({ chatId, onGo }: { chatId: string | null; onGo: (page: string) => void }) {
  const { store, loadTools, loadGrants } = appChats().tools;
  const { chats, grants } = useStore(store);
  const list = chats[chatId ?? "new"];
  const read = () => {
    const failed = (error: unknown) => appLog.error("tools not read", { code: String(error) });
    loadTools(chatId ?? undefined).catch(failed);
    loadGrants(chatId ?? undefined).catch(failed);
  };
  useEffect(read, [chatId]);

  if (!list?.tools.some((g) => g.enabled && IN_FOLDER.includes(g.toolKey))) return null;
  const hasFolder = grants?.some((g) => g.status === "active" && (!g.conversationId || g.conversationId === chatId));
  return (
    <>
      {list.sandbox?.state === "unavailable" && (
        <div className="note warm cnote" role="status">
          <span>
            กล่องจำกัดสิทธิ์ใช้ไม่ได้ จึงอ่านไฟล์ได้อย่างเดียว เขียนไฟล์และรันคำสั่งไม่ได้ — {list.sandbox.reason} ·{" "}
            {list.sandbox.remedy}
          </span>{" "}
          <button type="button" className="btn sm" onClick={() => onGo("safe")}>
            ไปตั้งค่า
          </button>{" "}
          <button type="button" className="btn sm" onClick={read}>
            ตรวจอีกครั้ง
          </button>
        </div>
      )}
      {grants && !hasFolder && (
        <div className="note warm cnote" role="status">
          <span>ยังไม่ได้ให้สิทธิ์โฟลเดอร์ เครื่องมือจึงอ่าน เขียน หรือรันคำสั่งไม่ได้</span>{" "}
          <button type="button" className="btn sm" onClick={() => onGo("files")}>
            ให้สิทธิ์โฟลเดอร์
          </button>
        </div>
      )}
    </>
  );
}
