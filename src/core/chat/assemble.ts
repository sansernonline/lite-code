/** A chat as it goes to a model: the older turns that matter, and a summary where the window needs one. */
import { planCompaction, readBefore, tokensIn, type Compaction, type CompactionPlan } from "../context/compaction/plan";
import { dropTurns, HISTORY_BUDGET, NOT_IN_SUMMARY, turnsOf, type DroppedTurn } from "../context/select/select";
import type { CanonicalMessage } from "../schema/content";
import { sized } from "./attachments";

export interface Asking {
  contextWindow: number | null;
  /** The words the older turns are compared with. */
  question: string;
  compactions: readonly Compaction[];
  /** Messages whose turns always go. */
  keep: readonly string[];
  /** A plan put in for this send only, which stays with the message after it. */
  insertedId?: string;
  /** Turns that go although the code left them behind. */
  addBack?: readonly string[];
}
export interface Assembled {
  /** Ends with the question; what a saved summary stands for is still among them. */
  messages: CanonicalMessage[];
  dropped: DroppedTurn[];
  plan: CompactionPlan | null;
}

/** `whole` ends with the turn that is asked. Turns are chosen first; only what is left has to fit the window. */
export function assemble(whole: readonly CanonicalMessage[], asking: Asking): Assembled {
  const { contextWindow, question, compactions, keep, insertedId, addBack = [] } = asking;
  const at = new Map(whole.map((m, i) => [m.id, i]));
  const covers = (c: Compaction, id: string) => at.get(id)! <= (at.get(c.throughMessageId) ?? -1);
  /** Not one made without a turn that has to be sent. */
  const usableWith = (ids: readonly string[]) =>
    compactions.filter((c) => !ids.some((id) => c.without?.includes(id) && covers(c, id)));

  const usable = usableWith(keep);
  const all = sized(whole, contextWindow, usable);
  const before = planCompaction(all, contextWindow, usable, insertedId);
  // Also when the turns after it do not all fit: fewer of them go.
  const start = before?.saved ?? before?.base;
  const count = readBefore(all, before);
  const summed = turnsOf(all.slice(0, count), insertedId);
  const older = turnsOf(all.slice(count), insertedId).slice(0, -1);
  const unsent = dropTurns(older, {
    question,
    budget: HISTORY_BUDGET - (start ? tokensIn(start.summary) : 0),
    keep: new Set(keep),
    hasFirst: !start,
  }).filter((turn) => !addBack.includes(turn.id));

  const unsentIds = new Set(unsent.map((t) => t.id));
  const sentTurns = older.filter((t) => !unsentIds.has(t.id));
  const leftOut = new Set(older.flatMap((t) => (unsentIds.has(t.id) ? t.messages.map((m) => m.id) : [])));
  // Sized again from the start: what is left out needs no room.
  const messages = leftOut.size
    ? sized(
        whole.filter((m) => !leftOut.has(m.id)),
        contextWindow,
        start ? [start] : usable,
      )
    : all;
  // As one of the user's, which is used also when what it stands for would fit: nothing was picked from that.
  const usableNow = start ? [{ ...start, isByUser: true }] : usableWith(sentTurns.map((t) => t.id));
  const plan = planCompaction(messages, contextWindow, usableNow, insertedId);

  const summary = plan?.saved ?? plan?.base;
  const isInSummary = (id: string) => !!summary && covers(summary, id) && !summary.without?.includes(id);
  const behind = summed.map(({ id, tokens }) => ({ id, tokens, reason: NOT_IN_SUMMARY }));
  return { messages, dropped: [...behind, ...unsent].filter((t) => !isInSummary(t.id)), plan };
}
