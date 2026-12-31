import { useMemo, useState } from "react";
import type { UserCompaction } from "../../core/context/compaction/plan";
import { appChats } from "../chat/live/chat-store";
import { activeModel } from "../chat/live/model-choice";
import { Dialog } from "../connections/Dialog";
import { useStore } from "../store";

const thousands = (n: number) => (n < 1000 ? `${n}` : `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k`);
const saved = (before: number, after: number) => `−${Math.max(0, Math.round((1 - after / before) * 100))}%`;

/** "ย่อบริบทตอนนี้" and "คืนต้นฉบับ" of the context fold (FR-CTX-14, mockup round 23 R5H_compact). */
export function CompactNow({ chatId }: { chatId: string }) {
  const chats = appChats();
  const thread = useStore(chats.store).threads[chatId];
  const { summarizer } = useStore(activeModel);
  const [isAsking, setIsAsking] = useState(false);
  const [said, setSaid] = useState("");
  // Not while an answer arrives, which changes the thread many times a second.
  const [rows, compactions, load] = [thread?.rows, thread?.compactions, thread?.load];
  const contextWindow = summarizer?.route.contextWindow ?? null;
  const plan = useMemo(
    () => chats.compact.preview(chatId, contextWindow),
    [chatId, rows, compactions, load, contextWindow],
  );
  const inUse = useMemo(() => chats.compact.inUse(chatId, contextWindow), [chatId, rows, compactions, contextWindow]);

  const run = async () => {
    if (!summarizer) return;
    setIsAsking(false);
    setSaid("");
    const why = await chats.compact.run(chatId, summarizer.route);
    setSaid(why ?? "ย่อบริบทแล้ว — มีผลกับข้อความถัดไป");
  };
  const revert = async () => {
    setSaid("");
    const why = await chats.compact.revert(chatId);
    setSaid(why ?? "คืนต้นฉบับแล้ว — ข้อความถัดไปส่งทุกข้อความเต็ม");
  };

  const isBusy = !!thread?.live || !!thread?.isCompacting;
  const whyNot = !summarizer
    ? "ยังไม่มีโมเดลที่ใช้สรุปได้ — เลือกโมเดลก่อน"
    : !plan && !inUse && "แชตนี้ยังสั้น ยังไม่คุ้มที่จะย่อ";
  return (
    <>
      {inUse && (
        <p className="hint">
          ย่อแล้วจาก ≈ {thousands(inUse.tokensBefore)} เหลือ ≈ {thousands(inUse.tokensAfter)} โทเค็น · ข้อความเก่าสุด{" "}
          {inUse.messageCount} ข้อความส่งเป็นสรุป
        </p>
      )}
      {thread?.isCompacting ? (
        <div className="fold-actions">
          <span className="hint" role="status">
            กำลังย่อบริบท…
          </span>
          <button type="button" className="btn sm ghost" onClick={() => chats.compact.stop(chatId)}>
            ยกเลิกการย่อ
          </button>
        </div>
      ) : (
        <div className="fold-actions">
          {inUse && (
            <button type="button" className="btn sm ghost" disabled={isBusy} onClick={() => void revert()}>
              คืนต้นฉบับ
            </button>
          )}
          {(plan || !inUse) && (
            <button
              type="button"
              className="btn sm ghost"
              disabled={isBusy || !plan || !summarizer}
              onClick={() => setIsAsking(true)}
            >
              ย่อบริบทตอนนี้
            </button>
          )}
        </div>
      )}
      {whyNot && <p className="hint">{whyNot}</p>}
      {said && (
        <p className="hint" role="status">
          {said}
        </p>
      )}
      {isAsking && plan && summarizer && (
        <CompactDialog
          plan={plan}
          summarizer={`${summarizer.label} (${summarizer.placeLabel})`}
          onCancel={() => setIsAsking(false)}
          onConfirm={() => void run()}
        />
      )}
    </>
  );
}

type DialogProps = { plan: UserCompaction; summarizer: string; onCancel: () => void; onConfirm: () => void };

function CompactDialog({ plan, summarizer, onCancel, onConfirm }: DialogProps) {
  const { tokensBefore, tokensAfter, messageCount } = plan;
  return (
    <Dialog title="ย่อบริบทตอนนี้" onClose={onCancel}>
      <p className="hint">สรุปประวัติแชตให้สั้นลง · ต้นฉบับเก็บไว้ คืนได้ทุกเมื่อ</p>
      <div className="est">
        <div>
          <b>≈ {thousands(tokensBefore)}</b>ก่อนย่อ (โทเค็น)
        </div>
        <div>
          <b>≈ {thousands(tokensAfter)}</b>หลังย่อ (ประมาณ)
        </div>
        <div>
          <b>{saved(tokensBefore, tokensAfter)}</b>ประหยัดต่อข้อความ
        </div>
      </div>
      <dl className="kv">
        <div>
          <dt>จะสรุป</dt>
          <dd>ข้อความเก่าสุด {messageCount} ข้อความ รวมร่องรอยเหตุผลและผลจากเครื่องมือในนั้น</dd>
        </div>
        <div>
          <dt>ไม่แตะ</dt>
          <dd>คำถามและคำตอบล่าสุด · ความจำ · คำอธิบายเครื่องมือ</dd>
        </div>
        <div>
          <dt>ผู้สรุป</dt>
          <dd>{summarizer} · การสรุปใช้โทเค็นของโมเดลนี้</dd>
        </div>
      </dl>
      <div className="batch-actions">
        <button type="button" className="btn ghost" autoFocus onClick={onCancel}>
          ยกเลิก
        </button>
        <button type="button" className="btn" onClick={onConfirm}>
          ยืนยันย่อ
        </button>
      </div>
    </Dialog>
  );
}
