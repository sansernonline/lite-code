export type Mode = "chat" | "agent" | "loop";
export type ComposerState = { mode: Mode; stop: string };
export type StartResult = { started: true } | { started: false; message: string; focus: "input" };

export const LOOP_STOP_OPTIONS = ["เทสต์ผ่านทั้งหมด", "ไม่มีของใหม่", "ผู้ตรวจอนุมัติ"];
export const LOOP_MAX_ROUNDS = 6;

export const EMPTY_LOOP_PROMPT = "ยังไม่ได้พิมพ์โจทย์ — พิมพ์สั่งงานด้านบนก่อน หรือเลือกจาก “งานที่คนทำบ่อย”";
export const RUNTIME_REFUSAL_NOTICE = "คำสั่งนี้ถูกปฏิเสธตอนรัน แม้ผ่านการอนุมัติแล้ว — ระบบตรวจซ้ำก่อนทำงานจริงเสมอ";

export const NOT_AVAILABLE =
  "โหมดนี้ยังไม่พร้อมใช้ — ตอนนี้ใช้ได้เฉพาะ “ถามตอบ” กับ “วางแผนก่อนทำ” ในสิทธิ์ “ถามก่อนทุกครั้ง” จึงยังไม่ได้ส่งอะไรออกไป";

export const newComposer = (): ComposerState => ({ mode: "chat", stop: LOOP_STOP_OPTIONS[0] });

export const setMode = (state: ComposerState, mode: Mode): ComposerState => ({ ...state, mode });

export function loopStopNote(state: ComposerState, taskBudgetBaht: number): string {
  if (state.mode !== "loop") return "";
  return `วนจนกว่า ${state.stop} · สูงสุด ${LOOP_MAX_ROUNDS} รอบ · งบ ฿${taskBudgetBaht}`;
}

export function startLoop(state: ComposerState, draft: string): StartResult {
  if (state.mode === "loop" && draft.trim() === "") {
    return { started: false, message: EMPTY_LOOP_PROMPT, focus: "input" };
  }
  return { started: true };
}
