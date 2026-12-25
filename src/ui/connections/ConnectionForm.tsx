import { useState, type FormEvent } from "react";
import { bundledPresets } from "../../core/providers/connections/bundled";
import type { AddInput, AddResult } from "../../core/providers/connections/connection";
import { Dialog } from "./Dialog";

export const OWN_PRESET = "own";
const PRESETS = bundledPresets();
export const FIRST_PRESET = PRESETS[0].id;

type Props = {
  initialPreset: string;
  isAdding: boolean;
  onAdd: (input: AddInput) => Promise<AddResult | null>;
  onCancel: () => void;
  onClose: () => void;
};

export function ConnectionForm({ initialPreset, isAdding, onAdd, onCancel, onClose }: Props) {
  const initial = PRESETS.find((p) => p.id === initialPreset);
  const [presetId, setPresetId] = useState(initialPreset);
  const [name, setName] = useState(initial?.displayName ?? "");
  const [baseUrl, setBaseUrl] = useState(initial?.baseUrl ?? "");
  const [secret, setSecret] = useState("");
  const [error, setError] = useState("");

  const pick = (id: string) => {
    const preset = PRESETS.find((p) => p.id === id);
    setPresetId(id);
    setName(preset?.displayName ?? "");
    setBaseUrl(preset?.baseUrl ?? "");
    setError("");
  };

  // Leaving the form while a test runs cancels the add.
  const close = () => {
    if (isAdding) onCancel();
    onClose();
  };

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const preset = PRESETS.find((p) => p.id === presetId);
    const address = baseUrl.trim();
    setSecret("");
    setError("");
    const result = await onAdd({
      name,
      secret,
      baseUrl: address,
      ...(preset ? { preset } : { dialect: "openai_compat" as const }),
    });
    if (result?.ok) onClose();
    else if (result) setError(result.message);
  };

  return (
    <Dialog title="ตั้งค่าการเชื่อมต่อเอง" onClose={close}>
      <p className="hint">จุดเชื่อมหนึ่งจุด = ปลายทาง + กุญแจ + ภาษา API</p>
      <form className="fields" onSubmit={submit}>
        <div className="fld">
          <label htmlFor="conn-preset">ค่าสำเร็จรูป</label>
          <select id="conn-preset" className="inp" value={presetId} onChange={(e) => pick(e.target.value)}>
            {PRESETS.map((p) => (
              <option key={p.id} value={p.id}>
                {p.displayName}
              </option>
            ))}
            <option value={OWN_PRESET}>ที่อยู่ของคุณเอง (เข้ากันได้กับ OpenAI)</option>
          </select>
        </div>
        <div className="fld">
          <label htmlFor="conn-name">ชื่อที่ตั้งเอง</label>
          <input id="conn-name" className="inp" autoFocus value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        <div className="fld">
          <label htmlFor="conn-url">ที่อยู่ปลายทาง (URL)</label>
          <input id="conn-url" className="inp mono" value={baseUrl} onChange={(e) => setBaseUrl(e.target.value)} />
          {presetId === OWN_PRESET && (
            <p className="hint">โปรแกรมในเครื่อง ให้เลือก Ollama หรือ LM Studio แล้วแก้ที่อยู่</p>
          )}
        </div>
        <div className="fld">
          <label htmlFor="conn-key">กุญแจ (API key)</label>
          <input
            id="conn-key"
            className="inp"
            type="password"
            autoComplete="off"
            value={secret}
            onChange={(e) => setSecret(e.target.value)}
          />
          <p className="hint">เก็บในที่เก็บรหัสของระบบปฏิบัติการ · เว้นว่างได้ถ้าเป็นโมเดลในเครื่อง</p>
        </div>
        {isAdding && (
          <p className="hint" role="status">
            กำลังทดสอบ…
          </p>
        )}
        {error && (
          <p className="note warm" role="alert">
            {error}
          </p>
        )}
        <div className="batch-actions">
          <button type="button" className="btn" onClick={close}>
            ยกเลิก
          </button>
          <button type="submit" className="btn pri" aria-disabled={isAdding}>
            ทดสอบและบันทึก
          </button>
        </div>
      </form>
    </Dialog>
  );
}
