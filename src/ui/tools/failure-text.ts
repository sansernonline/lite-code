import { appLog } from "../app-log";

const CODE = /^[a-z]+(_[a-z]+)*$/;

/** Core's own words for a refused or failed command; a bare code goes to the log, not the screen (FR-EASE-09). */
export function failureText(failure: unknown): string {
  const text = String(failure);
  if (!CODE.test(text)) return text;
  appLog.error("command failed", { code: text });
  return "ทำไม่สำเร็จ — ลองอีกครั้ง";
}
