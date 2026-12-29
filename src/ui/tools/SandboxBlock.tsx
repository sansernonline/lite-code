/** The sandbox of this machine: its state, what setting it up changes, and the two ways to do it. */
import { failureText } from "./failure-text";
import { useEffect, useState } from "react";
import type { SetupInfo } from "../../core/tools/commands";
import { appChats } from "../chat/live/chat-store";
import { useStore } from "../store";

function CommandLine({ name, line }: { name: string; line: string }) {
  const [isCopied, setIsCopied] = useState(false);
  const copy = () => void navigator.clipboard.writeText(line).then(() => setIsCopied(true));
  return (
    <div className="r14-cmd">
      <pre className="pre">{line}</pre>
      <button type="button" className="btn sm" aria-label={`คัดลอกคำสั่ง${name}`} onClick={copy}>
        {isCopied ? "คัดลอกแล้ว" : "คัดลอก"}
      </button>
    </div>
  );
}

export function SandboxBlock() {
  const { store, loadTools, sandboxSetupInfo, setUpSandbox } = appChats().tools;
  const sandbox = useStore(store).chats.new?.sandbox;
  const [info, setInfo] = useState<SetupInfo | null>(null);
  const [isRunning, setIsRunning] = useState(false);
  const [error, setError] = useState("");
  const show = (failure: unknown) => setError(failureText(failure));

  useEffect(() => {
    const read = () => {
      void loadTools().catch(() => {}); // the page says so
      sandboxSetupInfo().then(setInfo).catch(show);
    };
    read();
    // The command may have been run in a terminal meanwhile.
    window.addEventListener("focus", read);
    return () => window.removeEventListener("focus", read);
  }, []);

  const setUp = () => {
    setError("");
    setIsRunning(true);
    setUpSandbox()
      .catch(show)
      .finally(() => setIsRunning(false));
  };

  const isOff = sandbox?.state === "unavailable";
  const isMendable = isOff && !!info?.helps;
  const commands = info?.commands;

  return (
    <section className="card r14-sbx" aria-label="กล่องจำกัดสิทธิ์ของ Windows">
      <p>
        <b>กล่องจำกัดสิทธิ์ของ Windows</b>{" "}
        {sandbox && <span className={`chip ${isOff ? "w" : "g"}`}>{isOff ? "ยังใช้ไม่ได้" : "พร้อมใช้"}</span>}
      </p>
      {/* Where setup is the remedy it is right below, so only the other causes say what to do. */}
      {sandbox?.state === "unavailable" && (
        <p className="note warm">
          {sandbox.reason}
          {info && !info.helps && ` · ${sandbox.remedy}`}
        </p>
      )}
      <p className="hint r14-flat">
        คำสั่งและการเขียนไฟล์ของผู้ช่วยทำงานในกล่องนี้ ถ้ายังใช้ไม่ได้ จะอ่านไฟล์ได้อย่างเดียว
      </p>
      {isMendable && commands && (
        <button type="button" className="btn pri" disabled={isRunning} onClick={setUp}>
          ตั้งค่ากล่องจำกัดสิทธิ์
        </button>
      )}
      {info?.refusal && <p className="note warm">{info.refusal}</p>}
      {error && (
        <p className="note warm" role="alert">
          {error}
        </p>
      )}
      {info && (
        <>
          <p className="sect">การตั้งค่าเปลี่ยนอะไรบนเครื่องนี้</p>
          <ul className="r14-changes">
            {info.changes.map(([what, how]) => (
              <li key={what}>
                <b>{what}</b> — {how}
              </li>
            ))}
          </ul>
        </>
      )}
      {isMendable && commands && (
        <>
          <p className="hint r14-flat">หรือวางคำสั่งนี้ใน PowerShell เอง</p>
          <CommandLine name="ตั้งค่า" line={commands.setup} />
        </>
      )}
      {info && (
        <>
          <p className="sect">วิธีเลิกใช้</p>
          <p className="hint r14-flat">
            การเลิกใช้ลบผู้ใช้ กฎไฟร์วอลล์ โฟลเดอร์ใน ProgramData และสิทธิ์ที่เพิ่มไว้ (Windows
            จะขอสิทธิ์ผู้ดูแลอีกครั้ง) ไฟล์ที่ถูกเปลี่ยนชื่อไว้ยังอยู่ในชื่อใหม่
          </p>
          {info.uninstallRefusal && <p className="note warm">{info.uninstallRefusal}</p>}
          {commands && <CommandLine name="เลิกใช้" line={commands.uninstall} />}
        </>
      )}
    </section>
  );
}
