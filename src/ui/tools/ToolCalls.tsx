/** What an answer called, and what came back. A result is outside text: shown as text, never markup. */
import type { CallState, CallView } from "../../core/tools/calls";
import { Args } from "./Args";
import { toolLabel, visible } from "./request-view";

const STATE: Record<CallState, { text: string; tone: string }> = {
  open: { text: "กำลังทำ", tone: "" },
  lost: { text: "ไม่มีผลลัพธ์", tone: "w" },
  waiting: { text: "รออนุญาต", tone: "w" },
  done: { text: "เสร็จ", tone: "g" },
  refused: { text: "ไม่ได้ทำ", tone: "w" },
  failed: { text: "ล้มเหลว", tone: "r" },
};
// Written by run-call at the end of a result core cut.
const CUT = "(ผลยาวเกินเพดาน จึงถูกตัด)";

function Call({ call }: { call: CallView }) {
  const state = STATE[call.state];
  return (
    <details className="why r14-call">
      <summary>
        <span className="t">
          {visible(toolLabel(call.name))} <span className="mono">{visible(subjectOf(call.args))}</span>
        </span>
        <span className={`chip ${state.tone}`}>{state.text}</span>
        {call.result?.endsWith(CUT) && <span className="chip">ผลถูกตัด</span>}
      </summary>
      <div className="wb">
        <p className="hint">สิ่งที่เรียก</p>
        <Args args={call.args} />
        {call.result !== undefined && (
          <>
            <p className="hint">ผลที่ได้</p>
            <pre className="pre r14-scroll">{visible(call.result)}</pre>
          </>
        )}
      </div>
    </details>
  );
}

function subjectOf(args: unknown) {
  const { path, command, url } = (args ?? {}) as Record<string, unknown>;
  // Strings only: `String()` of a model's object can throw.
  return [path, command, url].find((value) => typeof value === "string") ?? "";
}

export const ToolCalls = ({ calls }: { calls: CallView[] }) => (
  <div className="r14-calls" aria-label="การใช้เครื่องมือ" role="group">
    {calls.map((call) => (
      <Call key={call.callId} call={call} />
    ))}
  </div>
);
