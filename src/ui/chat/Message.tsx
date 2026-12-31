import { memo } from "react";
import type { BrainAnswer, Branch } from "../../core/chat/history";
import type { CallView } from "../../core/tools/calls";
import { ToolCalls } from "../tools/ToolCalls";
import { AnswerActions, type AgainActions } from "./AnswerActions";
import { PlanCard, type PlanActions, type PlanCardView } from "./plan/PlanCard";
import { TERMS } from "../obs/format";
import { messageStats, type MessageStatus, type MessageUsage } from "./logic/message-stats";
import type { MoneySetting } from "./logic/currency";

export type ChatMessage =
  | {
      id: string;
      kind: "me";
      time: string;
      text: string;
      /** Names of what was attached. */
      files?: string[];
      /** What the model got instead. */
      sentText?: string;
    }
  | { id: string; kind: "switch"; text: string }
  | {
      id: string;
      kind: "ai";
      time: string;
      text: string;
      /** The tools the answer used, in order. */
      calls?: CallView[];
      /** The answer is a plan. */
      plan?: PlanCardView;
      modelLabel: string;
      usage?: MessageUsage;
      /** Mini Brain answered from memory; no other model was asked. */
      brainAnswer?: BrainAnswer;
      status: MessageStatus;
      /** The message is not sent yet: the user is choosing its words. */
      isAwaited?: boolean;
      /** What happened to an answer that did not finish. */
      notice?: string;
      /** The button beside the notice; `null` for none. */
      retryLabel?: string | null;
      /** Its question, when it can be answered again or has other answers. */
      again?: { questionId: string; canAsk: boolean; branch?: Branch };
    };

type Props = {
  message: ChatMessage;
  money: MoneySetting;
  onRetry: (id: string) => void;
  onGo?: (page: string) => void;
  planActions?: PlanActions;
  againActions?: AgainActions;
};

function MessageView({ message, money, onRetry, onGo, planActions, againActions }: Props) {
  if (message.kind === "switch") {
    return (
      <div className="sw-mark" role="note">
        {message.text}
      </div>
    );
  }
  if (message.kind === "me") {
    return (
      <div className="msg me">
        <div className="who">คุณ · {message.time}</div>
        {message.files && (
          <ul className="att" aria-label="ไฟล์ที่แนบ">
            {message.files.map((name, i) => (
              <li className="chip" key={i}>
                {name}
              </li>
            ))}
          </ul>
        )}
        <div className="bub">{message.text}</div>
        {message.sentText && (
          <details className="sentas">
            <summary>ส่งด้วยข้อความที่ปรับแล้ว — ดูข้อความที่โมเดลได้รับ</summary>
            {message.sentText}
          </details>
        )}
      </div>
    );
  }
  const stats = messageStats(message, money);
  const retryLabel = message.retryLabel === undefined ? "ลองต่อ" : message.retryLabel;
  return (
    <div className="msg">
      <div className="who">
        {message.modelLabel} · {message.time}
      </div>
      {message.calls?.length ? <ToolCalls calls={message.calls} onGo={onGo} /> : null}
      {(message.text || (message.status === "streaming" && !message.calls?.length)) && (
        <div className="bub" aria-busy={message.status === "streaming" || undefined}>
          {(message.text || (message.isAwaited ? "ยังไม่ได้ส่ง — รอคุณเลือกข้อความ" : "กำลังรอคำตอบ…"))
            .split("\n\n")
            .map((paragraph, i) => (
              <p key={i}>{paragraph}</p>
            ))}
        </div>
      )}
      {message.plan && planActions && <PlanCard plan={message.plan} actions={planActions} />}
      {/* While tools run and no words have come, the model's name is already above. */}
      {!(message.status === "streaming" && !message.text && message.calls?.length) && (
        <div className="meta" aria-label="สถิติข้อความ" title={TERMS}>
          {stats.text}
        </div>
      )}
      {stats.notice && (
        <div className="mnotice" role="note">
          <span>{stats.notice}</span>
          {retryLabel && (
            <button type="button" className="btn sm" onClick={() => onRetry(message.id)}>
              {retryLabel}
            </button>
          )}
        </div>
      )}
      {message.again && againActions && (
        <AnswerActions
          again={message.again}
          // One way to ask again is enough.
          canAsk={message.again.canAsk && !(stats.notice && retryLabel)}
          modelLabel={message.modelLabel}
          isBrainAnswer={!!message.brainAnswer}
          actions={againActions}
        />
      )}
    </div>
  );
}

// One <p> per paragraph: the browser re-lays out only the paragraph that grew while a reply streams.
// memo: a streaming reply re-renders only its own bubble, not the whole thread.
export const Message = memo(MessageView);
