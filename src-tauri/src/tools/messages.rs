//! What the user and the model read. The two exact texts are from TC-TOOL-019 and TC-TOOL-023.

pub const ALWAYS_REFUSED: &str =
    "เครื่องมือนี้เขียนไฟล์หรือรันคำสั่ง — ระบบอนุญาตเสมอได้เฉพาะรายเส้นทางที่คุณพิมพ์เอง ดูวิธีที่ “ไม่ต้องถามเส้นทางนี้อีก”";

/// `verdict` is "อนุญาต" or "ไม่อนุญาต".
pub fn already_decided(verdict: &str, at: &str) -> String {
    format!("คำขอนี้ตัดสินไปแล้ว ({verdict}เมื่อ {at})")
}

pub const UNKNOWN_TOOL: &str = "ไม่มีเครื่องมือชื่อนี้ — เลือกจากรายการเครื่องมือที่ให้ไว้";
pub const TOOL_OFF: &str = "เครื่องมือนี้ปิดอยู่ในแชตนี้ — เปิดได้ที่สวิตช์เครื่องมือของแชต";
pub const PENDING_NOT_FOUND: &str = "ไม่พบคำขอนี้ (อาจปิดแอปไปแล้ว) — สั่งงานอีกครั้ง";
pub const TOO_MANY_PENDING: &str = "มีคำขอรออนุมัติมากเกินไป — ตัดสินคำขอที่หน้า “คำขอที่รออนุมัติ” ก่อน";
pub const REJECTED: &str = "ผู้ใช้ไม่อนุญาตคำขอนี้ — ไม่มีอะไรถูกเขียนหรือรัน";
pub const BAD_DECISION: &str = "ขอบเขตการอนุญาตนี้ใช้กับคำขอนี้ไม่ได้ — เลือกอนุญาตครั้งเดียวหรือตลอดรอบนี้";
pub const NEEDS_RUN: &str = "อนุญาตตลอดรอบนี้ได้เฉพาะระหว่างรอบการทำงาน — เลือกจากการ์ดขออนุญาตในแชต";
pub const NEEDS_GRANT: &str = "ยังไม่ได้ให้สิทธิ์โฟลเดอร์สำหรับรันคำสั่ง — ให้สิทธิ์โฟลเดอร์โปรเจกต์ก่อนแล้วสั่งใหม่";
pub const NOT_ABSOLUTE: &str = "ต้องระบุเส้นทางเต็มในเครื่องนี้ (ไม่รับเส้นทางสัมพัทธ์หรือเครือข่าย)";
pub const PATH_MOVED: &str = "ตำแหน่งไฟล์เปลี่ยนไปหลังขออนุญาต จึงไม่เขียน — สั่งใหม่เพื่อขออนุญาตอีกครั้ง";
/// `cmd` rewrites the line with it before anything reads the line.
pub const PERCENT_MODIFIER: &str =
    "ไม่รับการแก้ค่าตัวแปรแบบ %ชื่อ:...% ในคำสั่ง เพราะทำให้คำสั่งที่รันต่างจากที่เห็น — พิมพ์ค่าที่ต้องการลงไปตรง ๆ";
pub const FOLDER_MOVED: &str = "โฟลเดอร์ที่จะรันเปลี่ยนไปหลังขออนุญาต จึงไม่รันคำสั่ง — สั่งใหม่เพื่อขออนุญาตอีกครั้ง";
pub const TOO_LARGE: &str = "ไฟล์หรือข้อความใหญ่เกินเพดานของเครื่องมือ — แบ่งเป็นส่วนเล็กลง";
pub const NO_INTERPRETER: &str =
    "ไม่พบตัวแปลภาษาที่ต้องใช้ในเครื่องนี้ (Python หรือ Node.js) — ติดตั้งแล้วเปิดแอปใหม่ Lite Code ไม่ดาวน์โหลดให้เอง";
pub const CANCELLED: &str = "คำสั่งถูกหยุดแล้ว";
pub const STORE_FAILED: &str = "บันทึกข้อมูลไม่ได้ จึงไม่ทำงานนี้ — ปิดแล้วเปิดแอปใหม่";

pub fn bad_arguments(tool: &str) -> String {
    format!("อาร์กิวเมนต์ของ {tool} ไม่ตรงรูปแบบ — ดู schema ของเครื่องมือแล้วเรียกใหม่")
}

/// The name comes from the model, so only its start is repeated.
pub fn unused_argument(tool: &str, name: &str) -> String {
    let name: String = name.chars().take(40).collect();
    format!("{tool} ไม่ใช้ช่อง {name} — เรียกใหม่โดยไม่ส่งช่องนี้")
}

pub fn run_failed(cause: &std::io::Error) -> String {
    format!("ทำงานไม่สำเร็จ: {cause} — ตรวจแล้วลองใหม่")
}

pub fn rule_warning(rule: &str) -> String {
    format!(
        "ไม่ต้องถามเส้นทางนี้อีกหรือไม่\n\n{rule}\n\n\
         การเขียนไฟล์หรือคำสั่งที่ตรงกับรายการนี้จะทำทันทีโดยไม่ถามคุณ จนกว่าจะปิดแอปหรือลบรายการ\n\
         ถ้าคุณไม่ได้พิมพ์รายการนี้เอง ให้ตอบ No"
    )
}

pub const RULE_NOT_CONFIRMED: &str = "ยังไม่ได้เพิ่มรายการ — คำถามจะยังถามทุกครั้ง";

pub const NETWORK_PATH: &str =
    "ไม่รับเส้นทางเครือข่าย (\\\\เครื่อง\\โฟลเดอร์) ในคำสั่งหรือโปรแกรม — คัดลอกไฟล์ลงเครื่องนี้ก่อน แล้วใช้เส้นทางในเครื่อง";
pub const CONTROL_IN_COMMAND: &str =
    "คำสั่งมีการขึ้นบรรทัดใหม่หรืออักขระควบคุม ซึ่ง cmd จะรันไม่ครบตามที่เห็น — เขียนเป็นบรรทัดเดียว (คั่นด้วย &&)";
pub const LOCAL_ONLY_GRANT: &str =
    "มีโฟลเดอร์ “เฉพาะในเครื่อง” ที่คำสั่งอ่านได้ จึงไม่รันคำสั่งหรือโปรแกรม — ยกเลิกสิทธิ์โฟลเดอร์นั้นก่อน หรืออ่านไฟล์ด้วยเครื่องมืออ่านไฟล์";
pub const LOCAL_ONLY_RUN: &str =
    "พื้นที่ทำงานนี้เป็นโหมดเฉพาะในเครื่อง จึงไม่รันคำสั่งหรือโปรแกรมที่ส่งผลกลับไปที่โมเดล — ปิดโหมดนี้ หรือรันคำสั่งเองนอกแชต";
pub const RUN_NEEDS_REQUEST: &str =
    "เครื่องมือนี้เขียนไฟล์หรือรันคำสั่ง — อนุญาตตลอดรอบนี้ได้จากการ์ดขออนุญาตของคำขอจริงเท่านั้น";
pub const STREAM_NAME: &str = "ชื่อไฟล์มีเครื่องหมาย : (สตรีมซ่อน) — ใช้ชื่อไฟล์ธรรมดา";
pub const UNKNOWN_CHAT: &str = "ไม่พบแชตนี้ — เปิดแชตจากรายการแชตหรือเริ่มแชตใหม่ แล้วลองอีกครั้ง";

pub const GRANT_NOT_CONFIRMED: &str = "ไม่ได้ให้สิทธิ์เพิ่ม — สิทธิ์เดิมยังคงอยู่เท่าเดิม";
pub const GRANT_NOT_FOUND: &str = "ไม่พบสิทธิ์นี้ หรือหมดอายุ/ถูกเพิกถอนแล้ว — ให้สิทธิ์ใหม่";
pub const UNKNOWN_WORKSPACE: &str = "ไม่พบพื้นที่ทำงานนี้ — เปิดแชตจากรายการแชตแล้วลองอีกครั้ง";
pub const REVOKE_NOT_STORED: &str =
    "เพิกถอนแล้วในตอนนี้ แต่บันทึกลงเครื่องไม่ได้ สิทธิ์อาจกลับมาเมื่อเปิดแอปใหม่ — ปิดแล้วเปิดแอปและตรวจที่ ไฟล์ที่อนุญาต";

pub const GRANT_CHANGED: &str =
    "สิทธิ์ของโฟลเดอร์นี้เปลี่ยนไประหว่างรอคำตอบ จึงไม่ได้บันทึก — ตรวจที่ ไฟล์ที่อนุญาต แล้วทำใหม่";

fn terms(grant: &crate::fs::Grant) -> (&'static str, &'static str) {
    use crate::fs::{GrantExpiry, GrantLevel};
    let level = match grant.level {
        GrantLevel::ReadOnly => "อ่านอย่างเดียว",
        GrantLevel::RwAsk => "อ่านและเขียน (ถามก่อนเขียน)",
        GrantLevel::RwNoask => "อ่านและเขียนโดยไม่ถาม",
    };
    let until = match grant.expiry_kind {
        GrantExpiry::Conversation => "จนจบบทสนทนานี้",
        GrantExpiry::OneHour => "1 ชั่วโมง",
        GrantExpiry::TwentyFourHours => "24 ชั่วโมง",
        GrantExpiry::UntilRevoked => "จนกว่าคุณจะเพิกถอน",
    };
    (level, until)
}

/// `old` is what this grant ends; `picked` is the folder chosen when it leads somewhere else.
pub fn grant_warning(
    grant: &crate::fs::Grant,
    old: Option<&crate::fs::Grant>,
    picked: Option<&std::path::Path>,
) -> String {
    let (level, until) = terms(grant);
    let models = match grant.local_only {
        true => "ส่งเนื้อหาให้เฉพาะโมเดลในเครื่อง",
        false => "ส่งเนื้อหาให้โมเดลบนคลาวด์ได้",
    };
    let elsewhere = picked.map_or(String::new(), |picked| {
        format!("\n\nที่คุณเลือกคือ {} ซึ่งพาไปยังโฟลเดอร์ด้านบน", picked.display())
    });
    let replaced = old.map_or(String::new(), |old| {
        let (level, until) = terms(old);
        let whose = match &old.conversation_id {
            Some(chat) if Some(chat) != grant.conversation_id.as_ref() => " ของอีกแชตหนึ่ง",
            _ => "",
        };
        format!("\nแทนสิทธิ์เดิม{whose}: {level} · {until}")
    });
    format!(
        "ให้ agent เข้าถึงโฟลเดอร์นี้หรือไม่\n\n{}{elsewhere}\n\nสิทธิ์: {level}\nนาน: {until}\n{models}{replaced}\n\n\
         ถ้าคุณไม่ได้ขอเอง ให้ตอบ No",
        grant.path.display()
    )
}

pub fn not_run(cause: &str) -> String {
    format!("{cause} — ไม่มีอะไรถูกเขียนหรือรัน")
}
