/** API-SPEC 5.6. The message is built from the class and status only: a provider's body may echo the key. */
import { FAILURE_MESSAGE } from "../connections/status";
import type { Capability } from "../registry/types";
import type { ErrorClass, StreamEvent } from "./events";

const RETRYABLE: readonly ErrorClass[] = ["rate_limited", "server_error", "timeout", "stream_cut", "unreachable"];
export const isRetryable = (code: string | null) => RETRYABLE.some((errorClass) => errorClass === code);

const code = (status?: number) => (status ? ` (รหัส ${status})` : "");
const refused = (status?: number) =>
  `ปลายทางปฏิเสธคำขอ${code(status)} — ตรวจกุญแจหรือคำขอ ระบบไม่ลองซ้ำเพราะจะได้ผลเดิม`;

const MESSAGES: Record<ErrorClass, (status?: number) => string> = {
  bad_request: refused,
  auth: refused,
  quota_exhausted: () => "โควตาหรือเครดิตของเส้นทางนี้หมด — สลับเส้นทาง หรือเติมเครดิตแล้วลองใหม่",
  context_too_long: () => "บทสนทนายาวเกินที่โมเดลรับได้ — ย่อบริบทหรือเริ่มแชตใหม่",
  rate_limited: () => "ปลายทางจำกัดความถี่การเรียก (รหัส 429) — รอสักครู่แล้วลองใหม่",
  server_error: (status) => `ปลายทางขัดข้อง${code(status)} — ลองใหม่ภายหลัง หรือสลับเส้นทาง`,
  timeout: () => "ปลายทางไม่ตอบภายในเวลาที่กำหนด — ลองใหม่ หรือสลับเส้นทาง",
  stream_cut: () => "การเชื่อมต่อหลุดระหว่างรับคำตอบ — เก็บส่วนที่ได้แล้วไว้ให้ กด “ลองต่อ” หรือสลับเส้นทาง",
  unreachable: () => FAILURE_MESSAGE.unreachable,
  bad_response: () => "ปลายทางส่งข้อมูลที่อ่านไม่ได้ — สลับเส้นทาง หรือตรวจที่อยู่ปลายทาง",
  local_only: () =>
    "แชตนี้ให้ใช้เฉพาะโมเดลในเครื่อง และยืนยันไม่ได้ว่าโมเดลนี้รันในเครื่อง แอปไม่ได้ส่งคำขอนี้ — เลือกโมเดลในเครื่องที่ปุ่มโมเดล",
  place_changed: () =>
    "ยืนยันไม่ได้แล้วว่าโมเดลนี้ยังรันที่เดิม แอปไม่ได้ส่งคำขอนี้ — ตรวจว่าตัวรันเปิดอยู่ และดูที่ปุ่มโมเดล แล้วลองใหม่",
  save_failed: () => "บันทึกลงเครื่องไม่ได้ระหว่างทำงาน จึงหยุดรอบนี้ — ตรวจพื้นที่ว่างในเครื่องแล้วลองใหม่",
};

export const isErrorClass = (text: string): text is ErrorClass => Object.hasOwn(MESSAGES, text);

const FEATURE_NAMES: [Capability, RegExp][] = [
  ["streaming", /\bstream(ing)?\b/i],
  ["toolCalling", /\btools?\b|tool_choice|tool_config|function[ _-]?(call|declaration)/i],
  [
    "jsonSchema",
    /response_?format|json_schema|output_config\.format|response_?(json_?)?schema|structured output|json mode/i,
  ],
  ["vision", /\b(images?|vision)\b|image_url|inline_?data|multimodal/i],
];

/** `body` is only matched against, never kept. */
export function errorEvent(errorClass: ErrorClass, status?: number, body = ""): StreamEvent {
  const isFeatureRefusal = errorClass === "bad_request" && (status === 400 || status === 422);
  const refusedFeatures = isFeatureRefusal ? FEATURE_NAMES.filter(([, name]) => name.test(body)).map(([c]) => c) : [];
  return {
    type: "error",
    errorClass,
    isRetryable: isRetryable(errorClass),
    message: MESSAGES[errorClass](status),
    ...(refusedFeatures.length ? { refusedFeatures } : {}),
  };
}
