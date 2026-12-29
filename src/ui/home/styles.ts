/** The four styles of work of the plan page: their steps, their model and what they will ask for. */
import type { ModelChoice } from "../../core/chat/models";
import type { Chooser } from "../../core/chat/turn";
import type { ToolList } from "../../core/tools/commands";

export type StyleId = "fast" | "balanced" | "deep" | "local";
export interface Step {
  id: string;
  text: string;
  /** What the app does at this step; gone once the user rewrites it. */
  hint?: string;
}

// Only what the app really does: one model, its own approval gate, no figure that is not measured.
export const STYLES: { id: StyleId; name: string; about: string }[] = [
  { id: "fast", name: "เร็ว", about: "ตอบจากข้อความที่พิมพ์ ไม่ใช้เครื่องมือในรอบแรก เหมาะกับงานง่าย" },
  { id: "balanced", name: "สมดุล", about: "ค่าเริ่มต้น — ใช้เครื่องมือได้ และถามตามกฎที่ตั้งไว้" },
  { id: "deep", name: "ละเอียด", about: "เพิ่มขั้นตรวจทานก่อนสรุป โดยใช้โมเดลเดียวกัน" },
  { id: "local", name: "ในเครื่อง", about: "ใช้เฉพาะโมเดลที่รันในเครื่องนี้" },
];

const step = (id: string, text: string, hint?: string): Step => ({ id, text, hint });

const BALANCED = [
  step("read", "อ่านไฟล์ที่เกี่ยวข้องในโฟลเดอร์งาน", "อ่านได้เฉพาะที่คุณอนุญาตไว้"),
  step("propose", "ไล่หาสาเหตุ แล้วเสนอวิธีแก้ให้ดูก่อน"),
  step("ask", "ขออนุญาตคุณก่อนแก้ไฟล์", "แอปหยุดรอคุณตามกฎที่ตั้งไว้"),
  step("check", "แก้ไฟล์แล้วตรวจผล", "การรันคำสั่งผ่านกฎเดียวกัน"),
];

const DEFAULT_STEPS: Record<StyleId, Step[]> = {
  fast: [
    step("take", "อ่านสิ่งที่คุณส่งมา", "รอบแรกไม่ใช้เครื่องมือ จึงไม่แตะไฟล์ในเครื่อง"),
    step("answer", "ตอบกลับในรอบเดียว"),
  ],
  balanced: BALANCED,
  deep: [...BALANCED, step("review", "ตรวจทานผลของตัวเองอีกรอบ แล้วบอกว่าข้อไหนยังไม่ได้ตรวจ")],
  local: [
    step("read", "อ่านไฟล์ที่เกี่ยวข้องในโฟลเดอร์งาน", "อ่านได้เฉพาะที่คุณอนุญาตไว้"),
    step("answer", "ประมวลผลด้วยโมเดลในเครื่อง แล้วสรุปให้คุณ"),
  ],
};

export const defaultSteps = (style: StyleId): Step[] => DEFAULT_STEPS[style];

/** The one message of the job: it is also the plan kept in its history (FR-EASE-04). */
export function planMessage(prompt: string, steps: readonly Step[]) {
  const lines = steps.map((s) => s.text.trim()).filter(Boolean);
  if (!lines.length) return prompt.trim();
  return `${prompt.trim()}\n\nทำตามขั้นตอนนี้:\n${lines.map((text, i) => `${i + 1}. ${text}`).join("\n")}`;
}

type Picked = { choice?: ModelChoice; chosenBy?: Chooser; isGone?: boolean };

/** The local style never leaves the machine; no style swaps in a model nobody chose for one that is gone. */
export function planModel(
  choices: readonly ModelChoice[],
  remembered: Picked,
  pickedId: string,
  style: StyleId,
): Picked {
  if (pickedId && !choices.some((c) => c.id === pickedId)) return { isGone: true };
  const usable = style === "local" ? choices.filter((c) => c.route.dataRoute === "on_device") : choices;
  const picked = usable.find((c) => c.id === pickedId);
  if (picked) return { choice: picked, chosenBy: "user" };
  if (usable.some((c) => c.id === remembered.choice?.id)) return remembered;
  return style === "local" ? { choice: usable[0], chosenBy: "system" } : {};
}

const ASKS: Record<string, string> = {
  fs_read: "อ่านไฟล์",
  fs_list: "ดูรายชื่อไฟล์",
  fs_search: "ค้นในไฟล์",
  fs_write: "แก้ไฟล์",
  shell: "รันคำสั่ง",
  code: "รันโค้ด",
  web: "เปิดเว็บ",
};
const NOTHING = "ไม่ต้องขออนุญาตอะไร";

/**
 * How often it will ask is not known before the model runs, so what it asks before is said.
 * `undefined`: the list is being read; `null`: it cannot be.
 */
export function askNote(style: StyleId, list: ToolList | null | undefined) {
  if (style === "fast") return `${NOTHING} — แบบเร็วไม่ให้โมเดลใช้เครื่องมือในรอบแรก`;
  if (list === undefined) return "กำลังอ่านรายการเครื่องมือ…";
  if (!list) return "ยังไม่ทราบ — อ่านรายการเครื่องมือไม่ได้ ทุกเครื่องมือยังผ่านการอนุมัติตามกฎเดิม";
  const names = list.tools
    .filter((group) => group.enabled)
    .flatMap((group) => group.functions)
    .filter((f) => f.policy !== "allow_always")
    .map((f) => ASKS[f.name] ?? f.name);
  if (!names.length) return `${NOTHING} — ไม่มีเครื่องมือที่ต้องถาม`;
  return `นับล่วงหน้าไม่ได้ — จะถามก่อน${names.join(" · ")} ยกเว้นที่คุณตั้งให้ไม่ต้องถามไว้แล้ว`;
}
