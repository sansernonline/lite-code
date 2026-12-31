/** Words of the memory page (mockup round 23). */
import type { BrainConfig } from "../../core/brain/brain";
import type { MemoryEdited, MemoryItem, MemoryTier } from "../../core/memory/memory";
import { switchesText } from "../brain/brain-text";
import { failureText } from "../tools/failure-text";

export const TIERS: { tier: MemoryTier; title: string; hint: string }[] = [
  {
    tier: "session",
    title: "ชั้นแชต (session) — หมดอายุเมื่อจบแชต",
    hint: "เป้าหมาย ข้อจำกัด ของค้าง และการตัดสินใจของแชตนี้ — คงอยู่แม้สลับโมเดล",
  },
  {
    tier: "project",
    title: "ชั้นโครงการ — อยู่จนกว่าจะลบ",
    hint: "ข้อเท็จจริงที่ใช้ซ้ำทุกแชตใน workspace นี้",
  },
  { tier: "user", title: "ชั้นผู้ใช้ — อยู่จนกว่าจะลบ", hint: "ความชอบส่วนตัวที่ใช้ร่วมกันทุก workspace" },
];

const SUB = "ความจำ 3 ชั้น";
const YOURS = "คุณแก้และลบได้ทุกรายการ";

const CHAT_SWITCH = "เลือก “เปิด” ที่แถว Mini Brain ในเมนู “ตัวเลือกเพิ่มเติม” ของแชตนี้";
type Switches = Pick<BrainConfig, "enabled" | "functions" | "chatEnabled">;

/** What the page says of who writes. `config` is missing until it is read: then nothing is claimed. */
export function noteText(config?: Switches | null) {
  if (!config) return { goTo: "home", sub: `${SUB} — ${YOURS}`, empty: `กด “เพิ่ม” เพื่อเขียนเองได้ ${YOURS}` };
  const byApp = switchesText(config, "memory");
  const steps = [byApp, config.chatEnabled === false && CHAT_SWITCH].filter(Boolean);
  if (!steps.length)
    return {
      goTo: "home",
      sub: `${SUB} — Mini Brain เขียนให้อัตโนมัติ ${YOURS}`,
      empty: `พอคุยกันไปสักพัก Mini Brain จะจดเป้าหมาย ข้อจำกัด และข้อเท็จจริงที่ใช้ซ้ำไว้ให้ ${YOURS}`,
    };
  const off = `ตอนนี้ Mini Brain ไม่ได้เขียนให้ — ${steps.join(" แล้ว")}`;
  return { goTo: byApp ? "brain" : "home", sub: `${SUB} · ${off}`, empty: `${off} หรือกด “เพิ่ม” เพื่อเขียนเอง` };
}

const FAILURES: Record<string, string> = {
  memory_conflict: "รายการนี้ถูกปรับปรุงพร้อมกัน — โหลดเวอร์ชันล่าสุดให้แล้ว ตรวจแล้วแก้ซ้ำอีกครั้ง",
  memory_unreadable: "อ่านไฟล์ความจำนี้ไม่ได้ — ต้องเป็นไฟล์ข้อความที่ส่งออกจาก Lite Code",
  memory_key: "เก็บข้อความนี้ไม่ได้ เพราะมีกุญแจหรือรหัสของบริการ — ใส่กุญแจที่หน้า “การเชื่อมต่อ (API key)” แทน",
  memory_full: "ความจำเต็มแล้ว — ลบรายการที่ไม่ใช้ก่อน แล้วลองอีกครั้ง",
  memory_file_failed: "เปิดไฟล์ความจำไม่ได้ — แก้รายการในตารางด้านล่างแทนได้",
};

export const GONE = "รายการนี้ถูกลบไปแล้ว — กดบันทึกอีกครั้งเพื่อเก็บข้อความของคุณเป็นรายการใหม่";

export const memoryFailure = (failure: unknown) => FAILURES[String(failure)] ?? failureText(failure);

export const authorText = ({ author }: MemoryItem) => (author === "user" ? "คุณ" : "Mini Brain");

export function usedText(at: number | null, now = Date.now()) {
  if (at === null) return "ยังไม่ได้ใช้";
  const minutes = Math.floor((now - at) / 60_000);
  if (minutes < 1) return "เมื่อครู่";
  if (minutes < 60) return `${minutes} นาทีก่อน`;
  if (minutes < 24 * 60) return `${Math.floor(minutes / 60)} ชั่วโมงก่อน`;
  return new Date(at).toLocaleDateString("th-TH", { day: "numeric", month: "short", year: "numeric" });
}

export const importedText = ({ added, skipped }: { added: number; skipped: number }) =>
  `นำเข้าแล้ว ${added} รายการ` + (skipped ? ` · ข้าม ${skipped} รายการที่มีอยู่แล้ว` : "");

/** `""` when the outside edit changed nothing. */
export function editedText({ changed, refused }: MemoryEdited) {
  const parts = [
    changed ? `รับการแก้จากไฟล์แล้ว ${changed} รายการ` : "",
    refused ? `รับไม่ได้ ${refused} รายการ เพราะถูกแก้พร้อมกันในแอป ยาวเกินไป หรือมีกุญแจของบริการ` : "",
  ];
  return parts.filter(Boolean).join(" · ");
}
