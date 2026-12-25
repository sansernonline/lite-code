import { useCallback, useEffect, useRef, useState } from "react";
import { chatStatus, finishItem, markChatSeen, resumeItem } from "../../core/status";
import { pendingSummary } from "../../core/status/pending";
import type { PendingDecision, WorkItem, WorkStatus } from "../../core/status/models";
import { liveCore } from "../app-source";
import { EXPIRED_FOLDERS, MOCK_AGENTS, PINNED_AND_OTHER, PROJECTS } from "../shell/mock-data";

declare global {
  interface Window {
    __mockStatus?: {
      set: (id: string, status: WorkStatus) => void;
      remove: (id: string) => void;
      finish: (id: string) => void;
    };
  }
}

const item = (id: string, status: WorkStatus, parentId: string | null = null): WorkItem => ({
  id,
  parentId,
  status,
  seenAt: null,
});

// No backend yet: the work tree starts from mock data (chats and their agents).
function initialItems(): WorkItem[] {
  if (liveCore()) return [];
  const chats = [...PROJECTS.flatMap((p) => p.chats), ...PINNED_AND_OTHER].map((c) => item(c.id, c.status));
  const agents = MOCK_AGENTS.flatMap((a) => a.statuses.map((s, n) => item(`${a.chatId}-w${n + 1}`, s, a.chatId)));
  return [...chats, ...agents];
}

export function useWork(decisions: PendingDecision[]) {
  const [items, setItems] = useState(initialItems);
  const [notices, setNotices] = useState<Record<string, string>>({});
  const viewing = useRef<string | null>(null);

  const view = useCallback((chatId: string | null) => {
    viewing.current = chatId;
    if (chatId) setItems((all) => markChatSeen(all, chatId, Date.now()));
  }, []);

  const finish = useCallback((id: string) => setItems((all) => finishItem(all, id, viewing.current, Date.now())), []);

  // Test-only hook, switched on by ?mock=status, to play events a backend will send later.
  useEffect(() => {
    if (new URLSearchParams(window.location.search).get("mock") !== "status") return;
    window.__mockStatus = {
      set: (id, status) => setItems((all) => all.map((i) => (i.id === id ? { ...i, status } : i))),
      remove: (id) => setItems((all) => all.filter((i) => i.id !== id)),
      finish,
    };
    return () => {
      delete window.__mockStatus;
    };
  }, [finish]);

  const resume = (chatId: string) => {
    const current = items.find((i) => i.id === chatId);
    if (!current) return;
    const result = resumeItem(current, EXPIRED_FOLDERS[chatId] ?? null);
    setItems((all) => all.map((i) => (i.id === chatId ? result.item : i)));
    setNotices(({ [chatId]: _old, ...rest }) => (result.message ? { ...rest, [chatId]: result.message } : rest));
  };

  const statusOf = (chatId: string) => chatStatus(items, chatId, pendingSummary(decisions, [chatId]).count);

  return { statusOf, view, resume, notices };
}
