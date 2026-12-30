/** Adds or changes one memory item. What was typed stays when a save is refused (TC-MEM-020). */
import { useState } from "react";
import { CATEGORY_LABELS } from "../../core/memory/context";
import type { MemoryCategory, MemoryItem, MemoryTier } from "../../core/memory/memory";
import { appChats } from "../chat/live/chat-store";
import { Dialog } from "../connections/Dialog";
import { GONE, memoryFailure } from "./memory-text";

const MAX_CHARS = 1000;

type Props = {
  chatId: string | null;
  tier: MemoryTier;
  /** Left out for a new one. */
  item?: MemoryItem;
  onClose: () => void;
  /** Something changed, also when the save was refused. */
  onChanged: () => void;
};

export function MemoryDialog({ chatId, tier, item, onClose, onChanged }: Props) {
  const { memory } = appChats();
  const [category, setCategory] = useState<MemoryCategory>(item?.category ?? "other");
  const [text, setText] = useState(item?.text ?? "");
  const [latest, setLatest] = useState(item);
  const [error, setError] = useState("");
  const [isSaving, setIsSaving] = useState(false);
  const isStale = !!latest && latest !== item;

  const save = async () => {
    setIsSaving(true);
    setError("");
    try {
      if (latest) await memory.update({ id: latest.id, revision: latest.revision, category, text });
      else await memory.create(chatId, { tier, category, text });
      onChanged();
      onClose();
    } catch (failure) {
      if (failure === "memory_conflict") {
        const items = await memory.list(chatId).catch(() => null);
        const found = items ? items.find((m) => m.id === item?.id) : latest;
        setLatest(found);
        onChanged();
        setError(found ? memoryFailure(failure) : GONE);
      } else setError(memoryFailure(failure));
      setIsSaving(false);
    }
  };

  return (
    <Dialog title={item ? "แก้ความจำ" : "เพิ่มความจำ"} onClose={onClose}>
      <form
        className="r14-form"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <div className="fld">
          <label htmlFor="mem-text">เนื้อหา</label>
          <textarea
            id="mem-text"
            className="inp"
            rows={4}
            maxLength={MAX_CHARS}
            autoFocus
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </div>
        <div className="fld">
          <label htmlFor="mem-type">ประเภท</label>
          <select
            id="mem-type"
            className="inp"
            value={category}
            onChange={(e) => setCategory(e.target.value as MemoryCategory)}
          >
            {Object.entries(CATEGORY_LABELS).map(([id, label]) => (
              <option key={id} value={id}>
                {label}
              </option>
            ))}
          </select>
        </div>
        {error && (
          <p className="note warm" role="alert">
            {error}
          </p>
        )}
        {isStale && (
          <p className="hint">เวอร์ชันล่าสุดในแอป: {latest.text} — กดบันทึกอีกครั้งเพื่อใช้ข้อความของคุณแทน</p>
        )}
        <div className="batch-actions">
          <button type="button" className="btn ghost" onClick={onClose}>
            ยกเลิก
          </button>
          <button type="submit" className="btn pri" disabled={isSaving || !text.trim()}>
            บันทึก
          </button>
        </div>
      </form>
    </Dialog>
  );
}
