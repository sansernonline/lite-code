/** Mini Brain's words, from the mockup (round 23) and the test cases; only what runs today is claimed. */
import type { BrainConfig, BrainDecision, BrainFunctions, BrainReason } from "../../core/brain/brain";

export const NOTICE_DOWN =
  "สมองเล็กในเครื่องเริ่มไม่ได้ — ส่งข้อความโดยตรงให้แล้ว ตรวจว่าติดตั้งโมเดลในเครื่องแล้วที่หน้า “Mini Brain”";
export const NOTICE_KEY =
  "อ่านกุญแจของการเชื่อมต่อที่เลือกไว้ให้ Mini Brain ไม่ได้ — ส่งข้อความโดยตรงให้แล้ว ตรวจการเชื่อมต่อนั้น หรือเลือกโมเดลอื่นที่หน้า “Mini Brain”";
export const SKIPPED = "สมองเล็กข้ามรอบนี้ — ส่งข้อความเดิมให้แล้ว ไม่มีอะไรถูกแก้";
export const PAUSED =
  "เครื่องนี้ตอบช้ากว่าเวลารอที่ตั้งไว้ ตอนนี้จึงส่งข้อความทันทีโดยไม่รอ Mini Brain แอปจะลองวัดใหม่เป็นระยะ";
/** The turn is stored before it is measured, so nothing says which ones were. */
export const NOT_WAITED = "ไม่ได้รอผล — บางข้อความใช้วัดเวลากับตัวรันในเครื่องนี้";
export const NOT_RUNNING = "ยังไม่ทำงาน";
export const MAIN_SWITCH = "เปิด Mini Brain ทั้งระบบ";
export const FUNCTION_NAMES: Record<keyof BrainFunctions, string> = {
  intent: "แยกแยะเจตนา",
  rewrite: "เกลาคำถาม",
  route: "เลือกเส้นทาง",
  memory: "เขียนความจำ",
  risk: "ประเมินความเสี่ยง (แนะนำเท่านั้น)",
};

type Switches = Pick<BrainConfig, "enabled" | "functions">;
/** What to switch on, and where, for one function to run; `""` when the app's switches are on. */
export function switchesText({ enabled, functions }: Switches, name: keyof BrainFunctions) {
  const off = [!enabled && MAIN_SWITCH, !functions[name] && FUNCTION_NAMES[name]].filter(Boolean);
  if (!off.length) return "";
  const place = functions[name] ? "" : " ใน “ตั้งค่าขั้นสูง”";
  return `เปิดสวิตช์ “${off.join("” และ “")}” ที่หน้า “Mini Brain”${place}`;
}

/** Whether Mini Brain looks at commands. `config` is missing until it is read: then neither is claimed. */
export function riskText(config?: Switches | null) {
  if (!config)
    return `เมื่อเปิด “${FUNCTION_NAMES.risk}” ไว้ Mini Brain ช่วยประเมินคำสั่งที่จะรันด้วย — ยกระดับได้ ลดไม่ได้`;
  const off = switchesText(config, "risk");
  return off
    ? `ตอนนี้ Mini Brain ไม่ได้ช่วยประเมินคำสั่ง — ${off} · การตรวจด้านบนยังทำงานเหมือนเดิม`
    : "Mini Brain ช่วยประเมินคำสั่งที่จะรันด้วย (แนะนำเท่านั้น) — ยกระดับได้ ลดไม่ได้ · แชตที่ปิด Mini Brain ไว้ไม่มีขั้นนี้";
}

const INTENTS: Record<string, string> = {
  question: "ถามคำถาม",
  code_edit: "แก้โค้ด",
  file_task: "จัดการไฟล์",
  web_research: "ค้นข้อมูลบนเว็บ",
  data_analysis: "วิเคราะห์ข้อมูล",
  writing: "งานเขียน",
  planning: "วางแผน",
  chit_chat: "คุยเล่น",
  other: "อื่น ๆ",
};
export const intentText = (intent: string) => INTENTS[intent] ?? intent;

export const REASONS: Record<BrainReason, string> = {
  no_connection: "ไม่มีการเชื่อมต่อในเครื่องที่ใช้ได้",
  no_model: "ไม่พบโมเดล Ministral-3-3B ในการเชื่อมต่อในเครื่อง",
  not_local: "ยืนยันไม่ได้ว่าโมเดลนี้รันในเครื่อง จึงไม่ส่งข้อความให้",
  unreachable: "ต่อตัวรันโมเดล (Ollama หรือ LM Studio) ไม่ได้",
  http_status: "ตัวรันโมเดล (Ollama หรือ LM Studio) ตอบกลับเป็นข้อผิดพลาด",
  too_large: "คำตอบของโมเดลยาวเกินกำหนด",
  bad_body: "อ่านคำตอบของโมเดลไม่ได้",
  off_schema: "คำตอบของโมเดลผิดรูปแบบ",
  abstain: "โมเดลไม่แน่ใจ จึงไม่ตอบ",
  timeout: "ไม่ตอบทันเวลาที่ตั้งไว้",
  too_slow: "เครื่องนี้ตอบช้ากว่าเวลารอ จึงไม่รอ Mini Brain",
  cancelled: "คุณกดหยุดก่อน ข้อความนี้ยังไม่ได้ส่ง",
};

/** Without a model, only these reasons come from lists that were read. */
export const modelText = ({ model, reason }: BrainDecision) =>
  model ??
  (reason === "no_model" || reason === "no_connection" ? "ไม่พบโมเดลในเครื่อง" : "ยังไม่ทราบ — อ่านรายการโมเดลไม่ได้");

/** LM Link can pass the work on, so nothing more is claimed (D173). */
export const SENT_HERE = "ส่งให้ตัวรันในเครื่องนี้";
// Windows reports a closed port as a timeout, and a stop can come before the connection.
const MAY_NOT_HAVE_ARRIVED: (BrainReason | null)[] = ["unreachable", "timeout", "cancelled"];
/** The runtime on this machine has the message for certain. */
export const wasSentHere = (d: BrainDecision) =>
  d.isOnDevice && !!d.promptVersions.intent && !MAY_NOT_HAVE_ARRIVED.includes(d.reason);
