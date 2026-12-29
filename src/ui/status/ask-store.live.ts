/** The app's requests: what core holds. A decision goes to core, and the list is read back from it. */
import { failureText } from "../tools/failure-text";
import { useMemo, useRef, useState } from "react";
import type { PendingOutcome } from "../../core/status/models";
import type { ApprovalScope } from "../../core/tools/commands";
import { appChats } from "../chat/live/chat-store";
import { useStore } from "../store";
import { decisionOf, effectOf, quotedTitle, visible, whyOf } from "../tools/request-view";
import { titleOf } from "../tools/RequestDetail";
import type { AskText, Notice } from "./ask-data";

/** How long the note about your own repeated press stays. */
const QUIET_MS = 6000;

type ChatNotice = Notice & { chatId?: string };

export function useLiveAsk() {
  const chats = appChats();
  const { pending, pendingLoad } = useStore(chats.tools.store);
  const { list } = useStore(chats.store);
  const [notices, setNotices] = useState<ChatNotice[]>([]);
  const lastId = useRef("");
  /** Decided from here, and those whose first decision core refused. */
  const sent = useRef(new Set<string>());
  const refused = useRef(new Set<string>());
  const decisions = useMemo(() => pending.map(decisionOf), [pending]);
  const chatName = (id: string) => quotedTitle(list.items.find((c) => c.id === id)?.title ?? "แชต");

  /** Only for a request still waiting. */
  const textOf = (id: string): AskText => {
    const request = pending.find((p) => p.pendingId === id)!;
    const job = chatName(request.conversationId);
    return { title: titleOf(request), agent: "โมเดลในแชต", job, say: effectOf(request), why: whyOf(request), request };
  };

  const addNotice = (next: ChatNotice) => setNotices((all) => [...all.filter((n) => n.text !== next.text), next]);

  const send = (id: string, outcome: PendingOutcome, scope: ApprovalScope) => {
    const request = pending.find((p) => p.pendingId === id);
    const isRepeat = sent.current.has(id);
    sent.current.add(id);
    const answer = outcome === "allow" ? chats.tools.approve(id, scope) : chats.tools.reject(id);
    // Core refuses a second decision and says when the first was (TC-TOOL-023).
    answer.catch((error) => {
      if (!request) return;
      const { conversationId: chatId, target } = request;
      if (isRepeat && !refused.current.has(id)) {
        const note = { chatId, text: failureText(error), isQuiet: true };
        addNotice(note);
        setTimeout(() => setNotices((all) => all.filter((n) => n !== note)), QUIET_MS);
        return;
      }
      refused.current.add(id);
      addNotice({
        chatId,
        text: `${titleOf(request)} ${visible(target)} ในแชต “${chatName(chatId)}”: ${failureText(error)}`,
      });
    });
  };
  const decideOne = (id: string, outcome: PendingOutcome, scope: ApprovalScope = "this_call") => {
    if (lastId.current !== id) setNotices([]);
    lastId.current = id;
    send(id, outcome, scope);
    // The card has often left before the second click of a double click, so that click is heard
    // wherever it lands and counts for this request only (TC-EASE-024).
    const onNextClick = (event: MouseEvent) => event.detail === 2 && send(id, outcome, scope);
    window.addEventListener("click", onNextClick, { once: true, capture: true });
  };
  const decideMany = (ids: string[], outcome: PendingOutcome) => {
    setNotices([]);
    ids.forEach((id) => send(id, outcome, "this_call"));
  };

  return {
    decisions,
    load: pendingLoad,
    reload: (): void => void chats.tools.refresh(),
    notice: notices,
    noticeFor: (chatId: string | null) => notices.filter((n) => n.chatId === chatId),
    clearNotice: () => setNotices([]),
    textOf,
    decideOne,
    approveMany: (ids: string[]) => decideMany(ids, "allow"),
    decideMany,
  };
}
