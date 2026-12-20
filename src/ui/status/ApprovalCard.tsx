import type { PendingDecision, PendingOutcome } from "../../core/status/models";
import { Icon } from "../shell/icons";
import { ASK_TEXT } from "./ask-data";

type Props = {
  requests: PendingDecision[];
  onDecide: (id: string, outcome: PendingOutcome) => void;
  onGo: (page: string) => void;
};

// Mockup round 23 (r16 ZEN_DECOR): the oldest waiting request of this chat, the rest one click away on the ask page.
export function ApprovalCard({ requests, onDecide, onGo }: Props) {
  const [first, ...others] = requests;
  if (!first) return null;
  const text = ASK_TEXT[first.id];
  return (
    <div className="zen-apv" role="group" aria-label="คำขออนุญาต">
      <Icon name="safe" />
      <div>
        <b>{text.title}</b>
        <small>
          {text.job}
          {others.length > 0 && (
            <>
              {" "}
              · ยังมีอีก {others.length} คำขอ{" "}
              <button type="button" className="lnk" onClick={() => onGo("ask")}>
                ดูทั้งหมด
              </button>
            </>
          )}
        </small>
      </div>
      <button type="button" className="btn sm" onClick={() => onDecide(first.id, "deny")}>
        ไม่อนุญาต
      </button>
      <button type="button" className="btn pri sm" onClick={() => onDecide(first.id, "allow")}>
        อนุญาต
      </button>
    </div>
  );
}
