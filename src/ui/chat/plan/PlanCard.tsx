/** A plan in the chat (mockup round 23, `.ag-card`). */
import { visible } from "../../tools/request-view";
import { ChatIcon } from "../chat-icons";

export interface PlanCardView {
  id: string;
  title: string;
  goal: string;
  rev: number;
  stepCount: number;
  fileCount: number;
  /** `old`: a newer revision took its place. */
  state: "open" | "approved" | "old";
  commentCount: number;
  /** The length of the whole plan, for the size of the chat. */
  chars: number;
}
export interface PlanActions {
  onRead: (planId: string) => void;
  onApprove: (planId: string) => void;
}

const CHIP = {
  open: { text: "รอคุณตรวจ", tone: "w" },
  approved: { text: "อนุมัติแล้ว", tone: "g" },
  old: { text: "รุ่นเก่า", tone: "" },
};

export function PlanCard({ plan, actions }: { plan: PlanCardView; actions: PlanActions }) {
  const { id, title, goal, rev, stepCount, fileCount, state, commentCount } = plan;
  const files = fileCount ? `จะแก้ ${fileCount} ไฟล์` : "ไม่แก้ไฟล์";
  return (
    <div className="ag-card" role="group" aria-label={`แผน รุ่น ${rev}: ${visible(title)}`}>
      <div className="ag-ch">
        <span className="ic">
          <ChatIcon name="doc" />
        </span>
        <div>
          <b>{visible(title)}</b>
          <small>
            แผน · รุ่น {rev} · {stepCount} ขั้น · {files}
          </small>
        </div>
        <span className={`chip ${CHIP[state].tone}`}>{CHIP[state].text}</span>
      </div>
      <p>{visible(goal)}</p>
      <div className="row">
        <button type="button" className="btn" onClick={() => actions.onRead(id)}>
          {state === "open" ? "อ่านและแสดงความเห็น" : "อ่านแผน"}
        </button>
        {state === "open" && (
          <button type="button" className="btn pri" onClick={() => actions.onApprove(id)}>
            ดำเนินการต่อ
          </button>
        )}
        {state === "open" && commentCount > 0 && (
          <span className="hint">มีความเห็นของคุณ {commentCount} ข้อในแผนนี้</span>
        )}
      </div>
    </div>
  );
}
