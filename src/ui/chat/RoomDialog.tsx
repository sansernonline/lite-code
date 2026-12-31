import { Dialog } from "../connections/Dialog";

type Props = {
  modelLabel: string;
  /** Tokens the model takes. */
  window: number;
  /** Tokens of the chat, estimated. */
  tokens: number;
  messageCount: number;
  /** Turns that go neither as they are nor in the summary. */
  cutCount: number;
  /** Who gets the oldest messages to write the summary, with its account and where it runs. */
  summarizer: string;
  onCancel: () => void;
  onConfirm: () => void;
};

const thousands = (n: number) => (n < 1000 ? `${n}` : `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k`);

export const newerMessages = (cutCount: number) =>
  cutCount
    ? `อีก ${cutCount} รายการไม่ได้ส่งและไม่อยู่ในบทสรุป · ส่งแล้วดูได้ใน “รายการที่ส่ง / ที่ตัดออก”`
    : "ข้อความใหม่กว่านั้นส่งต่อครบ";

/** Asked before the oldest messages go to a model as a summary (FR-CTX-03). */
export function RoomDialog(props: Props) {
  const { modelLabel, window, tokens, messageCount, cutCount, summarizer, onCancel, onConfirm } = props;
  return (
    <Dialog title="โมเดลนี้รับบริบทได้น้อยกว่า" onClose={onCancel}>
      <p>
        {modelLabel} รับได้ <b>{thousands(window)}</b>
        {tokens > window ? " แต่" : " ซึ่งต้องเหลือที่ไว้ให้คำตอบด้วย ส่วน"}แชตนี้ใช้อยู่ราว{" "}
        <b>{thousands(tokens)} โทเค็น</b> — จะสรุปย่อข้อความเก่า{cutCount ? "" : "สุด"} <b>{messageCount} ข้อความ</b>{" "}
        แล้วเก็บฉบับเต็มไว้ในประวัติ ไม่ลบทิ้ง
      </p>
      <p>ผู้สรุป: {summarizer}</p>
      <p className="hint">{newerMessages(cutCount)} · ย้อนดูฉบับเต็มได้ตลอด</p>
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
