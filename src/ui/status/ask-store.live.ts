/** The app's requests: what core holds. A decision goes to core, and the list is read back from it. */
import { useMemo, useRef, useState } from "react";
import type { PendingOutcome } from "../../core/status/models";
import type { ApprovalScope } from "../../core/tools/commands";
import { appChats } from "../chat/live/chat-store";
import { useStore } from "../store";
import { markSent } from "../tools/press-guard";
import { decisionOf, visible, whyOf } from "../tools/request-view";
import { titleOf } from "../tools/RequestDetail";
import type { AskText } from "./ask-data";

export function useLiveAsk() {
  const chats = appChats();
  const { pending } = useStore(chats.tools.store);
  const { list } = useStore(chats.store);
  const [notices, setNotices] = useState<{ chatId: string; text: string }[]>([]);
  const lastId = useRef("");
  const decisions = useMemo(() => pending.map(decisionOf), [pending]);
  const notice = useMemo(() => notices.map((n) => n.text), [notices]);
  const chatName = (id: string) => visible(list.items.find((c) => c.id === id)?.title ?? "แชต");

  /** Only for a request still waiting. */
  const textOf = (id: string): AskText => {
    const request = pending.find((p) => p.pendingId === id)!;
    const job = chatName(request.conversationId);
    return { title: titleOf(request), agent: "โมเดลในแชต", job, say: "", why: whyOf(request), request };
  };

  const send = (id: string, outcome: PendingOutcome, scope: ApprovalScope) => {
    const request = pending.find((p) => p.pendingId === id);
    markSent(id);
    const sent = outcome === "allow" ? chats.tools.approve(id, scope) : chats.tools.reject(id);
    // A repeat is refused by core with the time of the first answer (TC-TOOL-023).
    sent.catch((error) => {
      if (!request) return;
      const { conversationId: chatId, target } = request;
      const text = `${titleOf(request)} ${visible(target)} ในแชต “${chatName(chatId)}”: ${error}`;
      setNotices((all) => [...all.filter((n) => n.text !== text), { chatId, text }]);
    });
  };
  const decideOne = (id: string, outcome: PendingOutcome, scope: ApprovalScope = "this_call") => {
    if (lastId.current !== id) setNotices([]);
    lastId.current = id;
    send(id, outcome, scope);
  };
  const decideMany = (ids: string[], outcome: PendingOutcome) => {
    setNotices([]);
    ids.forEach((id) => send(id, outcome, "this_call"));
  };

  return {
    decisions,
    notice,
    noticeFor: (chatId: string | null) => notices.filter((n) => n.chatId === chatId).map((n) => n.text),
    clearNotice: () => setNotices([]),
    textOf,
    decideOne,
    approveMany: (ids: string[]) => decideMany(ids, "allow"),
    decideMany,
  };
}
