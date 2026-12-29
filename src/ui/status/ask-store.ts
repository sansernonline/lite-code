import { useState } from "react";
import { approveBatch, decide } from "../../core/status/pending";
import type { PendingDecision, PendingOutcome } from "../../core/status/models";
import { liveCore } from "../app-source";
import { ASK_DECISIONS, ASK_TEXT } from "./ask-data";
import { useLiveAsk } from "./ask-store.live";

// Two windows share one list through localStorage; every decision re-reads it first (FR-STAT-04, TC-STAT-020).
const DECIDED_KEY = "ask.decided";
const AUDIT_KEY = "ask.audit";

type Decided = Record<string, Pick<PendingDecision, "resolvedAt" | "outcome">>;

// Stored text is outside input: anything unreadable counts as nothing decided yet.
function readDecided(): Decided {
  try {
    return JSON.parse(localStorage.getItem(DECIDED_KEY) ?? "{}") as Decided;
  } catch {
    return {};
  }
}

const withStored = (list: readonly PendingDecision[]): PendingDecision[] => {
  const decided = readDecided();
  return list.map((p) => (decided[p.id] && !p.resolvedAt ? { ...p, ...decided[p.id] } : p));
};

function save(list: readonly PendingDecision[]) {
  const decided: Decided = {};
  for (const p of list) if (p.resolvedAt) decided[p.id] = { resolvedAt: p.resolvedAt, outcome: p.outcome };
  localStorage.setItem(DECIDED_KEY, JSON.stringify(decided));
}

const titleOf = (id: string) => ASK_TEXT[id].title;

function usePreviewAsk() {
  const [decisions, setDecisions] = useState(() => withStored(ASK_DECISIONS));
  const [notice, setNotice] = useState<string[]>([]);

  const commit = (next: PendingDecision[], messages: string[]) => {
    save(next);
    setDecisions(next);
    setNotice(messages);
  };

  const decideOne = (id: string, outcome: PendingOutcome) => {
    const list = withStored(decisions);
    const result = decide(
      list.find((p) => p.id === id)!,
      outcome,
      Date.now(),
    );
    if (!result.ok) return commit(list, [`${titleOf(id)}: ${result.message}`]);
    commit(
      list.map((p) => (p.id === id ? result.decision : p)),
      [],
    );
  };

  const approveMany = (ids: string[]) => {
    const list = withStored(decisions);
    const result = approveBatch(list, ids, Date.now());
    const done = new Map(result.approved.map((p) => [p.id, p]));
    if (done.size) {
      const log = JSON.parse(localStorage.getItem(AUDIT_KEY) ?? "[]") as unknown[];
      localStorage.setItem(AUDIT_KEY, JSON.stringify([...log, result.audit]));
    }
    commit(
      list.map((p) => done.get(p.id) ?? p),
      [
        ...(done.size ? [`อนุมัติแล้ว ${done.size} รายการ — บันทึกไว้ในบันทึกกิจกรรม`] : []),
        ...result.alreadyDecided.map((d) => `${titleOf(d.id)}: ${d.message}`),
      ],
    );
  };

  // FR-FS-14 write queue: every id goes through decide(), so one decided elsewhere is skipped with its message.
  const decideMany = (ids: string[], outcome: PendingOutcome) => {
    const messages: string[] = [];
    const list = withStored(decisions).map((p) => {
      if (!ids.includes(p.id)) return p;
      const result = decide(p, outcome, Date.now());
      if (!result.ok) messages.push(`${titleOf(p.id)}: ${result.message}`);
      return result.ok ? result.decision : p;
    });
    commit(list, messages);
  };

  return {
    decisions,
    load: "ready" as const,
    reload: () => {},
    notice: notice.map((text) => ({ text })),
    noticeFor: () => notice.map((text) => ({ text })),
    clearNotice: () => setNotice([]),
    textOf: (id: string) => ASK_TEXT[id],
    decideOne,
    approveMany,
    decideMany,
  };
}

export const useAsk: () => ReturnType<typeof useLiveAsk> = liveCore() ? useLiveAsk : usePreviewAsk;
