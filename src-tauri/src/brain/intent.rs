//! PR-BRAIN-INTENT-001: the request body and the strict check of what comes back (FR-BRAIN-04).
use super::Reason;
use serde::Deserialize;
use serde_json::{json, Value};

pub const PROMPT_ID: &str = "PR-BRAIN-INTENT-001 v1";
const PROMPT: &str = include_str!("../../../prompts/brain/intent/PR-BRAIN-INTENT-001/v1.md");
const SCHEMA: &str = include_str!("../../../prompts/schemas/brain-intent.schema.json");
pub const INTENTS: [&str; 9] = [
    "question",
    "code_edit",
    "file_task",
    "web_research",
    "data_analysis",
    "writing",
    "planning",
    "chit_chat",
    "other",
];
const MAX_MESSAGE_CHARS: usize = 12_000;
const MAX_ANSWER_BYTES: usize = 4096;
const MAX_ANSWER_TOKENS: u32 = 120;

// Unknown, missing and repeated fields are all refused: nothing about risk or permission gets in.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct Answer {
    schema_version: String,
    abstain: bool,
    intent: String,
    confidence: f64,
    needs_files: bool,
    needs_web: bool,
    ambiguous: bool,
}

/// The prompt without its front matter.
fn system_text() -> &'static str {
    PROMPT.splitn(3, "---").nth(2).unwrap_or(PROMPT).trim()
}

/// PR-COMMON-ENVELOPE-001 (NFR-SEC-09): the user's words in `trusted`, anything from outside in
/// `untrusted`. This function sends nothing from outside.
fn envelope(user_message: &str) -> String {
    let user_message: String = user_message.chars().take(MAX_MESSAGE_CHARS).collect();
    json!({
        "trusted": { "user_message": user_message, "system_facts": { "mode": "chat" } },
        "untrusted": [],
    })
    .to_string()
}

pub fn request(model: &str, user_message: &str) -> Value {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap_or_default();
    json!({
        "model": model,
        "stream": false,
        "temperature": 0,
        "max_tokens": MAX_ANSWER_TOKENS,
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": "brain_intent", "strict": true, "schema": schema },
        },
        "messages": [
            { "role": "system", "content": system_text() },
            { "role": "user", "content": envelope(user_message) },
        ],
    })
}

/// The intent and how sure the model is.
pub fn parse(content: &str) -> Result<(&'static str, f64), Reason> {
    let content = content.trim();
    // An object only: serde would also read a struct from an array.
    if content.len() > MAX_ANSWER_BYTES || !content.starts_with('{') {
        return Err(Reason::OffSchema);
    }
    let answer: Answer = serde_json::from_str(content).map_err(|_| Reason::OffSchema)?;
    let intent = INTENTS.into_iter().find(|known| *known == answer.intent);
    let is_sound = answer.schema_version == "1" && (0.0..=1.0).contains(&answer.confidence);
    match intent.filter(|_| is_sound) {
        Some(_) if answer.abstain => Err(Reason::Abstain),
        Some(intent) => Ok((intent, answer.confidence)),
        None => Err(Reason::OffSchema),
    }
}
