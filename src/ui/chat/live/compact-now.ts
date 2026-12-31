/** "ย่อบริบทตอนนี้" and "คืนต้นฉบับ": the user's own summary of a chat, between two messages (FR-CTX-14). */
import { contentsOf, filled, sized, type Attachments } from "../../../core/chat/attachments";
import type { History, PlanDoc, StoredMessage } from "../../../core/chat/history";
import { summaryBy } from "../../../core/chat/summary";
import type { ChatRoute } from "../../../core/chat/turn";
import { planUserCompaction, tokensOfAll, withSummary, type Compaction } from "../../../core/context/compaction/plan";
import type { CanonicalMessage } from "../../../core/schema/content";
import { withoutResent } from "./thread-view";

const NOT_COMPACTED =
  "ย่อบริบทไม่สำเร็จ — ข้อความทั้งหมดยังอยู่ครบ และข้อความถัดไปส่งแบบเดิม ลองอีกครั้ง หรือเลือกโมเดลอื่น";
const STOPPED = "ยกเลิกการย่อแล้ว — ไม่มีข้อความใดถูกแทนที่";
const NOT_READ = "ย่อและบันทึกแล้ว แต่อ่านกลับมาไม่ได้ — ปิดแล้วเปิดแอปใหม่ แชตนี้จะส่งแบบย่อ";
const NOT_REVERTED = "คืนต้นฉบับไม่สำเร็จ จึงยังส่งแบบย่ออยู่ — ลองอีกครั้ง";

interface Held {
  load: "loading" | "ready" | "failed";
  rows: StoredMessage[];
  plans: PlanDoc[];
  compactions: Compaction[];
}
/** The model the next question goes to, as far as it is known. */
export type NextRoute = Partial<Pick<ChatRoute, "contextWindow" | "modelLabel">>;
type Work = (thread: Held, signal: AbortSignal) => Promise<string | null>;

interface Deps {
  threadOf: (chatId: string) => Held | undefined;
  toCanonical: (row: StoredMessage) => CanonicalMessage;
  /** What of the chat a question takes along now; the rest of it is left out. */
  goingNow: (thread: Held, next: NextRoute) => CanonicalMessage[];
  /** Runs `work` while the chat sends nothing; the reason when it cannot, or what `work` answers. */
  whileHeld: (chatId: string, work: Work) => Promise<string | null>;
  setCompactions: (chatId: string, compactions: Compaction[]) => void;
  /** Why this model may not be sent this chat. */
  refusalOf: (chatId: string, route: ChatRoute) => Promise<string | null>;
  history: Pick<History, "compactions" | "saveUserCompaction" | "revertCompaction">;
  files: Pick<Attachments, "content">;
  summary: Parameters<typeof summaryBy>[1];
}

export function createCompactNow(deps: Deps) {
  const { threadOf, goingNow, toCanonical, whileHeld, setCompactions, refusalOf, history, files, summary } = deps;
  /** Without the tries that never left: a summary that ends at one of those would never be used. */
  const wholeOf = ({ rows, compactions }: Held, contextWindow: number | null = null) =>
    sized(withoutResent(rows).map(toCanonical), contextWindow, compactions);
  const endOf = (messages: readonly CanonicalMessage[], id: string) => messages.findIndex((m) => m.id === id) + 1;
  const spokenIn = (messages: readonly CanonicalMessage[]) => messages.filter((m) => m.role !== "tool").length;
  /** The sizes are of what is sent; the summary stands for the whole chat up to there, so it is made of all of it. */
  function planOf(thread: Held, next: NextRoute) {
    const going = goingNow(thread, next);
    const plan = planUserCompaction(going, thread.compactions);
    if (!plan) return null;
    const whole = wholeOf(thread, next.contextWindow);
    const throughMessageId = going[plan.count - 1].id;
    const count = endOf(whole, throughMessageId);
    return { ...plan, going, throughMessageId, count, messageCount: spokenIn(whole.slice(0, count)) };
  }
  const readAgain = async (chatId: string) => setCompactions(chatId, await history.compactions(chatId));

  return {
    /** What it would do; `null` when the chat is too short for it. */
    preview(chatId: string, next: NextRoute = {}) {
      const thread = threadOf(chatId);
      return thread?.load === "ready" ? planOf(thread, next) : null;
    },

    /** The summary the next message is sent with. */
    inUse(chatId: string, next: NextRoute = {}) {
      const thread = threadOf(chatId);
      if (!thread) return undefined;
      const whole = wholeOf(thread, next.contextWindow);
      const countOf = (c: Compaction) => endOf(whole, c.throughMessageId);
      // The one that stands for the most, as `planCompaction` chooses.
      const last = thread.compactions
        .filter((c) => c.isByUser && countOf(c) > 0)
        .sort((a, b) => countOf(a) - countOf(b))
        .at(-1);
      if (!last) return undefined;
      const going = goingNow(thread, next);
      return {
        messageCount: spokenIn(whole.slice(0, countOf(last))),
        tokensBefore: tokensOfAll(goingNow({ ...thread, compactions: [] }, next)),
        tokensAfter: tokensOfAll(withSummary(going, endOf(going, last.throughMessageId), last.summary)),
      };
    },

    /** The model of `route` writes the summary for the one of `next`; `null` when it is kept, or the reason. */
    run: (chatId: string, route: ChatRoute, next: NextRoute = route) =>
      whileHeld(chatId, async (thread, signal) => {
        const plan = planOf(thread, next);
        if (!plan) return NOT_COMPACTED;
        const refusal = await refusalOf(chatId, route);
        if (refusal || signal.aborted) return refusal ?? STOPPED;
        const { going, throughMessageId, count, base, maxSummaryTokens: maxTokens, tokensBefore } = plan;
        const whole = wholeOf(thread, route.contextWindow);
        const part = whole.slice(base ? endOf(whole, base.throughMessageId) : 0, count);
        try {
          const to = { conversationId: chatId, question: "", canSeeImages: false };
          const contents = await contentsOf(part, files, to);
          const { messages: covered } = filled(part, contents);
          const text = await summaryBy(
            { conversationId: chatId, route, messages: covered, before: base?.summary, maxTokens, signal },
            summary,
          );
          if (signal.aborted) return STOPPED;
          await history.saveUserCompaction(chatId, {
            throughMessageId,
            summary: text,
            tokensBefore,
            tokensAfter: tokensOfAll(withSummary(going, endOf(going, throughMessageId), text)),
          });
        } catch (error) {
          if (signal.aborted) return STOPPED;
          summary.log.error("context not summed up", { code: String(error) });
          return NOT_COMPACTED;
        }
        try {
          await readAgain(chatId);
          return null;
        } catch (error) {
          summary.log.error("summary not read", { code: String(error) });
          return NOT_READ;
        }
      }),

    /** Every message is sent whole again; `null`, or the reason. */
    revert: (chatId: string) =>
      whileHeld(chatId, async ({ compactions }) => {
        try {
          // Also those the latest was built on, or a part would still be sent as a summary.
          for (const { id } of compactions.filter((c) => c.isByUser)) await history.revertCompaction(id);
        } catch (error) {
          summary.log.error("summary not taken back", { code: String(error) });
          await readAgain(chatId).catch(() => {});
          return NOT_REVERTED;
        }
        // Known without reading: none of the user's own is left.
        setCompactions(
          chatId,
          compactions.filter((c) => !c.isByUser),
        );
        return null;
      }),
  };
}
