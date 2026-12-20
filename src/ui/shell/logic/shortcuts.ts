import type { Os } from "./nav";

type Mod = "shift" | "alt";
type Spec = { id: string; label: string; key: string; shown?: string; extra?: Mod[] };
export type Shortcut = { id: string; label: string };
export type KeyEventLike = {
  key: string;
  /** Physical key (e.g. "KeyK"); lets letter shortcuts work on a Thai layout or with Option on macOS. */
  code?: string;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
};

// Order, Thai labels and keys copied from the mockup round 23 shortcut table (R12_KL) + overview panel.
const SPECS: Spec[] = [
  { id: "palette", label: "ค้นหาหน้า คำสั่ง และงาน", key: "k" },
  { id: "model", label: "สลับโมเดล", key: "m" },
  { id: "send", label: "ส่ง — ขณะงานทำอยู่ = เข้าคิว", key: "Enter" },
  { id: "send-direct", label: "ส่งตรง (ข้าม Mini Brain)", key: "Enter", extra: ["shift"] },
  { id: "stop", label: "หยุดทุกงานทันที", key: "." },
  { id: "rail", label: "ย่อ/ขยายเมนูซ้าย", key: "b" },
  { id: "font-up", label: "ขยายตัวอักษร", key: "+" },
  { id: "font-down", label: "ย่อตัวอักษร", key: "-", shown: "−" },
  { id: "font-reset", label: "ตัวอักษร 100%", key: "0" },
  { id: "keys", label: "หน้าต่างคีย์ลัดนี้", key: "/" },
  { id: "overview", label: "เปิด/ปิดแผงภาพรวม", key: "o", extra: ["alt"] },
  { id: "move-page", label: "ย้ายหน้าบนแถบซ้าย หรือรายการในคิว", key: "ArrowUp", shown: "↑ / ↓", extra: ["alt"] },
  { id: "mention", label: "อ้างถึงไฟล์", key: "@" },
  { id: "skill", label: "เรียกทักษะหรือข้อความสั่งงาน", key: "/" },
  { id: "close", label: "ปิดหน้าต่างย่อย", key: "Escape", shown: "Esc" },
];

// Typed without Ctrl/Command in the mockup ("keys" has its own "?" key there, here only Mod /).
const PLAIN = new Set(["move-page", "mention", "skill", "close"]);

export const SHORTCUTS: Shortcut[] = SPECS.map(({ id, label }) => ({ id, label }));

export const modifierLabel = (os: Os): string => (os === "mac" ? "⌘" : "Ctrl");

const find = (id: string): Spec => SPECS.find((s) => s.id === id) as Spec;

export const shortcutLabel = (id: string, os: Os): string => {
  const s = find(id);
  const parts = PLAIN.has(id) ? [] : [modifierLabel(os)];
  if (s.extra?.includes("shift")) parts.push("Shift");
  if (s.extra?.includes("alt")) parts.push("Alt");
  parts.push(s.shown ?? (s.key.length === 1 ? s.key.toUpperCase() : s.key));
  return parts.join(" ");
};

export const shortcutForEvent = (e: KeyEventLike, os: Os): string | undefined => {
  const hasMod = os === "mac" ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
  const noMod = !e.ctrlKey && !e.metaKey;
  return SPECS.find((s) => {
    const wantsShift = !!s.extra?.includes("shift");
    const wantsAlt = !!s.extra?.includes("alt");
    const modOk = PLAIN.has(s.id) ? noMod : hasMod;
    const keyOk =
      e.key.toLowerCase() === s.key.toLowerCase() || (/^[a-z]$/i.test(s.key) && e.code === `Key${s.key.toUpperCase()}`);
    return modOk && e.shiftKey === wantsShift && e.altKey === wantsAlt && keyOk;
  })?.id;
};
