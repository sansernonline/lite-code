//! User-facing text, word for word from FSD 4.6 where the FSD gives it.

/// EXEC-010-E1
pub const CAPABILITY_MISSING: &str =
    "agent นี้ไม่ได้รับอนุญาตให้ใช้เครื่องมือนี้ — แก้ขอบเขตที่ ภาพรวมความสามารถ › ผู้ช่วยสำเร็จรูป หรือเปลี่ยน agent";

/// EXEC-010-E2
pub const UNPARSEABLE: &str = "ระบบอ่านคำสั่งนี้ไม่ออก จึงถือว่าเสี่ยงสูงสุด — ตรวจคำสั่งด้วยตาก่อนอนุญาต หรือปฏิเสธ";

/// EXEC-020-E1
pub fn hard_deny(category: &str) -> String {
    format!("คำสั่งนี้ถูกปฏิเสธถาวรเพื่อความปลอดภัย ({category}) — ไม่มีการตั้งค่าใดปลดได้ ให้ agent ทำด้วยวิธีอื่น")
}

/// EXEC-050-E1
pub fn allow_rule_protected(path: &str) -> String {
    format!("เพิ่มไม่ได้: {path} เป็นเส้นทางคุ้มครอง (ระบบควบคุมเวอร์ชัน · ตั้งค่า Lite Code · กุญแจ) — รายการอนุญาตเปิดสิทธิ์ให้ไม่ได้")
}

// The FSD gives no wording for the three below (proposal, reported as a spec gap).
pub fn protected_write(path: &str) -> String {
    format!("คำสั่งนี้เขียน {path} ซึ่งเป็นเส้นทางคุ้มครอง (BR-EXEC-100) — รายการอนุญาตและ hook เปิดสิทธิ์ให้ไม่ได้")
}

pub fn allow_rule_hard_denied(pattern: &str, category: &str) -> String {
    format!("เพิ่มไม่ได้: {pattern} ตรงรายการปฏิเสธถาวร ({category}) — รายการอนุญาตเปิดสิทธิ์ให้ไม่ได้")
}

pub fn allow_rule_too_broad(pattern: &str) -> String {
    format!("เพิ่มไม่ได้: {pattern} กว้างเกินไป — ปิดคำถามได้เฉพาะรายเส้นทางที่พิมพ์เอง")
}

pub const HOOK_BLOCKED: &str = "hook ยับยั้งคำสั่งนี้ก่อนเรียกเครื่องมือ — ดูเหตุผลในร่องรอยของขั้นนี้";

pub const TOO_MANY_COMMANDS: &str =
    "บรรทัดเดียวมีคำสั่งต่อกันมากเกินไป จึงไม่รัน — แบ่งเป็นหลายคำสั่งสั้น ๆ หรือเขียนเป็นไฟล์สคริปต์";

pub fn user_denied(pattern: &str) -> String {
    format!("คำสั่งนี้ตรงรายการปฏิเสธของคุณ ({pattern}) — แก้ได้ที่หน้ากฎอนุญาตคำสั่ง")
}

/// FR-VCS-04; the FSD gives no wording (proposal, reported as a spec gap).
pub fn allow_rule_history_destroying(pattern: &str) -> String {
    format!("เพิ่มไม่ได้: {pattern} ทำลายประวัติ git (บังคับส่งขึ้นต้นทาง · ย้อนสถานะแบบทิ้ง · ลบสาขา) — ต้องอนุมัติเฉพาะครั้งเสมอ")
}

/// NFR-SEC-10 / API-SPEC `command_simulate.disclaimer`; the FSD gives no wording (proposal).
pub const SIMULATE_DISCLAIMER: &str =
    "ผลนี้มาจากการอ่านข้อความคำสั่ง ซึ่งไม่ใช่ขอบเขตความปลอดภัย — ขอบเขตจริงคือ sandbox ระดับระบบปฏิบัติการ";

pub const ALLOW_RULE_HIDDEN: &str =
    "รายการมีการขึ้นบรรทัดใหม่หรืออักขระที่มองไม่เห็น จึงไม่เพิ่ม — พิมพ์ใหม่เป็นบรรทัดเดียว";

pub fn allow_rule_any_program(pattern: &str) -> String {
    format!(
        "เพิ่ม “{pattern}” ไม่ได้ — ต้องขึ้นต้นด้วยชื่อโปรแกรมเต็ม (ไม่มี *) ที่ไม่ใช่ shell ตัวแปลภาษา หรือตัวเรียกโปรแกรมอื่น เพราะจะอนุญาตได้ทุกคำสั่ง — พิมพ์เช่น “npm test *” หรือ “whoami”"
    )
}

pub fn allow_rule_wildcard(pattern: &str) -> String {
    format!(
        "เพิ่ม “{pattern}” ไม่ได้ — พิมพ์คำสั่งเต็มทั้งบรรทัด หรือใช้รูปที่รับ: “npm test *” “npm run <ชื่อ> *” (pnpm และ yarn เช่นกัน) “cargo test *” “cargo check *” “cargo build *” “cargo clippy *” “go test *” “dotnet test *” “git status *” “git add *” โดย * ต้องอยู่ท้ายสุดและเว้นวรรคข้างหน้า"
    )
}

pub fn allow_rule_too_long(limit: usize) -> String {
    format!("เพิ่มไม่ได้: กฎยาวเกิน {limit} ตัวอักษร — พิมพ์ให้สั้นลง")
}
