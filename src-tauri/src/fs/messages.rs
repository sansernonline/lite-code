//! User-facing text, word for word from FSD 4.6 where the FSD gives it.

/// FS-010-E1
pub fn path_not_found(path: &str) -> String {
    format!("เพิ่ม {path} ไม่ได้: ไม่พบโฟลเดอร์นี้หรือระบบปฏิบัติการไม่ให้เปิด — ตรวจ path แล้วลองใหม่")
}

/// FS-010-E2
pub const PROTECTED_GRANT: &str = "ให้สิทธิ์ path นี้ไม่ได้ เพราะเป็นเส้นทางคุ้มครอง (BR-EXEC-100)";

// The FSD gives no wording for the ones below (proposal, reported as a spec gap).
pub const CONVERSATION_MISSING: &str =
    "สิทธิ์แบบสิ้นสุดเมื่อจบบทสนทนาต้องผูกกับบทสนทนา — เปิดบทสนทนาก่อนแล้วให้สิทธิ์ใหม่";

pub fn secret_file(path: &str) -> String {
    format!("{path} เป็นไฟล์ความลับ (FR-FS-03) — ระบบไม่ให้ agent อ่านเสมอ แม้อยู่ในโฟลเดอร์ที่อนุญาต")
}

pub fn no_grant(path: &str) -> String {
    format!("ยังไม่ได้อนุญาต {path} หรือสิทธิ์หมดอายุ/ถูกเพิกถอนแล้ว — ให้สิทธิ์ใหม่ที่หน้า “โฟลเดอร์และสิทธิ์ไฟล์”")
}

pub fn read_only(path: &str) -> String {
    format!("{path} ได้สิทธิ์อ่านอย่างเดียว จึงเขียนไม่ได้ — ถ้าต้องการให้แก้ เปลี่ยนระดับสิทธิ์ที่หน้า “โฟลเดอร์และสิทธิ์ไฟล์”")
}

pub fn protected_write(path: &str) -> String {
    format!("{path} เป็นเส้นทางคุ้มครอง (BR-EXEC-100) — สิทธิ์ไฟล์เปิดการเขียนให้ไม่ได้")
}

/// TC-FS-033
pub const MASK_FAILED: &str = "ปกปิดข้อมูลก่อนส่งไม่สำเร็จ จึงไม่ได้ส่งไปคลาวด์ — ใช้โมเดลในเครื่องแทน หรือลองใหม่";

/// FSD (FR-FS-15)
pub const NETWORK_TOOL_LOCKED: &str =
    "เปิดไม่ได้: โหมดใช้เฉพาะโมเดลในเครื่องปิดเครื่องมือที่ต่อเน็ตไว้ — ปิดโหมดนี้ก่อน";

/// TC-EXEC-030: shown on the approval card and the rollback screen.
pub const CHECKPOINT_SCOPE: &str = "ย้อนคืนได้เฉพาะไฟล์ในเครื่อง — ผลข้างเคียงภายนอก เช่น โค้ดที่ส่งขึ้นต้นทาง ข้อความที่ส่งออก หรือการเรียก API ย้อนคืนไม่ได้";

/// TC-EXEC-045 gives the disk-full wording; other causes reuse its shape.
pub fn checkpoint_failed(err: &std::io::Error) -> String {
    if err.kind() == std::io::ErrorKind::StorageFull {
        return "สร้างจุดกู้คืนไม่ได้ (พื้นที่ดิสก์ไม่พอ) จึงไม่รันคำสั่งที่จะแก้ไฟล์ — เว้นพื้นที่ แล้วลองใหม่".into();
    }
    format!("สร้างจุดกู้คืนไม่ได้ ({err}) จึงไม่รันคำสั่งที่จะแก้ไฟล์ — แก้สาเหตุ แล้วลองใหม่")
}

/// TC-FS-027
pub fn write_failed(name: &str, cause: &std::io::Error) -> String {
    format!("เขียน {name} ไม่สำเร็จ: {cause} — ไฟล์เดิมยังไม่ถูกแก้ ลองใหม่หลังแก้สาเหตุ")
}

pub const WRITE_REJECTED: &str = "ผู้ใช้ไม่อนุมัติการเขียนไฟล์นี้ — ไฟล์ไม่ถูกแก้ ให้เสนอวิธีอื่นหรือถามผู้ใช้ก่อน";

pub const LOCAL_ONLY_MODE: &str =
    "workspace นี้อยู่ในโหมดใช้เฉพาะโมเดลในเครื่อง จึงไม่ส่งเนื้อหาไปคลาวด์ — เลือกโมเดลในเครื่อง หรือปิดโหมดนี้ก่อน";

pub const EMPTY_SEARCH: &str = "ค้นด้วยคำว่างไม่ได้ เพราะจะได้ทุกบรรทัดของทุกไฟล์ — ใส่คำที่ต้องการค้นแล้วลองใหม่";

pub fn local_only_path(path: &str) -> String {
    format!("ไม่ส่ง {path} ไปคลาวด์: โฟลเดอร์นี้ตั้งให้ส่งเฉพาะโมเดลในเครื่อง — เลือกโมเดลในเครื่อง หรือแก้สิทธิ์ที่หน้า “โฟลเดอร์และสิทธิ์ไฟล์”")
}

pub fn rollback_skipped(path: &str) -> String {
    format!(
        "ไม่ได้ย้อนคืน {path}: โฟลเดอร์ของไฟล์ถูกเปลี่ยนไปชี้ที่อื่นหลังบันทึกจุดกู้คืน หรือเป็นเส้นทางคุ้มครอง — ตรวจไฟล์นี้เอง"
    )
}
