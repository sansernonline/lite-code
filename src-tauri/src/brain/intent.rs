//! PR-BRAIN-INTENT-001: the request body and the strict check of what comes back (FR-BRAIN-04).
use super::Reason;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::borrow::Cow;

pub const PROMPT_ID: &str = "PR-BRAIN-INTENT-001 v2";
const PROMPT: &str = include_str!("../../../prompts/brain/intent/PR-BRAIN-INTENT-001/v2.md");
const SCHEMA: &str = include_str!("../../../prompts/schemas/brain-intent-v2.schema.json");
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
/// The model cannot tell.
const UNSURE: &str = "unsure";
const START_CHARS: usize = 200;
const END_CHARS: usize = 100;
const MAX_ANSWER_BYTES: usize = 4096;
/// Twice what the longest name takes (6-8 measured), for runtimes that add spaces.
const MAX_ANSWER_TOKENS: u32 = 16;

// Unknown, missing and repeated fields are all refused: nothing about risk or permission gets in.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    intent: String,
}

/// PR-COMMON-ENVELOPE-001 (NFR-SEC-09): the user's words in `trusted`, anything from outside in
/// `untrusted`. The fields go in this order: the runtime reuses the start that is always the same.
#[derive(Serialize)]
struct Envelope<'a> {
    untrusted: [(); 0],
    trusted: Trusted<'a>,
}

#[derive(Serialize)]
struct Trusted<'a> {
    system_facts: Facts,
    user_message: Cow<'a, str>,
}

#[derive(Serialize)]
struct Facts {
    mode: &'static str,
}

/// The prompt without its front matter.
fn system_text() -> &'static str {
    PROMPT.splitn(3, "---").nth(2).unwrap_or(PROMPT).trim()
}

/// Of a long message the start and the end: on a processor alone, 600 characters take 10 s (D177).
pub(super) fn excerpt(message: &str) -> Cow<'_, str> {
    let start = message.char_indices().nth(START_CHARS);
    let end = message.char_indices().rev().nth(END_CHARS - 1);
    match (start, end) {
        (Some((start, _)), Some((end, _))) if start < end => {
            format!("{} … {}", &message[..start], &message[end..]).into()
        }
        _ => message.into(),
    }
}

fn envelope(user_message: &str) -> String {
    let envelope = Envelope {
        untrusted: [],
        trusted: Trusted {
            system_facts: Facts { mode: "chat" },
            user_message: excerpt(user_message),
        },
    };
    serde_json::to_string(&envelope).unwrap_or_default()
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

pub fn parse(content: &str) -> Result<&'static str, Reason> {
    let content = content.trim();
    // An object only: serde would also read a struct from an array.
    if content.len() > MAX_ANSWER_BYTES || !content.starts_with('{') {
        return Err(Reason::OffSchema);
    }
    let answer: Answer = serde_json::from_str(content).map_err(|_| Reason::OffSchema)?;
    if answer.intent == UNSURE {
        return Err(Reason::Abstain);
    }
    let known = INTENTS.into_iter().find(|known| *known == answer.intent);
    known.ok_or(Reason::OffSchema)
}
