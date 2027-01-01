/** Which turns the code left behind Mini Brain may add back to a question (FR-BRAIN-03, FR-CTX-17). */
import type { ContextOffer } from "../brain/brain";
import { tokensIn, tokensOfAll, USABLE_SHARE } from "../context/compaction/plan";
import { HISTORY_BUDGET, NOT_IN_SUMMARY, textOf, turnsOf } from "../context/select/select";
import type { CanonicalMessage } from "../schema/content";
import { assemble, type Asking, type Assembled } from "./assemble";
import { attachmentsOf } from "./attachments";

/** On top of the budget the code chose within; the core takes no more either (`brain/context.rs`). */
const EXTRA_BUDGET = HISTORY_BUDGET / 3;
const MAX_CHARS = 100;

export interface AddBack extends ContextOffer {
  /** `null`: what the code chose has to stand. */
  withTurns: (ids: readonly string[]) => Assembled | null;
}

const cut = (text: string) => [...text.replace(/\s+/g, " ").trim()].slice(0, MAX_CHARS).join("").trim();

/** The first words of a question and the names of its files, never what is in them. */
function wordsFor(question: CanonicalMessage) {
  const words = question.blocks.filter((b) => b.type !== "attachment");
  const names = attachmentsOf(question.blocks).map((file) => file.name);
  return [cut(textOf({ ...question, blocks: words })), cut(names.join(", "))].filter(Boolean).join(" · ");
}

const sizeOf = ({ messages, plan }: Assembled) =>
  tokensOfAll(messages.slice(plan?.count ?? 0)) + (plan?.saved ? tokensIn(plan.saved.summary) : 0);

/** `made` is `assemble(whole, asking)`. `null` when there is nothing to add, or no room for it. */
export function offerOf(whole: readonly CanonicalMessage[], asking: Asking, made: Assembled): AddBack | null {
  // A summary that is still to be made changes what fits.
  if (made.plan && !made.plan.saved) return null;
  const size = sizeOf(made);
  const room = asking.contextWindow === null ? Infinity : asking.contextWindow * USABLE_SHARE - size;
  const budget = Math.floor(Math.min(EXTRA_BUDGET, room));
  const questions = new Map(turnsOf(whole, asking.insertedId).map((turn) => [turn.id, turn.messages]));
  const turns = made.dropped
    .filter((turn) => turn.reason !== NOT_IN_SUMMARY && turn.tokens <= budget)
    .map(({ id, tokens }) => ({ id, words: wordsFor(questions.get(id)!.find((m) => m.id === id)!), tokens }))
    .reverse();
  if (!turns.length) return null;

  const withTurns = (ids: readonly string[]) => {
    const wider = assemble(whole, { ...asking, addBack: ids });
    const now = new Map(wider.messages.map((m) => [m.id, JSON.stringify(m.blocks)]));
    const isAllThere = made.messages.every((m) => now.get(m.id) === JSON.stringify(m.blocks));
    const isSameSummary = wider.plan?.saved?.id === made.plan?.saved?.id && !wider.plan === !made.plan;
    return isAllThere && isSameSummary && sizeOf(wider) - size <= budget ? wider : null;
  };
  return { turns, budget, withTurns };
}
