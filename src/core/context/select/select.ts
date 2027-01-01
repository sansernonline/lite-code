/** Which older turns of a chat go with a question (FR-CTX-17). Messages are only pointed at, never changed. */
import { RESUME_TEXT } from "../../chat/history";
import type { CanonicalMessage } from "../../schema/content";
import type { ContextItem } from "../../schema/context-item";
import { SUMMARY_ID, tokensOfAll, turnStarts } from "../compaction/plan";
import { wordsOf } from "../ledger/ledger";

/** Estimated tokens of history; a chat within it is sent whole. */
export const HISTORY_BUDGET = 12_000;
const LATEST_TURNS = 3;

/** A question with everything that came of it, so a tool's result never loses its call. */
export interface Turn {
  /** Of its question. */
  id: string;
  messages: CanonicalMessage[];
  tokens: number;
}
export interface DroppedTurn {
  id: string;
  tokens: number;
  /** For the user. */
  reason: string;
}

const NOTHING_SHARED = "ไม่มีเนื้อหาตรงกับคำถาม";
const NO_ROOM = "ใส่ไม่พอ: รวมกับรายการที่ส่งแล้วเกิน 12,000 โทเค็น";
/** The core looks for these words to name the turn in the chat (`store/working_context.rs`). */
export const CLOSEST_NO_ROOM = `ตรงกับคำถามที่สุด แต่${NO_ROOM}`;
export const NOT_IN_SUMMARY = "ไม่ได้อยู่ในบทสรุปที่ส่งแทนข้อความเก่า";
const ADDED_BY_BRAIN = "Mini Brain เห็นว่าคำถามนี้ใช้ช่วงนี้";

const isQuestion = ({ role }: CanonicalMessage) => role === "user";
export const textOf = ({ blocks }: CanonicalMessage) =>
  blocks.map((b) => (b.type === "attachment" ? b.name : wordsOf(b))).join("\n");
/** "ลองต่อ" goes on with the answer before it. */
const isContinuation = (m: CanonicalMessage) => isQuestion(m) && textOf(m) === RESUME_TEXT;

export function turnsOf(messages: readonly CanonicalMessage[], insertedId?: string): Turn[] {
  if (!messages.length) return [];
  const starts = [0, ...turnStarts(messages, insertedId).filter((i) => !isContinuation(messages[i]))];
  return starts.map((start, i) => {
    const own = messages.slice(start, starts[i + 1]);
    return { id: (own.find(isQuestion) ?? own[0]).id, messages: own, tokens: tokensOfAll(own) };
  });
}

/** Three letters in a row, as `attachments/mod.rs` compares texts: Thai puts no spaces between words. */
function* grams(text: string) {
  const lower = text.toLowerCase();
  for (let i = 0; i + 3 <= lower.length; i++) yield lower.slice(i, i + 3);
}

const PIECE_CHARS = 1_500;
/** By piece of the turn's words, the grams of `wanted` in it. */
function sharedByPiece({ messages }: Turn, wanted: ReadonlySet<string>) {
  const text = messages.map(textOf).join("\n");
  return Array.from({ length: Math.ceil(text.length / PIECE_CHARS) }, (_, i) => {
    const shared = new Set<string>();
    for (const gram of grams(text.slice(i * PIECE_CHARS, (i + 1) * PIECE_CHARS)))
      if (wanted.has(gram)) shared.add(gram);
    return shared;
  });
}

interface Relevance {
  /** Of the turn's best piece, so a long turn does not win by its length. */
  score: number;
  /** That piece holds half of what the question is about, not counting what most of the chat holds. */
  isAbout: boolean;
}
/** By turn, how much it shares with `question`; a gram few pieces have counts for more. */
function relevance(turns: readonly Turn[], question: string): Map<Turn, Relevance> {
  const wanted = new Set([...grams(question)].filter((gram) => !/\s/.test(gram)));
  const found = turns.map((turn) => (wanted.size ? sharedByPiece(turn, wanted) : []));
  const pieces = found.flat();
  const holders = new Map<string, number>();
  for (const gram of pieces.flatMap((piece) => [...piece])) holders.set(gram, (holders.get(gram) ?? 0) + 1);
  const isRare = (gram: string) => holders.get(gram)! <= pieces.length / 2;
  const weigh = (all: string[]) => all.reduce((n, g) => n + Math.log(1 + pieces.length / holders.get(g)!), 0);
  // Two topics asked about alike hold half each, but for rounding.
  const half = weigh([...holders.keys()]) / 2 - 1e-9;
  const best = (own: Set<string>[], isCounted = (_: string) => true) =>
    own.reduce((most, piece) => Math.max(most, weigh([...piece].filter(isCounted))), 0);
  return new Map(turns.map((turn, i) => [turn, { score: best(found[i]), isAbout: best(found[i], isRare) >= half }]));
}

const namesFileOf = (question: string, { messages }: Turn) =>
  messages
    .flatMap((m) => m.blocks)
    .some((b) => b.type === "attachment" && question.toLowerCase().includes(b.name.toLowerCase()));

export interface Choice {
  question: string;
  budget: number;
  /** Turns that hold one of these messages always go. */
  keep: ReadonlySet<string>;
  /** The oldest turn is the start of the chat, not of what a summary leaves. */
  hasFirst: boolean;
}

/** The turns before the question that stay behind, in their order. Mini Brain can only add some of them back. */
export function dropTurns(older: readonly Turn[], { question, budget, keep, hasFirst }: Choice): DroppedTurn[] {
  const total = older.reduce((n, t) => n + t.tokens, 0);
  if (total <= budget) return [];
  const isAlwaysSent = (turn: Turn, i: number) =>
    (hasFirst && i === 0) ||
    i >= older.length - LATEST_TURNS ||
    turn.messages.some((m) => keep.has(m.id)) ||
    namesFileOf(question, turn);
  const optional = older.filter((turn, i) => !isAlwaysSent(turn, i));
  let left = budget - total + optional.reduce((n, t) => n + t.tokens, 0);
  // Among all of them, or a word of the last turns would look rare.
  const byTurn = relevance(older, question);
  const scoreOf = (turn: Turn) => byTurn.get(turn)!.score;
  // Of equals the newer goes first.
  const ranked = [...optional].reverse().sort((a, b) => scoreOf(b) - scoreOf(a));
  /** Not when one that is sent matches better, or as well. */
  const isClosest = (turn: Turn) => older.every((other) => other === turn || scoreOf(other) < scoreOf(turn));
  const reasons = new Map<Turn, string>();
  for (const turn of ranked) {
    // The one the question is about goes also above the budget; the window is checked after this.
    const canExceed = turn === ranked[0] && byTurn.get(turn)!.isAbout;
    if (scoreOf(turn) === 0) reasons.set(turn, NOTHING_SHARED);
    else if (turn.tokens > left && !canExceed) reasons.set(turn, isClosest(turn) ? CLOSEST_NO_ROOM : NO_ROOM);
    else left -= turn.tokens;
  }
  return older
    .filter((turn) => reasons.has(turn))
    .map((turn) => ({ id: turn.id, tokens: turn.tokens, reason: reasons.get(turn)! }));
}

/** What the core keeps of a request: every turn it holds, and those it does not (table `context_items`). */
export function contextItems(
  sent: readonly CanonicalMessage[],
  dropped: readonly DroppedTurn[],
  addedByBrain: readonly string[] = [],
): ContextItem[] {
  const included = turnsOf(sent).map(({ id, messages, tokens }): ContextItem => {
    const isSummary = id === SUMMARY_ID;
    return {
      itemType: isSummary ? "turn_summary" : "message",
      refId: isSummary || !messages.some(isQuestion) ? null : id,
      category: "history",
      tokens,
      included: true,
      exclusionReason: addedByBrain.includes(id) ? ADDED_BY_BRAIN : null,
    };
  });
  const left = dropped.map(({ id, tokens, reason }): ContextItem => ({
    itemType: "message",
    refId: id,
    category: "history",
    tokens,
    included: false,
    exclusionReason: reason,
  }));
  return [...included, ...left];
}
