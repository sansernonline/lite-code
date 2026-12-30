import { useState } from "react";
import { exportAll, importArchive, type ImportMode } from "../../core/data/export/archive";
import { appCore } from "../../core/providers/connections/tauri-client";
import type { Invoke } from "../../core/secrets";
import { liveCore } from "../app-source";
import { appChats } from "../chat/live/chat-store";

/** "ข้อมูลของฉัน" on the settings page (FR-DATA-02). */
export function DataCard() {
  const [message, setMessage] = useState("");
  const [isBusy, setIsBusy] = useState(false);

  const run = async (work: (invoke: Invoke) => Promise<string>) => {
    const core = appCore();
    if (!core) return setMessage("ใช้ได้ในแอปบนเครื่องเท่านั้น");
    setIsBusy(true);
    setMessage("");
    setMessage(await work(core.invoke));
    setIsBusy(false);
  };

  /** Running answers are stopped and stored before the data under them changes. */
  const bringIn = (mode: ImportMode) =>
    run(async (invoke) => {
      const chats = liveCore() ? appChats() : undefined;
      await chats?.pause();
      try {
        return await importArchive(invoke, mode);
      } finally {
        chats?.resume();
      }
    });

  return (
    <>
      <p className="sect">ข้อมูลของฉัน</p>
      <div className="card">
        <div className="fields">
          <div className="fld">
            <div>
              <button type="button" className="btn" disabled={isBusy} onClick={() => run(exportAll)}>
                ส่งออกข้อมูลของฉันทั้งหมด
              </button>
            </div>
            <p className="hint">
              ได้ไฟล์เดียวที่<b>ไม่เข้ารหัส</b> มีประวัติแชตทั้งหมด · <b>ไม่รวมกุญแจบัญชี</b> ·
              เก็บให้ปลอดภัยเหมือนเอกสารลับ
            </p>
          </div>
          <div className="fld">
            <div>
              <button type="button" className="btn" disabled={isBusy} onClick={() => bringIn("merge")}>
                นำเข้าเพิ่มจากไฟล์
              </button>{" "}
              <button type="button" className="btn danger" disabled={isBusy} onClick={() => bringIn("replace")}>
                นำเข้าแทนที่ทั้งหมด
              </button>
            </div>
            <p className="hint">
              “เพิ่ม” เก็บของเดิมไว้ · “แทนที่” ลบแชต ความจำ และการเชื่อมต่อเดิมก่อน และถามยืนยันอีกครั้ง
            </p>
          </div>
        </div>
        {message && (
          <p className="note" role="status">
            {message}
          </p>
        )}
      </div>
    </>
  );
}
