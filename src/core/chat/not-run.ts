/** Why the loop did not run a call. `callsOf` reads these back. */
export const MAX_ROUNDS = 25;
export const LIMIT_REACHED = `ครบ ${MAX_ROUNDS} รอบของคำถามนี้แล้ว จึงไม่ได้ทำ`;
export const CUT_BEFORE_RUN = "คำตอบของโมเดลถูกตัดก่อนจบ จึงไม่ได้ทำ";
export const NOT_RECORDED = "บันทึกลงเครื่องไม่ได้ จึงไม่ได้ทำ";
export const NOT_OFFERED = "ยังไม่เปิดให้โมเดลใช้เครื่องมือ จึงไม่ได้ทำ";
export const NOT_THIS_ROUND = "เครื่องมือนี้ไม่ได้เปิดให้ใช้ในรอบนี้ จึงไม่ได้ทำ";
export const BAD_ARGUMENTS =
  "อาร์กิวเมนต์ไม่ใช่ JSON object ที่อ่านได้ จึงไม่ได้ทำ — ส่งคำสั่งเครื่องมือใหม่ให้ถูกรูปแบบ";
