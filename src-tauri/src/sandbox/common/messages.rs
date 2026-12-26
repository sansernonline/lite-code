//! User-facing text, word for word from FSD 4.7 and TC-SBX-016 where they give it.

/// UC-SBX-020 step 3; the reason and the fix follow it.
pub const READ_ONLY_BANNER: &str = "โหมดอ่านอย่างเดียว: กล่องจำกัดสิทธิ์ของระบบใช้ไม่ได้บนเครื่องนี้";

/// SBX-020-E1
pub const WRITE_READ_ONLY: &str =
    "เขียนไฟล์ไม่ได้: กล่องจำกัดสิทธิ์ของระบบใช้ไม่ได้ จึงเปิดให้อ่านอย่างเดียวเท่านั้น — ดูวิธีแก้ที่หน้า “ระดับความระวัง”";

/// SBX-010-E1
pub const DENIED_AT_RUN: &str = "คำสั่งนี้ถูกปฏิเสธตอนรัน แม้ผ่านการอนุมัติแล้ว — ระบบตรวจซ้ำก่อนทำงานจริงเสมอ";

/// SBX-020-A2
pub const ORG_LOCKED: &str = "ผู้ดูแลระบบกำหนดให้เปิดตลอด";

/// HOOK-010-E2, TC-SBX-016
pub const PROJECT_ITEM_UNTRUSTED: &str =
    "hook นี้มาจากโครงการ ไม่ใช่ของคุณ จึงไม่โหลดอัตโนมัติ — ตรวจแล้วกดอนุญาตเองถ้าเชื่อถือ";

// The FSD gives no wording for the four below (proposal, reported as a spec gap).
pub const RUN_READ_ONLY: &str =
    "รันคำสั่งไม่ได้: กล่องจำกัดสิทธิ์ของระบบใช้ไม่ได้ จึงเปิดให้อ่านอย่างเดียวเท่านั้น — ดูวิธีแก้ที่หน้า “ระดับความระวัง”";

pub const NO_BACKEND: &str =
    "รุ่นนี้ยังไม่มีกล่องจำกัดสิทธิ์สำหรับระบบปฏิบัติการนี้ — รอรุ่นถัดไป ระหว่างนี้อ่านไฟล์ได้อย่างเดียว";

/// FR-SBX-03: the impact, shown before the user confirms.
pub const DISABLE_WARNING: &str = "คำสั่งถัดไป 1 คำสั่งจะรันโดยไม่มีกล่องจำกัดสิทธิ์: เขียนไฟล์ได้ทุกที่ที่บัญชีของคุณเขียนได้ และต่อเครือข่ายได้ทุกโดเมน · คำสั่งต่อจากนั้นกลับเข้ากล่องเอง";

/// What the user types to confirm the one-time disable.
pub const DISABLE_CONFIRM: &str = "ปิดเฉพาะครั้งนี้";

/// UC-SBX-020 step 3: how to fix the cause shown in the banner.
pub const NO_BACKEND_REMEDY: &str = "อัปเดต Lite Code เป็นรุ่นที่มีกล่องจำกัดสิทธิ์สำหรับระบบนี้ แล้วเปิดแอปใหม่";

/// `netallow_add` with a value that is not a bare host name (proposal: the FSD gives no wording).
pub const DOMAIN_INVALID: &str =
    "ใส่ได้เฉพาะชื่อโดเมน เช่น api.example.com — ไม่ต้องมี https://, พอร์ต, @ หรือช่องว่าง";

/// FR-SBX-06: the file changed between the review and the allow (proposal: the FSD gives no wording).
pub const PROJECT_ITEM_CHANGED: &str =
    "ไฟล์นี้ถูกแก้หลังจากที่คุณเปิดดู จึงยังไม่อนุญาต — เปิดดูเนื้อหาล่าสุดแล้วกดอนุญาตอีกครั้ง";
