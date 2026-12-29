import type { PendingDecision, PendingOutcome } from "../../core/status/models";
import { waitingSeconds } from "../../core/status/pending";
import { Icon } from "../shell/icons";
import { ignoreRepeat, usePressGuard } from "../tools/press-guard";
import { formatWait, RequestDetail, RequestWhy, riskText, useNow } from "../tools/RequestDetail";
import { MORE_BELOW, useMoreBelow } from "../tools/use-more-below";
import { useFocusNext } from "../tools/use-focus-next";
import type { AskText } from "./ask-data";

type Props = {
  requests: PendingDecision[];
  textOf: (id: string) => AskText;
  onDecide: (id: string, outcome: PendingOutcome) => void;
  onGo: (page: string) => void;
};

// Mockup round 23 (r16 ZEN_DECOR): the oldest waiting request of this chat, the rest one click away on the ask page.
export function ApprovalCard({ requests, textOf, onDecide, onGo }: Props) {
  const focusNext = useFocusNext(requests.map((p) => p.id));
  const now = useNow();
  const [first, ...others] = requests;
  const { accepts, notReady } = usePressGuard(first?.id ?? "");
  const { boxRef, onScroll, isMore } = useMoreBelow<HTMLPreElement>();
  if (!first) return null;
  const { title, job, say, why, request } = textOf(first.id);
  const decide = (outcome: PendingOutcome, event: { detail: number }) => {
    // Only the app's requests run something; the preview's are samples.
    if (request && !accepts(event)) return;
    focusNext(first.id);
    onDecide(first.id, outcome);
  };
  return (
    <div
      // A new request gets new buttons, so the focus never carries over to it.
      key={first.id}
      onKeyDown={ignoreRepeat}
      className={request ? "zen-apv r14-full" : "zen-apv"}
      role="group"
      aria-label="คำขออนุญาต"
      data-request={first.id}
      tabIndex={-1}
    >
      <Icon name="safe" />
      <div>
        <b>{title}</b>
        <small>
          {request ? `${riskText(request)} · ${formatWait(waitingSeconds(first, now))}` : job}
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
      {isMore && <span className="chip w">{MORE_BELOW}</span>}
      <button type="button" className="btn sm" aria-disabled={request && notReady} onClick={(e) => decide("deny", e)}>
        ไม่อนุญาต
      </button>
      <button
        type="button"
        className="btn pri sm"
        aria-disabled={request && notReady}
        onClick={(e) => decide("allow", e)}
      >
        อนุญาต
      </button>
      {request && (
        <div className="r14-detail">
          <p>{say}</p>
          <RequestDetail request={request} argsBox={{ boxRef, onScroll }} />
          <RequestWhy why={why} request={request} />
        </div>
      )}
    </div>
  );
}
