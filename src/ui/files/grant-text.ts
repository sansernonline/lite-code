import type { GrantExpiry, GrantLevel, GrantView } from "../../core/tools/commands";

export const LEVELS: [GrantLevel, string][] = [
  ["read_only", "อ่านอย่างเดียว"],
  ["rw_ask", "อ่าน-เขียน ถามก่อน"],
  ["rw_noask", "อ่าน-เขียน ไม่ถาม"],
];
export const EXPIRIES: [GrantExpiry, string][] = [
  ["conversation", "จบแชต"],
  ["1h", "1 ชั่วโมง"],
  ["24h", "24 ชั่วโมง"],
  ["until_revoked", "จนกว่าจะเพิกถอน"],
];

/** The choice that ends with a chat says which one. */
export const expiryLabel = (id: GrantExpiry, label: string, chatTitle?: string) =>
  id === "conversation" && chatTitle ? `${label} “${chatTitle}”` : label;

const STATUS: Record<GrantView["status"], string> = {
  active: "",
  expired: "หมดอายุ",
  revoked: "ถูกเพิกถอน",
  moved: "โฟลเดอร์ถูกย้าย หรือไม่อนุญาตให้ใช้แล้ว",
};
export const statusText = ({ status }: GrantView) => STATUS[status];

const EXPIRY: Record<GrantView["expiryKind"], GrantExpiry> = {
  conversation: "conversation",
  one_hour: "1h",
  twenty_four_hours: "24h",
  until_revoked: "until_revoked",
};
export const expiryOf = ({ expiryKind }: GrantView) => EXPIRY[expiryKind];
export const levelText = (level: GrantLevel) => LEVELS.find(([id]) => id === level)?.[1] ?? level;
