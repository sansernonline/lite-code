//! PR-MEM-SESSION-001: notes on what the user said, once a turn is over (FR-MEM-02, 03, 06). Only the
//! user's own typed words are read, never an answer, a file or a tool's result, so none of those can put
//! anything into memory. The model points at words; it cannot add any of its own.
use super::endpoint::Call;
use super::{
    ask_model, hold_of, locked, settings, usage_of, Asked, Brain, Caller, Reason, Settings,
};
use crate::keychain::SecretStore;
use crate::memory::{is_sensitive, order_in};
use crate::store::{BrainDecision, Category, MemorySource, Note, Store};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tokio::time::Instant;

const PROMPT: &str = include_str!("../../../prompts/memory/session/PR-MEM-SESSION-001/v1.md");
const SCHEMA: &str = include_str!("../../../prompts/schemas/memory-session-v1.schema.json");
/// Nobody waits for it, but a computer that needs longer is not kept busy.
const LIMIT: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 60 });
/// Timeouts in a row before this run of the app stops trying.
pub(super) const MAX_TIMEOUTS: u8 = 2;
/// Of one message: a long one is mostly pasted text.
const START_CHARS: usize = 400;
const END_CHARS: usize = 200;
const MAX_NOTES: usize = 6;
const MAX_PATHS: usize = 5;
const MAX_NOTE_CHARS: usize = 300;
const MIN_NOTE_CHARS: usize = 4;
const MAX_ANSWER_TOKENS: u32 = 400;

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Noted {
    pub changed: usize,
    /// Why no model was asked, or why its answer was left out.
    pub reason: Option<&'static str>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    items: Vec<Found>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Found {
    r#type: String,
    text: String,
}

fn squeezed(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The start and the end of what the user typed. Empty for an order to remember, and for a message with
/// anything that must not be kept: which other lines belong to it ("the password is", then the password
/// on the next line) cannot be told, so the model sees none of them.
fn readable(message: &str) -> String {
    if order_in(message).is_some() {
        return String::new();
    }
    let lines = message.lines().map(squeezed);
    let lines: Vec<String> = lines.filter(|line| !line.is_empty()).collect();
    let text = lines.join("\n");
    // Also as one line: a number may run over two.
    if is_sensitive(&text) || is_sensitive(&squeezed(&text)) {
        return String::new();
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= START_CHARS + END_CHARS {
        return text;
    }
    let part = |chars: &[char]| chars.iter().collect::<String>();
    format!(
        "{}\n{}",
        part(&chars[..START_CHARS]),
        part(&chars[chars.len() - END_CHARS..])
    )
}

static PATH: LazyLock<Regex> = LazyLock::new(|| {
    let part = r"[A-Za-z0-9_.*@+-]+";
    Regex::new(&format!(
        r"(?:^|[^A-Za-z0-9_./:\\~-])((?:[A-Za-z]:[\\/]|\.{{0,2}}/|~/){part}(?:[\\/]{part})*[\\/]?|{part}(?:[\\/]{part})+[\\/]?|[A-Za-z0-9_-]+\.[a-z][a-z0-9]{{0,5}})"
    ))
    .expect("compiles")
});
static FILE_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\.(?:rs|tsx?|jsx?|mjs|py|go|java|cs|cpp|c|h|rb|php|swift|kt|sql|sh|ps1|html?|css|json|ya?ml|toml|xml|md|txt|csv|pdf|docx?|xlsx?|pptx?|log|ini|cfg|conf|lock|png|jpe?g|svg)$")
        .expect("compiles")
});

/// Files and folders the user named, found by code.
pub(super) fn paths_in(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for named in PATH.captures_iter(text) {
        let path = named[1].trim_end_matches(['.', ',', '-']).to_owned();
        let is_rooted = path.starts_with(['/', '.', '~']) || path.get(1..2) == Some(":");
        let is_known =
            is_rooted && path.len() > 2 || FILE_NAME.is_match(&path) || path.ends_with('*');
        if is_known && !found.contains(&path) && found.len() < MAX_PATHS {
            found.push(path);
        }
    }
    found
}

fn request(model: &str, text: &str) -> Value {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap_or_default();
    let system = PROMPT.splitn(3, "---").nth(2).unwrap_or(PROMPT).trim();
    // The envelope of `intent.rs`.
    let envelope = json!({ "untrusted": [], "trusted": { "user_message": text } });
    json!({
        "model": model,
        "stream": false,
        "temperature": 0,
        "max_tokens": MAX_ANSWER_TOKENS,
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": "memory_notes", "strict": true, "schema": schema },
        },
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": envelope.to_string() },
        ],
    })
}

const THAI_NOT: [&str; 5] = ["ไม่", "อย่า", "ห้าม", "เลิก", "ยกเลิก"];
const ENGLISH_NOT: [&str; 5] = ["not ", "n't ", "never ", "no longer ", "stop "];
/// Thai has no mark at the end of a clause, so a "no" further back than this is taken for another one's.
const NEAR_CHARS: usize = 16;

/// `text` stands in `source` and is not the end of "not `text`" everywhere it does: cut out of
/// "do not use X", "use X" would say the opposite.
fn is_said(source: &str, text: &str) -> bool {
    source.match_indices(text).any(|(at, _)| {
        let clause = source[..at]
            .rsplit(['.', ',', ';', '\n'])
            .next()
            .unwrap_or_default();
        let clause = clause.to_lowercase().replace('’', "'");
        let skipped = clause.chars().count().saturating_sub(NEAR_CHARS);
        let near: String = clause.chars().skip(skipped).collect();
        !ENGLISH_NOT.iter().any(|word| clause.contains(word))
            && !THAI_NOT.iter().any(|word| near.contains(word))
    })
}

/// Only words that stand in `source` as they are: a small model also makes some up.
fn parse(content: &str, source: &str) -> Result<Vec<Note>, Reason> {
    let content = content.trim();
    if !content.starts_with('{') {
        return Err(Reason::OffSchema);
    }
    let answer: Answer = serde_json::from_str(content).map_err(|_| Reason::OffSchema)?;
    // A new line ends a clause, so it stays.
    let source = source.lines().map(squeezed).collect::<Vec<_>>().join("\n");
    let mut notes: Vec<Note> = Vec::new();
    for Found { r#type, text } in answer.items {
        let category = match r#type.as_str() {
            "goal" => Category::Goal,
            "constraint" => Category::Constraint,
            "open_task" => Category::PendingTask,
            "decision" => Category::Decision,
            _ => return Err(Reason::OffSchema),
        };
        let text = squeezed(&text);
        let length = text.chars().count();
        let is_kept = (MIN_NOTE_CHARS..=MAX_NOTE_CHARS).contains(&length)
            && is_said(&source, &text)
            && !is_sensitive(&text)
            && !notes.iter().any(|note| note.text == text);
        if is_kept && notes.len() < MAX_NOTES {
            notes.push(Note { category, text });
        }
    }
    Ok(notes)
}

/// What is said while the notes are off is never read, also when they are on before the turn ends. A mark
/// that cannot be kept does not hold the message back; `false` says so.
pub(crate) fn skip_while_off(store: &Store, conversation_id: &str, turn_id: &str) -> bool {
    let chat = store.chat_brain_enabled(conversation_id);
    match (settings::load(store), chat) {
        (Ok(config), Ok(chat)) if !config.is_noting(chat) => store.skip_notes(turn_id).is_ok(),
        _ => true,
    }
}

/// Nothing is lost when the model fails: the turns stay unread, and the next one picks them up.
pub async fn take_notes(
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    brain: &Brain,
    turn_id: &str,
) -> Result<Noted, String> {
    let started = Instant::now();
    let (source, config) = {
        let store = locked(store);
        let source = store.memory_source(turn_id).map_err(super::db_failed)?;
        (source, settings::load(&store).map_err(super::db_failed)?)
    };
    let skipped = |reason| {
        Ok(Noted {
            changed: 0,
            reason: Some(reason),
        })
    };
    if !config.is_noting(source.is_chat_enabled) {
        return skipped("off");
    }
    if source.turn_ids.is_empty() {
        return skipped("nothing_new");
    }
    let texts: Vec<String> = source.texts.iter().map(|text| readable(text)).collect();
    let text = texts.join("\n").trim().to_owned();
    if text.is_empty() {
        return save(store, &source, &[]);
    }
    if brain.memory_timeouts.load(Ordering::Relaxed) >= MAX_TIMEOUTS {
        return skipped(Reason::TooSlow.code());
    }

    let cancel = brain.begin_notes();
    let call = Call {
        providers: &brain.providers,
        deadline: started + LIMIT,
        cancel: &cancel,
    };
    let mut asked = Asked::default();
    let body = |model: &str| request(model, &text);
    let answer = ask_model(brain, store, secrets, &config, &body, &call, &mut asked).await;
    let found = answer.and_then(|content| parse(&content, &text));
    let reason = found.as_ref().err().copied();
    let ended = BrainDecision {
        duration_ms: started.elapsed().as_millis() as i64,
        reason: reason.map(|r| r.code().into()),
        ..BrainDecision::default()
    };
    if let Some(mut usage) = usage_of(&source.conversation_id, &asked, &ended) {
        // Without its turn: `brain_times` measures only what a send waits for.
        usage.turn_id = None;
        let _ = locked(store).add_usage(&usage);
    }
    // The call took the user's own time to unload away.
    let caller: Caller = (&source.conversation_id, Settings::is_noting);
    if let Some(hold) = hold_of(&config, &asked, reason, caller) {
        hold.send(store, secrets, brain).await;
    }
    match reason {
        Some(Reason::Timeout) => {
            brain.memory_timeouts.fetch_add(1, Ordering::Relaxed);
        }
        Some(Reason::Cancelled) => {}
        _ => brain.memory_timeouts.store(0, Ordering::Relaxed),
    }
    let mut notes = match found {
        Ok(notes) => notes,
        Err(reason) => return skipped(reason.code()),
    };
    let paths = paths_in(&text).into_iter().map(|text| Note {
        category: Category::RelatedPath,
        text,
    });
    notes.extend(paths);
    // Switched off, stopped, or another message came while the model was answering.
    if cancel.is_cancelled() {
        return skipped(Reason::Cancelled.code());
    }
    save(store, &source, &notes)
}

fn save(store: &Mutex<Store>, source: &MemorySource, notes: &[Note]) -> Result<Noted, String> {
    let saved = locked(store).save_notes(source, notes);
    Ok(Noted {
        changed: saved.map_err(super::db_failed)?,
        reason: None,
    })
}

#[cfg(test)]
mod tests;
