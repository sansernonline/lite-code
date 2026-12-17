//! What the user reads (FSD UC-EXEC-010, UC-EXEC-040).

/// EXEC-010-E6: a request still open when the user pressed "หยุดทุกงาน".
pub const STOPPED_REQUEST: &str = "หยุดทุกงานแล้ว — คำขอนี้ถูกยกเลิก ไม่มีคำสั่งถูกรัน";

/// EXEC-010-E3.
pub fn timed_out(seconds: u64) -> String {
    format!("คำสั่งใช้เวลาเกิน {seconds} วินาที จึงถูกยุติ — ไม่มีโปรเซสค้างอยู่ ลองรันใหม่ด้วยเวลาที่นานขึ้นหรือแบ่งคำสั่ง")
}

/// FR-EXEC-11: which cap stopped the work and what to do.
pub fn rate_limited(limit: super::Limit) -> String {
    use super::Limit::*;
    let reached = match limit {
        CommandsPerMinute(n) => format!("ถึงเพดาน {n} คำสั่งต่อนาทีแล้ว"),
        FilesPerRun(n) => format!("งานนี้แก้ไฟล์ครบ {n} ไฟล์ตามเพดานต่อรอบแล้ว"),
        BytesPerRun(n) => format!("งานนี้เขียนข้อมูลครบ {n} ไบต์ตามเพดานต่อรอบแล้ว"),
    };
    format!("{reached} จึงหยุดไว้ก่อน — รอสักครู่แล้วลองใหม่ หรือปรับเพดานที่หน้า Execution Policy")
}

/// UC-EXEC-040 step 3: the stop or the resume happened, but its audit row could not be written.
pub const STOPPED_ALL_DONE: &str = "หยุดทุกงานแล้ว";
pub const RESUMED_ALL: &str = "ทำต่อทุกงานแล้ว";
pub const AUDIT_NOT_OPEN: &str = "ยังไม่ได้เปิดฐานข้อมูล";

pub fn not_audited(done: &str, cause: &str) -> String {
    format!("{done} แต่บันทึกลง audit log ไม่ได้ ({cause}) — ปิดแล้วเปิดแอปใหม่ ถ้ายังเป็นอยู่ ส่งข้อความนี้ให้ผู้ดูแล")
}
