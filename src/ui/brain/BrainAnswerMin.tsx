import { useRef, useState } from "react";

type Props = { saved: number; onSave: (answerMin: number) => Promise<void> };

/** How sure Mini Brain must be to answer by itself (FR-BRAIN-13). Kept when the slider is let go. */
export function BrainAnswerMin({ saved, onSave }: Props) {
  const [value, setValue] = useState(saved);
  const [error, setError] = useState("");
  // `saved` is behind while a save is on its way.
  const sent = useRef(saved);
  const kept = useRef(saved);
  const save = async () => {
    if (value === sent.current) return;
    sent.current = value;
    setError("");
    try {
      await onSave(value);
      kept.current = value;
    } catch {
      sent.current = kept.current;
      setValue(kept.current);
      setError("บันทึกไม่สำเร็จ — ค่าเดิมยังอยู่ ลองเลื่อนอีกครั้ง");
    }
  };
  return (
    <div className="fld">
      <label htmlFor="brain-answer-min">
        ตอบเองเมื่อมั่นใจตั้งแต่ <b>{value.toFixed(2)}</b>
      </label>
      <input
        id="brain-answer-min"
        className="brainmin"
        type="range"
        min="0.5"
        max="0.99"
        step="0.01"
        value={value}
        onChange={(e) => setValue(Number(e.target.value))}
        onPointerUp={() => void save()}
        onKeyUp={() => void save()}
        onBlur={() => void save()}
      />
      {error && (
        <p className="hint fx-error" role="alert">
          {error}
        </p>
      )}
      <p className="hint">ต่ำกว่าเกณฑ์ → ส่งต่อโมเดลใหญ่เสมอ · คำตอบที่ Mini Brain ตอบเองจะระบุไว้ชัดว่าใครตอบ</p>
    </div>
  );
}
