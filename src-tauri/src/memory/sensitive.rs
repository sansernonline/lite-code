//! What is never kept without being told (BR-MEM-020). Code decides, not the model, and a doubtful line
//! counts as sensitive: leaving out a note costs little.
use crate::keychain::redact;
use regex::Regex;
use std::sync::LazyLock;

/// Digits in a row, with spaces or dashes between them: cards, accounts, id and phone numbers.
const LONG_NUMBER: &str = r"\d(?:[ .-]{0,2}\d){8,}";

static RULES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        LONG_NUMBER,
        // Passwords, codes, cards and accounts by name.
        "รหัสผ่าน|รหัสลับ|รหัสเข้า|พาสเวิร์ด|พาสเวิด|พาสโค้ด|โอทีพี|เลขบัตร|เลขที่บัตร|บัตรประชาชน|บัตรเครดิต|บัตรเดบิต|เลขบัญชี|เลขที่บัญชี|บัญชีธนาคาร|หนังสือเดินทาง|พาสปอร์ต",
        r"(?-u:\b)(?:password|passwd|passcode|passphrase|pwd|pin|otp|cvv|cvc|passport|ssn|iban|(?:credit|debit) ?card|card number|account number|bank account)s?(?-u:\b)",
        r"(?:เลข|รหัส)\s*พิน|พิน\s*(?:atm|เอทีเอ็ม|บัตร|คือ|เป็น|[:=]|\d)|พิน.{0,30}?\d{4}|(?:atm|เอทีเอ็ม).{0,20}?\d{4}",
        // "รหัส" is any code: which ones are harmless cannot be told, so one that is given counts.
        r"รหัส.{0,30}?(?:คือ|เป็น|[:=]|\d{4,})",
        r"(?-u:\b)(?:pw|pass)\s*[:=]",
        r"(?:กุญแจ|คีย์|โทเคน|token|secret|(?-u:\b)key)\S{0,20}?\s*(?:คือ|เป็น|[:=]|(?-u:\b)is(?-u:\b))",
        r"-----begin ",
        // Health.
        "โรค|เบาหวาน|ความดัน(?:โลหิต|สูง|ต่ำ)|มะเร็ง|แพ้|ป่วย|ตั้งครรภ์|ตั้งท้อง|ผลเลือด|ผลตรวจ(?:เลือด|สุขภาพ|ร่างกาย)|กินยา|ทานยา|ยาประจำ|ซึมเศร้า|ไบโพลาร์|เอชไอวี|กรุ๊ปเลือด|หมู่เลือด|ผ่าตัด|หมอนัด|วินิจฉัย|หอบหืด|ลมชัก|ไมเกรน|จิตแพทย์|จิตเวช|ไทรอยด์|(?:น้ำตาล|ไขมัน)ในเลือด|วัคซีน|สุขภาพของ(?:ฉัน|ผม|ดิฉัน|เรา|แม่|พ่อ)|ประวัติสุขภาพ|คอเลสเตอรอล",
        r"(?-u:\b)(?:diabet\w*|cancer|diagnosis|diagnosed|prescription|medications?|allerg\w*|hiv|pregnan\w*|blood (?:type|pressure|sugar|test)|depression|asthma|surgery|disease|illness|mental health|epilep\w*|cholesterol|migraines?)(?-u:\b)",
        // Where a person lives.
        r"ที่อยู่\s*(?:จัดส่ง|ของ|บ้าน|ปัจจุบัน|ตาม|คือ|:|\d)|บ้านเลขที่|(?:บ้าน|พัก|อาศัย)(?:ของ\S{1,6})?อยู่(?:ที่|แถว)|ถนน|ซอย\S{0,20}?\s*\d|ตำบล|อำเภอ|แขวง|หมู่ที่|หมู่บ้าน|รหัสไปรษณีย์",
        r"(?-u:\b)(?:(?:home|shipping|mailing|postal|street|billing|my) address|zip ?code|i live (?:at|in)|\d{1,5} (?:\w+ ){1,3}(?:street|st|road|rd|avenue|ave|lane|soi))(?-u:\b)",
        // Long letters and digits together look like a key nobody named.
        r"(?-u:\b)(?:[a-z]*\d+[a-z]|[a-z]+\d)[a-z0-9]{18,}(?-u:\b)",
    ]
    .iter()
    .map(|rule| Regex::new(&format!("(?i){rule}")).expect("pattern compiles"))
    .collect()
});

static DATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?-u:\b)(?:\d{4}-\d{2}-\d{2}|\d{1,2}[/-]\d{1,2}[/-]\d{4})(?-u:\b)")
        .expect("compiles")
});

/// Digits of every script as 0-9, and nothing that does not show: a number cannot hide in them.
fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{206f}' | '\u{feff}'))
        .map(|c| match c {
            '๐'..='๙' => digit(c, '๐'),
            '\u{ff10}'..='\u{ff19}' => digit(c, '\u{ff10}'),
            '\u{a0}' | '\t' => ' ',
            '‐'..='―' | '−' => '-',
            other => other,
        })
        .collect()
}

fn digit(c: char, zero: char) -> char {
    char::from(b'0' + (c as u32 - zero as u32) as u8)
}

pub fn is_sensitive(text: &str) -> bool {
    let plain = plain(text);
    let undated = DATE.replace_all(&plain, "-/-");
    is_key(&plain)
        || RULES.iter().any(|rule| rule.is_match(&undated))
        || plain.split_whitespace().any(is_password_like)
}

/// Letters, digits and marks in one word: how a password looks when nobody says that it is one.
fn is_password_like(word: &str) -> bool {
    let has = |test: fn(char) -> bool| word.chars().any(test);
    (8..=64).contains(&word.len())
        && has(|c| c.is_ascii_alphabetic())
        && has(|c| c.is_ascii_digit())
        && has(|c| "!@#$%^&*?".contains(c))
        && !has(|c| matches!(c, '/' | '\\'))
}

/// A value given for a key by name, whatever maker's shape it has.
static NAMED_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:key|secret|token|คีย์|กุญแจ|โทเคน|โทเค็น)[^\n]{0,30}?(?:คือ|เป็น|(?-u:\b)is(?-u:\b)|[:=])\s*["'`]?([a-z0-9_.+/=-]{12,})"#)
        .expect("compiles")
});

/// A key or token as the app masks them: those live in the OS keychain and nowhere else, not even when
/// the user asks for it.
pub fn is_key(text: &str) -> bool {
    let has = |value: &str, test: fn(&u8) -> bool| value.as_bytes().iter().any(test);
    redact(text) != text
        || NAMED_KEY.captures_iter(text).any(|found| {
            let value = &found[1];
            // With a slash it may be a path, which seldom mixes capitals, small letters and digits.
            let is_path = value.contains('/')
                && !(has(value, u8::is_ascii_uppercase) && has(value, u8::is_ascii_lowercase));
            has(value, u8::is_ascii_digit) && has(value, u8::is_ascii_alphabetic) && !is_path
        })
}
