//! "จำไว้ว่า…": the user's own order to remember. Code reads it, and only at the start of what the user
//! typed, so no model and no file can give it (FR-MEM-06, TC-MEM-014).
use crate::store::Tier;
use regex::Regex;
use std::sync::LazyLock;

#[derive(Debug, PartialEq, Eq)]
pub struct Order {
    pub tier: Tier,
    pub text: String,
}

/// How people write "project" in a Thai sentence.
const PROJECT_WORD: &str = "โครงการ|โปรเจ็?กต์|โปรเจ็?ค|project";

static ORDER: LazyLock<Regex> = LazyLock::new(|| {
    let project = format!(r"(?:\s*(?:ใน|สำหรับ|ของ)?\s*(?:{PROJECT_WORD})(?:\s*นี้)?)?");
    let polite = r"(?:นะ|ด้วย|หน่อย|ให้(?:ฉัน|ผม|ดิฉัน|เรา)?ด้วย){0,2}(?:ครับ|คะ|ค่ะ)?";
    Regex::new(&format!(
        r"(?i)^\s*(?:(?:ช่วย|โปรด|กรุณา|ให้|ขอให้|อยากให้)?(?:จำ|จดจำ|จด)(?:เอา)?ไว้{polite}{project}\s*ว่า|(?:ช่วย|โปรด|กรุณา|ให้)(?:จดจำ|จำ){project}\s*ว่า|จดจำ{project}\s*ว่า|(?:please )?remember(?: (?:for|in) this project)? that\s)\s*[:：]?\s*"
    ))
    .expect("compiles")
});

static STATEMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(?:i|we|you|my|our|your|the|this|these|all|every|each|never|always|only|do|don['’]t|it|in|for|when|if|there)(?-u:\b)|[^a-z])").expect("compiles")
});
static PROJECT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!("(?i){PROJECT_WORD}")).expect("compiles"));
static THIS_PROJECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"(?i)^(?:{PROJECT_WORD})|(?:{PROJECT_WORD}|workspace|repo|รีโป|โค้ด|แอป|แอพ|เว็บไซต์|เว็บ|ระบบ|งาน)\s*นี้|(?-u:\b)this (?:project|repo|repository|workspace|codebase|app|site|website)(?-u:\b)"
    ))
    .expect("compiles")
});

/// What follows the order, up to the first empty line.
pub fn order_in(message: &str) -> Option<Order> {
    let found = ORDER.captures(message)?;
    let rest = &message[found.get(0)?.end()..];
    let mut lines = rest
        .lines()
        .map(str::trim)
        .take_while(|line| !line.is_empty());
    let text = lines.by_ref().collect::<Vec<_>>().join(" ");
    let is_question = ["?", "ไหม", "หรือเปล่า", "มั้ย", "อะไร", "อะไรบ้าง"]
        .iter()
        .any(|end| text.ends_with(end));
    if text.is_empty() || is_question {
        return None;
    }
    // "Remember that bug, fix it" speaks of the bug: only a statement is something to keep.
    let order = found.get(0)?.as_str();
    let is_english = order.trim_end().is_ascii();
    if is_english && !STATEMENT.is_match(&text) {
        return None;
    }
    // Said of this project, so no other one is told.
    let is_project = PROJECT.is_match(order) || THIS_PROJECT.is_match(&text);
    Some(Order {
        tier: if is_project {
            Tier::Project
        } else {
            Tier::User
        },
        text,
    })
}
