/** "ย่อบริบทตอนนี้" and "คืนต้นฉบับ": the user's own summary of a chat, between two messages (FR-CTX-14). */
import { contentsOf, filled, sized, type Attachments } from "../../../core/chat/attachments";
import type { History, StoredMessage } from "../../../core/chat/history";
import { summaryBy } from "../../../core/chat/summary";
import type { ChatRoute } from "../../../core/chat/turn";
import { planUserCompaction, tokensOfAll, withSummary, type Compaction } from "../../../core/context/compaction/plan";
import type { CanonicalMessage } from "../../../core/schema/content";
import { withoutResent } from "./thread-view";

const NOT_COMPACTED =
  "ย่อบริบทไม่สำเร็จ — ข้อความทั้งหมดยังอยู่ครบและยังส่งเต็มเหมือนเดิม ลองอีกครั้ง หรือเลือกโมเดลอื่น";
const STOPPED = "ยกเลิกการย่อแล้ว — ไม่มีข้อความใดถูกแทนที่";
const NOT_READ = "ย่อและบันทึกแล้ว แต่อ่านกลับมาไม่ได้ — ปิดแล้วเปิดแอปใหม่ แชตนี้จะส่งแบบย่อ";
const NOT_REVERTED = "คืนต้นฉบับไม่สำเร็จ จึงยังส่งแบบย่ออยู่ — ลองอีกครั้ง";

interface Held {
  load: "loading" | "ready" | "failed";
  rows: StoredMessage[];
  compactions: Compaction[];
}
type Work = (thread: Held, signal: AbortSignal) => Promise<string | null>;

interface Deps {
  threadOf: (chatId: string) => Held | undefined;
  toCanonical: (row: StoredMessage) => CanonicalMessage;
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
  const { threadOf, toCanonical, whileHeld, setCompactions, refusalOf, history, files, summary } = deps;
  /** As it is sent: a summary that ends at a message left out there would never be used. */
  const sentOf = ({ rows, compactions }: Held, contextWindow: number | null) =>
    sized(withoutResent(rows).map(toCanonical), contextWindow, compactions);
  const planOf = (thread: Held, contextWindow: number | null) =>
    planUserCompaction(sentOf(thread, contextWindow), thread.compactions);
  const readAgain = async (chatId: string) => setCompactions(chatId, await history.compactions(chatId));

  return {
    /** What it would do; `null` when the chat is too short for it. */
    preview(chatId: string, contextWindow: number | null = null) {
      const thread = threadOf(chatId);
      return thread?.load === "ready" ? planOf(thread, contextWindow) : null;
    },

    /** The summary the next message is sent with. */
    inUse(chatId: string, contextWindow: number | null = null) {
      const thread = threadOf(chatId);
      if (!thread) return undefined;
      const messages = sentOf(thread, contextWindow);
      const countOf = (c: Compaction) => messages.findIndex((m) => m.id === c.throughMessageId) + 1;
      // The one that stands for the most, as `planCompaction` chooses.
      const last = thread.compactions
        .filter((c) => c.isByUser && countOf(c) > 0)
        .sort((a, b) => countOf(a) - countOf(b))
        .at(-1);
      if (!last) return undefined;
      const count = countOf(last);
      return {
        // As the dialog counted, without the tries that never left.
        messageCount: messages.slice(0, count).filter((m) => m.role !== "tool").length,
        tokensBefore: tokensOfAll(messages),
        tokensAfter: tokensOfAll(withSummary(messages, count, last.summary)),
      };
    },

    /** The model of `route` writes the summary; `null` when it is kept, or the reason. */
    run: (chatId: string, route: ChatRoute) =>
      whileHeld(chatId, async (thread, signal) => {
        const contextWindow = route.contextWindow ?? null;
        const plan = planOf(thread, contextWindow);
        if (!plan) return NOT_COMPACTED;
        const refusal = await refusalOf(chatId, route);
        if (refusal || signal.aborted) return refusal ?? STOPPED;
        const messages = sentOf(thread, contextWindow);
        const { count, base, maxSummaryTokens: maxTokens, tokensBefore } = plan;
        const from = base ? messages.findIndex((m) => m.id === base.throughMessageId) + 1 : 0;
        const part = messages.slice(from, count);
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
            throughMessageId: messages[count - 1].id,
            summary: text,
            tokensBefore,
            tokensAfter: tokensOfAll(withSummary(messages, count, text)),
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
