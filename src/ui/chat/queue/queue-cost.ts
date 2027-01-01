/** The estimate of what the waiting messages will cost to send (FR-QUEUE-06). Nothing is stored. */
import { fileTokensToSend } from "../../../core/chat/attachments";
import type { QueueItem } from "../../../core/chat/queue";
import type { ChatRoute } from "../../../core/chat/turn";
import type { CanonicalMessage } from "../../../core/schema/content";
import { charsOf, liveMeter } from "../live/live-meter";
import { amountText, type MoneySetting } from "../logic/currency";

const WORDS = "ค่าใช้จ่ายประมาณของรายการที่รออยู่ คิดจากข้อความที่จะส่ง ไม่รวมคำตอบ";
const NO_PRICE = "ประมาณค่าใช้จ่ายไม่ได้ เพราะไม่ทราบราคาของโมเดล หรือโมเดลใช้ไม่ได้ตอนนี้";

type HistoryOf = (text: string, route: ChatRoute) => readonly CanonicalMessage[];

/** `null`: not known, which is never counted as free. */
function costOf(item: QueueItem, route: ChatRoute | undefined, historyOf: HistoryOf, aheadChars: number) {
  // A model that ran here and now answers from a server: the queue is held, not sent there.
  if (!route || (item.isLocal && route.dataRoute !== "on_device")) return null;
  if (route.dataRoute === "on_device") return 0;
  const history = historyOf(item.text, route);
  const files = fileTokensToSend(history, [], route.contextWindow ?? null);
  const historyChars = charsOf(history) + aheadChars;
  return liveMeter({ draft: item.text, historyChars, route, fileTokens: files }).costUsdMicros;
}

/** What the queue's header says; `null` when nothing waits. Each item is sent after those ahead of it. */
export function queueCost(
  items: readonly QueueItem[],
  routeOf: (modelChoiceId: string) => ChatRoute | undefined,
  historyOf: HistoryOf,
  money: MoneySetting,
) {
  const waiting = items.filter((i) => i.status === "queued");
  if (!waiting.length) return null;
  let usdMicros = 0;
  let unknown = 0;
  let aheadChars = 0;
  for (const item of waiting) {
    const cost = costOf(item, routeOf(item.modelChoiceId), historyOf, aheadChars);
    if (cost === null) unknown++;
    else usdMicros += cost;
    aheadChars += item.text.length;
  }
  const unpriced = `ไม่ทราบราคา ${unknown} รายการ`;
  if (unknown === waiting.length) return { text: unpriced, words: NO_PRICE };
  const total = `≈ ${amountText(usdMicros, money)} รวม`;
  return { text: unknown ? `${total} · ${unpriced}` : total, words: WORDS };
}
