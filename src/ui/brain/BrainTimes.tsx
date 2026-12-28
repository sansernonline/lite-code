import { useState, type ReactNode } from "react";
import { IDLE_MIN, parseWhole, rangeError, TIMEOUT_MS } from "./brain-times";

type Times = { timeoutMs: number; idleUnloadMin: number };
type FieldProps = {
  id: string;
  label: string;
  unit: string;
  hint: string;
  value: string;
  error: string;
  onChange: (value: string) => void;
};

function Field({ id, label, unit, hint, value, error, onChange }: FieldProps) {
  return (
    <div className="fld">
      <label htmlFor={id}>{label}</label>
      <div className="braintime">
        <input
          id={id}
          className="inp fx-inp"
          inputMode="numeric"
          value={value}
          aria-invalid={error !== ""}
          onChange={(e) => onChange(e.target.value)}
        />
        <span>{unit}</span>
      </div>
      {error && (
        <p className="hint fx-error" role="alert">
          {error}
        </p>
      )}
      <p className="hint">{hint}</p>
    </div>
  );
}

/** `children`: the model, above the time it stays loaded. */
type Props = { saved: Times; onSave: (times: Times) => Promise<void>; children: ReactNode };

/** Saves both times or neither. */
export function BrainTimes({ saved, onSave, children }: Props) {
  const [wait, setWait] = useState(String(saved.timeoutMs));
  const [idle, setIdle] = useState(String(saved.idleUnloadMin));
  const [errors, setErrors] = useState({ wait: "", idle: "" });
  const [result, setResult] = useState("");

  const save = async () => {
    const timeoutMs = parseWhole(wait, TIMEOUT_MS);
    const idleUnloadMin = parseWhole(idle, IDLE_MIN);
    setResult("");
    setErrors({
      wait: timeoutMs === null ? rangeError(TIMEOUT_MS) : "",
      idle: idleUnloadMin === null ? rangeError(IDLE_MIN) : "",
    });
    if (timeoutMs === null || idleUnloadMin === null) return;
    try {
      await onSave({ timeoutMs, idleUnloadMin });
      setResult("บันทึกแล้ว");
    } catch {
      setResult("บันทึกไม่สำเร็จ — ค่าเดิมยังอยู่ ลองอีกครั้ง");
    }
  };

  return (
    <form
      className="grid g2 brainform"
      onSubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <div>
        {children}
        <Field
          id="brain-idle"
          label="ปลดโมเดลออกจากหน่วยความจำเมื่อว่าง"
          unit="นาที"
          hint="ใช้ได้กับ Ollama และ LM Studio · ตัวรันอื่นปลดโมเดลตามค่าของมันเอง"
          value={idle}
          error={errors.idle}
          onChange={setIdle}
        />
      </div>
      <Field
        id="brain-wait"
        label="เวลารอสูงสุดต่อข้อความ"
        unit="มิลลิวินาที"
        hint="เกินเวลา → ส่งข้อความต้นฉบับต่อทันที ไม่รอ · ตั้งต่ำเกินไป Mini Brain จะแทบไม่ได้ทำงาน"
        value={wait}
        error={errors.wait}
        onChange={setWait}
      />
      <div className="braintime brainsave">
        <button type="submit" className="btn">
          บันทึกเวลา
        </button>
        <span className="hint" role="status">
          {result}
        </span>
      </div>
    </form>
  );
}
