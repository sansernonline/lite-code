import { Dialog } from "../connections/Dialog";

type Props = {
  modelLabel: string;
  /** Tokens the model takes. */
  window: number;
  /** Tokens of the chat, estimated. */
  tokens: number;
  messageCount: number;
  /** Who gets the oldest messages to write the summary, with its account and where it runs. */
  summarizer: string;
  onCancel: () => void;
  onConfirm: () => void;
};

const thousands = (n: number) => (n < 1000 ? `${n}` : `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k`);

/** Asked before the oldest messages go to a model as a summary (FR-CTX-03). */
export function RoomDialog({ modelLabel, window, tokens, messageCount, summarizer, onCancel, onConfirm }: Props) {
  return (
    <Dialog title="โมเดลนี้รับบริบทได้น้อยกว่า" onClose={onCancel}>
      <p>
        {modelLabel} รับได้ <b>{thousands(window)}</b>
        {tokens > window ? " แต่" : " ซึ่งต้องเหลือที่ไว้ให้คำตอบด้วย ส่วน"}แชตนี้ใช้อยู่ราว{" "}
        <b>{thousands(tokens)} โทเค็น</b> — จะสรุปย่อข้อความเก่าสุด <b>{messageCount} ข้อความ</b>{" "}
        แล้วเก็บฉบับเต็มไว้ในประวัติ ไม่ลบทิ้ง
      </p>
      <p>ผู้สรุป: {summarizer}</p>
      <p className="hint">ข้อความใหม่กว่านั้นส่งต่อครบ · ย้อนดูฉบับเต็มได้ตลอด</p>
      <div className="batch-actions">
        <button type="button" className="btn ghost" autoFocus onClick={onCancel}>
          ยกเลิก
        </button>
        <button type="button" className="btn" onClick={onConfirm}>
          ตกลง
        </button>
      </div>
    </Dialog>
  );
}
