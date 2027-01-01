import { useState } from "react";
import type { ContextItems, SentItem } from "../../core/obs/store";
import { appChats } from "../chat/live/chat-store";
import { appObs } from "./app-obs";
import { count, percent } from "./format";
import { sendEstimate } from "../chat/send-estimate";
import { useStore } from "../store";
import { useLoad } from "./use-load";

const nameOf = ({ itemType, name }: SentItem) =>
  itemType === "turn_summary" ? "บทสรุปของข้อความเก่า" : name || "ข้อความที่ไม่มีชื่อ";
const tokensOf = (items: SentItem[]) => items.reduce((n, i) => n + i.tokens, 0);

interface Props {
  chatId: string;
  turnId: string;
}

/** What went with the latest question, what was left out, and "ดึงกลับ" (FR-CTX-17, 18, mockup round 23 R5H_CUT). */
export function SentAndCut(props: Props) {
  const [isOpen, setIsOpen] = useState(false);
  return (
    <details className="fold sent-cut" onToggle={(e) => setIsOpen(e.currentTarget.open)}>
      <summary>รายการที่ส่ง / ที่ตัดออก</summary>
      {isOpen && <Opened {...props} />}
    </details>
  );
}

function Opened({ chatId, turnId }: Props) {
  const chats = appChats();
  const thread = useStore(chats.store).threads[chatId];
  const canRestore = thread?.load === "ready" && !thread.live && !thread.isStarting;
  const window = useStore(sendEstimate).model?.window ?? null;
  const { data, isFailed, reload } = useLoad(() => appObs().items(turnId), turnId);
  const [said, setSaid] = useState("");
  const [isBusy, setIsBusy] = useState(false);

  const restore = async (item: SentItem) => {
    setIsBusy(true);
    setSaid("");
    const why = await chats.restoreTurn(chatId, item.itemRef!, window);
    setIsBusy(false);
    setSaid(why ?? `ดึง “${nameOf(item)}” กลับเข้าบริบทแล้ว — มีผลกับข้อความถัดไป`);
    reload();
  };
  return (
    <>
      {isFailed && <p className="hint">อ่านรายการไม่ได้</p>}
      {data && <Lists items={data} canRestore={canRestore && !isBusy} onRestore={(item) => void restore(item)} />}
      {said && (
        <p className="hint" role="status">
          {said}
        </p>
      )}
    </>
  );
}

interface ListsProps {
  items: ContextItems;
  canRestore: boolean;
  onRestore: (item: SentItem) => void;
}

/** How much of the chat went; what a summary stands for has no size here to compare with. */
function shareOf({ sent, dropped }: ContextItems) {
  const [sentTokens, whole] = [tokensOf(sent), tokensOf([...sent, ...dropped])];
  if (sent.some((i) => i.itemType === "turn_summary"))
    return dropped.length
      ? `ข้อความเก่าส่งเป็นบทสรุป ที่เหลือส่งเฉพาะบางรายการ · รวม ≈ ${count(sentTokens)} โทเค็น`
      : "ข้อความเก่าส่งเป็นบทสรุป ข้อความหลังจากนั้นส่งทั้งหมด";
  return dropped.length
    ? `ส่งประวัติแชต ≈ ${count(sentTokens)} จาก ${count(whole)} โทเค็น · ลดลง ${percent(1 - sentTokens / whole)}`
    : "ส่งประวัติแชตครบ ไม่มีรายการที่ตัดออก";
}

export function Lists({ items, canRestore, onRestore }: ListsProps) {
  const { sent, dropped } = items;
  if (!sent.length) return <p className="hint">ไม่มีรายการที่บันทึกไว้กับข้อความล่าสุด</p>;
  return (
    <>
      <p className="hint">{shareOf(items)}</p>
      <p className="hint">ส่งไปกับข้อความล่าสุด</p>
      <ul className="sent-list">
        {sent.map((item, i) => (
          <li key={item.itemRef ?? i}>
            {nameOf(item)} · {count(item.tokens)}
            {item.reason && <small>{item.reason}</small>}
          </li>
        ))}
      </ul>
      {dropped.length > 0 && (
        <>
          <p className="hint">ระบบตัดออก</p>
          <ul className="cut-list">
            {dropped.map((item) => (
              <li key={item.itemRef}>
                <span>
                  <b>{nameOf(item)}</b>
                  <small>
                    {item.reason} · {count(item.tokens)}
                  </small>
                </span>
                {item.isRestored ? (
                  <span className="chip g">ดึงกลับแล้ว</span>
                ) : (
                  <button
                    type="button"
                    className="btn sm ghost"
                    aria-label={`ดึงกลับ ${nameOf(item)}`}
                    disabled={!canRestore}
                    onClick={() => onRestore(item)}
                  >
                    ดึงกลับ
                  </button>
                )}
              </li>
            ))}
          </ul>
        </>
      )}
    </>
  );
}
