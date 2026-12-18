import { messageStats, type MessageStatus, type MessageUsage } from "./logic/message-stats";
import type { MoneySetting } from "./logic/currency";

export type ChatMessage =
  | { id: string; kind: "me"; time: string; text: string }
  | { id: string; kind: "switch"; text: string }
  | {
      id: string;
      kind: "ai";
      time: string;
      text: string;
      modelLabel: string;
      usage: MessageUsage;
      status: MessageStatus;
    };

type Props = { message: ChatMessage; money: MoneySetting; onRetry: (id: string) => void };

export function Message({ message, money, onRetry }: Props) {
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
        <div className="bub">{message.text}</div>
      </div>
    );
  }
  const stats = messageStats(message, money);
  return (
    <div className="msg">
      <div className="who">
        {message.modelLabel} · {message.time}
      </div>
      <div className="bub">{message.text}</div>
      <div className="meta" aria-label="สถิติข้อความ">
        {stats.text}
      </div>
      {stats.notice && (
        <div className="mnotice" role="note">
          <span>{stats.notice}</span>
          <button type="button" className="btn sm" onClick={() => onRetry(message.id)}>
            ลองต่อ
          </button>
        </div>
      )}
    </div>
  );
}
