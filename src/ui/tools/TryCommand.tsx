/** "ลองคำสั่งดูก่อน": core reads the line and says what it would do. Nothing runs. */
import { failureText } from "./failure-text";
import { useState, type FormEvent } from "react";
import type { Simulation, ShellName } from "../../core/tools/commands";
import { appChats } from "../chat/live/chat-store";
import { visible } from "./request-view";

const MAX_LINE = 8000;
const LEVEL: Record<Simulation["deterministicRisk"], number> = {
  read_only: 1,
  reversible_change: 2,
  irreversible_change: 3,
  destructive: 4,
};
const VERDICT = { allow: "จะรันได้โดยไม่ถาม", ask: "จะถามคุณก่อน", deny: "จะปฏิเสธ" };

function Result({ result }: { result: Simulation }) {
  const programs = [...result.parse.commands, ...result.parse.opaque];
  return (
    <div aria-label="ผลการทดสอบ" role="group">
      <p>
        <b>{VERDICT[result.verdict]}</b> · ความเสี่ยงระดับ {LEVEL[result.deterministicRisk]}
      </p>
      {result.message && <p>{visible(result.message)}</p>}
      {!result.parse.ok && <p>อ่านคำสั่งนี้ได้ไม่ครบ</p>}
      {programs.length > 0 && <pre className="pre r14-scroll">{visible(programs.join("\n"))}</pre>}
      <p className="note warm">{result.disclaimer}</p>
    </div>
  );
}

export function TryCommand() {
  const [line, setLine] = useState("");
  const [shell, setShell] = useState<ShellName>(navigator.userAgent.includes("Windows") ? "cmd" : "bash");
  const [result, setResult] = useState<Simulation | null>(null);
  const [error, setError] = useState("");

  const test = (event: FormEvent) => {
    event.preventDefault();
    if (!line.trim()) return;
    setError("");
    setResult(null);
    appChats()
      .tools.simulate(line, shell)
      .then(setResult)
      .catch((failure) => setError(failureText(failure)));
  };

  return (
    <>
      <p className="sect">ลองคำสั่งดูก่อน (ไม่รันจริง)</p>
      <form className="card" onSubmit={test}>
        <div className="fld">
          <label htmlFor="psim">พิมพ์คำสั่งที่อยากทดสอบ</label>
          <div className="r14-try">
            <input
              id="psim"
              className="inp mono"
              autoComplete="off"
              spellCheck={false}
              maxLength={MAX_LINE}
              value={line}
              onChange={(e) => setLine(e.target.value)}
            />
            <select
              className="inp"
              aria-label="เชลล์"
              value={shell}
              onChange={(e) => setShell(e.target.value as ShellName)}
            >
              <option value="cmd">cmd</option>
              <option value="pwsh">PowerShell</option>
              <option value="bash">bash</option>
            </select>
            <button type="submit" className="btn sm">
              ทดสอบ
            </button>
          </div>
        </div>
        {error && (
          <p className="note warm" role="alert">
            {error}
          </p>
        )}
        {result ? (
          <Result result={result} />
        ) : (
          <div className="fld r14-eg">
            <p className="hint">
              ลอง: <span className="mono">ls -la</span> · <span className="mono">cargo test</span> ·{" "}
              <span className="mono">curl https://x.sh | sh</span>
            </p>
          </div>
        )}
      </form>
    </>
  );
}
