import type { PendingDecision, PendingOutcome } from "../../core/status/models";
import type { AskText } from "../status/ask-data";
import { liveCore } from "../app-source";
import type { MoneySetting } from "./logic/currency";
import { LiveChat } from "./live/LiveChat";
import { PreviewChat } from "./PreviewChat";
import type { Notice } from "../status/ask-data";

/** Asked of a chat from another page: ask its last question again, or show its models. */
export type ChatIntent = "retry" | "model";

export type ChatPageProps = {
  chatId: string | null;
  money: MoneySetting;
  requests: PendingDecision[];
  textOf: (id: string) => AskText;
  /** Why core refused an answer to a request. */
  askNotice: Notice[];
  onDecide: (id: string, outcome: PendingOutcome) => void;
  onGo: (page: string) => void;
  onOpenChat: (id: string) => void;
  intent?: ChatIntent | null;
  onIntentDone?: () => void;
};

export const ChatPage = (props: ChatPageProps) => (liveCore() ? <LiveChat {...props} /> : <PreviewChat {...props} />);
