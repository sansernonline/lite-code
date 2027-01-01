/** The words of the evaluation part of the page "Mini Brain" (FR-BRAIN-14, FR-CTX-19). */
import type { BrainConfig, BrainFunctions } from "../../core/brain/brain";
import type { Suite } from "../../core/eval/datasets";
import type { EvalAnswer } from "../../core/eval/evals";
import type { reportOf, Side, Spent } from "../../core/eval/report";
import { ANSWER_TOKENS } from "../../core/eval/run";
import { isErrorClass } from "../../core/providers/stream/errors";
import type { ErrorClass } from "../../core/providers/stream/events";
import { amountText, type MoneySetting } from "../chat/logic/currency";
import type { Found } from "./brain-found";
import { FUNCTION_NAMES } from "./brain-text";

type Report = ReturnType<typeof reportOf>;

export const EVAL_TEXT: Record<Suite, { what: string; sub: string; ways: string; base: string; tested: string }> = {
  brain: {
    what: "ประเมินเปิด/ปิด Mini Brain",
    sub: "ชุดคำถามเดียวกัน ถามโมเดลเดียวกันสองแบบ — ใช้ดูว่าควรเปิดไว้ไหม",
    ways: "แบบหนึ่งให้ Mini Brain ช่วยดูก่อน อีกแบบส่งดิบ",
    base: "เมื่อปิด",
    tested: "เมื่อเปิด",
  },
  context: {
    what: "ประเมินการคัดบริบท",
    sub: "แชตยาวชุดเดียวกัน ถามโมเดลเดียวกันสองแบบ — ใช้ดูว่าการคัดบริบททำให้คำตอบด้อยลงไหม",
    ways: "แบบหนึ่งส่งทั้งแชต อีกแบบส่งเฉพาะที่คัดแล้ว",
    base: "เมื่อส่งทั้งหมด",
    tested: "เมื่อคัดบริบท",
  },
};
export const HOW_SCORED =
  "โปรแกรมให้คะแนนเองจากสัดส่วนข้อเท็จจริงอ้างอิงที่พบในคำตอบ ไม่ใช่คนหรือโมเดลให้คะแนน · ข้อเท็จจริงอ้างอิงยังไม่มีคนยืนยัน · คำถามเป็นข้อมูลสมมติ · ดูแค่ว่ามีข้อเท็จจริงนั้นในคำตอบ จึงแยกไม่ออกถ้าคำตอบบอกค่าถูกแต่สรุปหรือสลับกันผิด";
export const NO_CAP =
  "แอปยังตั้งเพดานค่าใช้จ่ายไม่ได้ จึงไม่หยุดเองเมื่อถึงยอดใด — กด “หยุด” ได้ทุกเมื่อ ส่วนที่ถามไปแล้วคิดเงินตามจริงและนับในค่าใช้จ่ายของแอป";
/** The switches are copied when a run starts. */
export const KEEPS_SWITCHES = "เปลี่ยนสวิตช์ของ Mini Brain ระหว่างรัน มีผลตั้งแต่รอบถัดไป";
export const TOO_LONG = "โมเดลนี้รับข้อความได้ไม่พอสำหรับชุดนี้ — เลือกโมเดลที่รับได้ยาวกว่า";

export const ASSUMED = `คิดจากคำตอบยาวครั้งละ ${ANSWER_TOKENS} โทเค็น — โมเดลที่คิดก่อนตอบอาจใช้เงินมากกว่านี้หลายเท่า · ข้อที่ปลายทางขัดข้องชั่วคราวจะถามซ้ำอีกหนึ่งครั้ง จึงอาจใช้เงินเพิ่ม`;

/** Why comparing with Mini Brain would compare nothing; `null`: it would. */
export function noBrainText(found: Found, isKeyUnreadable: boolean) {
  if (isKeyUnreadable)
    return "อ่านกุญแจของการเชื่อมต่อที่ Mini Brain ใช้ไม่ได้ จึงเทียบไม่ได้ — ตรวจที่หน้า “การเชื่อมต่อ (API key)” หรือเลือกโมเดลอื่นที่หัวข้อ “โมเดลของ Mini Brain” ด้านบนก่อน";
  if (found === "looking") return "กำลังอ่านรายการโมเดลของ Mini Brain…";
  if (found === "none")
    return "Mini Brain ยังไม่มีโมเดลที่ใช้ได้ ถ้ารันตอนนี้จะเสียเวลาและเงินโดยไม่ได้เทียบอะไร — เปิด Ollama หรือ LM Studio แล้วเลือกโมเดลที่หัวข้อ “โมเดลของ Mini Brain” ด้านบนก่อน";
  return null;
}

/** Of what looks at the questions of the set. */
const COMPARED = ["intent", "rewrite", "route"] as const;
/** Why the result would not be that of Mini Brain; `null`: it would. */
export function offFunctionsText(functions: BrainFunctions) {
  const off = COMPARED.filter((name) => !functions[name]).map((name) => `“${FUNCTION_NAMES[name]}”`);
  if (!off.length) return null;
  return `ปิด ${off.join(" และ ")} ไว้ ผลจึงไม่ใช่ของ Mini Brain เต็มชุด — เปิดที่ “ตั้งค่าขั้นสูง” หัวข้อ “หน้าที่ของ Mini Brain” ก่อน`;
}

/** Whether a chat of the user would get older turns added back now. */
export const isBrainPicking = ({ enabled, functions }: Pick<BrainConfig, "enabled" | "functions">) =>
  enabled && functions.intent && functions.context;
export const PICKING = `เปิด “${FUNCTION_NAMES.context}” อยู่ แบบที่คัดแล้วจึงรวมช่วงที่ Mini Brain เพิ่มกลับด้วย`;
export const pickedText = (count: number, all: number) =>
  count
    ? `Mini Brain ช่วยดูช่วงที่ระบบตัดออก ${count} จาก ${all} ข้อที่มีคะแนน — ช่วงที่เพิ่มกลับรวมอยู่ในผลแล้ว`
    : "รอบนี้ระบบคัดเองทั้งหมด — Mini Brain ไม่ได้ช่วยดูข้อใด";

const number = (n: number) => n.toLocaleString("en-US");
export const scoreText = (score: number | null) => (score === null ? "—" : `${(score * 100).toFixed(1)}%`);

export const costText = (usdMicros: number | null, money: MoneySetting) =>
  usdMicros === null
    ? "ค่าใช้จ่ายโดยประมาณ: ไม่ทราบราคาของโมเดลนี้"
    : `ค่าใช้จ่ายโดยประมาณ ${amountText(usdMicros, money)}`;

const spentParts = ({ tokens, costUsdMicros }: Spent, money: MoneySetting) => [
  `${number(tokens)} โทเค็น`,
  costUsdMicros === null ? "ไม่ทราบราคา" : amountText(costUsdMicros, money),
];
export const spentText = (spent: Spent, money: MoneySetting) =>
  `ใช้ไปจริงกับทุกข้อที่มีผล รวมข้อที่ถามไม่สำเร็จ: ${spentParts(spent, money).join(" · ")}`;
export const sideText = (side: Side, money: MoneySetting) =>
  [...spentParts(side, money), `${number(Math.round(side.totalMs / 1000))} วินาที`].join(" · ");

export function resultText(suite: Suite, { better, same, worse, difference, brainCount }: Report) {
  const split = `ดีขึ้น ${better} ข้อ · เท่าเดิม ${same} ข้อ · แย่ลง ${worse} ข้อ`;
  if (difference === null) return "ยังไม่มีข้อที่ได้คะแนนครบทั้งสองแบบ";
  if (suite === "brain" && !brainCount) return "ยังสรุปไม่ได้ — Mini Brain ไม่ได้ดูคำถามข้อใดเลย จึงไม่มีอะไรให้เทียบ";
  const { base, tested } = EVAL_TEXT[suite];
  const points = `${difference > 0 ? "+" : ""}${difference.toFixed(1)}`;
  return `${split} · คะแนน${tested}ต่างจาก${base} ${points} จุดเปอร์เซ็นต์`;
}

export const lookedText = (count: number, all: number) =>
  `Mini Brain ได้ดูคำถาม ${count} จาก ${all} ข้อที่มีคะแนน${count ? " และอาจปรับคำถามก่อนส่ง" : ""}` +
  (count < all ? " — ข้อที่เหลือตอบไม่ทันหรือตอบไม่ได้ จึงส่งคำถามเดิม" : "");

export const failedText = (count: number) => `ถามไม่สำเร็จ ${count} ข้อ — ไม่ได้นับเป็นตอบผิด และไม่ได้อยู่ในคะแนน`;

const FAILURES: Record<ErrorClass, string> = {
  bad_request: "ปลายทางไม่รับคำขอ",
  auth: "กุญแจใช้ไม่ได้",
  quota_exhausted: "โควตาหรือเครดิตหมด",
  context_too_long: "ข้อความยาวเกินที่โมเดลรับได้",
  rate_limited: "ปลายทางจำกัดความถี่",
  server_error: "ปลายทางขัดข้อง",
  timeout: "ปลายทางตอบไม่ทันเวลา",
  stream_cut: "การเชื่อมต่อหลุดกลางคำตอบ",
  unreachable: "ต่อปลายทางไม่ได้",
  bad_response: "อ่านคำตอบไม่ได้",
  local_only: "ให้ใช้เฉพาะโมเดลในเครื่อง",
  place_changed: "ยืนยันไม่ได้ว่าโมเดลรันที่เดิม",
  save_failed: "บันทึกลงเครื่องไม่ได้",
};
const failureText = (code: string | null) => (code && isErrorClass(code) ? FAILURES[code] : "สาเหตุอื่น");
export const answerText = ({ score, errorCode }: EvalAnswer) =>
  score === null ? `ถามไม่สำเร็จ (${failureText(errorCode)})` : scoreText(score);
