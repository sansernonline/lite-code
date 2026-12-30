//! PR-BRAIN-REWRITE-001 (FR-BRAIN-05, 06): whether a short message says too little, and what to add to
//! it. The model only points: at things the user said before, and at what is missing from a closed list.
//! The words are put together here, so no file name, number or condition can come from the model.
use super::endpoint::Call;
use super::memory::paths_in;
use super::{
    ask_model, db_failed, hold_of, locked, settings, usage_of, Asked, Brain, Hold, Reason,
};
use crate::keychain::SecretStore;
use crate::memory::{is_sensitive, order_in};
use crate::store::{BrainDecision, RewriteChoice, Store};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use tokio::time::Instant;

pub const PROMPT_ID: &str = "PR-BRAIN-REWRITE-001 v1";
const PROMPT: &str = include_str!("../../../prompts/brain/rewrite/PR-BRAIN-REWRITE-001/v1.md");
const SCHEMA: &str = include_str!("../../../prompts/schemas/brain-rewrite-v1.schema.json");
/// PROMPT-LIBRARY 3.2; Thai has no spaces between words, so the characters count too.
const MAX_WORDS: usize = 12;
const MAX_CHARS: usize = 80;
const MAX_CONTEXT: usize = 8;
const MAX_CONTEXT_CHARS: usize = 160;
const MAX_REFS: usize = 3;
const MAX_MISSING: usize = 2;
const MAX_ANSWER_TOKENS: u32 = 64;
const MAX_ANSWER_BYTES: usize = 4096;
/// Timeouts in a row before this run of the app stops trying: each one makes the user wait for nothing.
const MAX_TIMEOUTS: u8 = 2;
/// What a message pins down is never touched, so it is not asked about either.
const PINNING: [char; 8] = ['"', '\'', '`', '“', '”', '\n', '{', '<'];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub original: String,
    pub rewritten: String,
    /// The user said not to ask again in this chat.
    pub is_auto: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Clarity {
    Ready,
    Unclear,
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Missing {
    Topic,
    File,
    Symptom,
    Result,
    Format,
    Audience,
}

impl Missing {
    fn words(self, is_thai: bool) -> &'static str {
        let (thai, english) = match self {
            Self::Topic => ("หมายถึงเรื่องไหน", "what this is about"),
            Self::File => ("ไฟล์หรือหน้าไหน", "which file or page"),
            Self::Symptom => ("อาการที่เจอเป็นอย่างไร", "what goes wrong"),
            Self::Result => ("อยากได้ผลแบบไหน", "what the result should be"),
            Self::Format => ("อยากได้รูปแบบไหน", "what form it should take"),
            Self::Audience => ("ให้ใครอ่านหรือใช้", "who it is for"),
        };
        if is_thai {
            thai
        } else {
            english
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    status: Clarity,
    refs: Vec<usize>,
    missing: Vec<Missing>,
}

/// Short, and naming nothing that could be read wrongly.
pub(super) fn is_worth_asking(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty()
        && text.chars().count() <= MAX_CHARS
        && text.split_whitespace().count() <= MAX_WORDS
        && !text.contains(PINNING)
        && !text.chars().any(char::is_numeric)
        && paths_in(text).is_empty()
        && order_in(text).is_none()
        && !is_sensitive(text)
}

/// A question asks by itself, and small talk needs nothing. A model that cannot tell the intent is the
/// best sign of a message that says too little.
fn is_open_to_rewriting(decision: &BrainDecision) -> bool {
    let is_intent_fit = !matches!(decision.intent.as_deref(), Some("question" | "chit_chat"));
    let is_answered = matches!(decision.reason.as_deref(), None | Some("abstain"));
    is_intent_fit && is_answered
}

/// One line each, the newest kept; nothing that must not be kept, and nothing cut in the middle.
fn usable(said: Vec<String>, text: &str) -> Vec<String> {
    let lines = said
        .into_iter()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "));
    let mut kept: Vec<String> = Vec::new();
    for line in lines {
        let is_fit = !line.is_empty()
            && line != text.trim()
            && line.chars().count() <= MAX_CONTEXT_CHARS
            && !is_sensitive(&line);
        if is_fit && !kept.contains(&line) {
            kept.push(line);
        }
    }
    let extra = kept.len().saturating_sub(MAX_CONTEXT);
    kept.split_off(extra)
}

pub(super) fn request(model: &str, text: &str, context: &[String]) -> Value {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap_or_default();
    let system = PROMPT.splitn(3, "---").nth(2).unwrap_or(PROMPT).trim();
    let known: Vec<Value> = context
        .iter()
        .enumerate()
        .map(|(i, text)| json!({ "ref": i + 1, "text": text }))
        .collect();
    let input = json!({ "known_context": known, "user_message": text });
    json!({
        "model": model,
        "stream": false,
        "temperature": 0,
        "max_tokens": MAX_ANSWER_TOKENS,
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": "brain_rewrite", "strict": true, "schema": schema },
        },
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": input.to_string() },
        ],
    })
}

/// The message as the user typed it, then what is meant and what is missing. `None`: nothing to add.
pub(super) fn rewritten(
    content: &str,
    text: &str,
    context: &[String],
) -> Result<Option<String>, Reason> {
    let content = content.trim();
    if content.len() > MAX_ANSWER_BYTES || !content.starts_with('{') {
        return Err(Reason::OffSchema);
    }
    let answer: Answer = serde_json::from_str(content).map_err(|_| Reason::OffSchema)?;
    if answer.refs.len() > MAX_REFS || answer.missing.len() > MAX_MISSING {
        return Err(Reason::OffSchema);
    }
    if matches!(answer.status, Clarity::Ready) {
        return Ok(None);
    }
    let mut meant: Vec<&str> = Vec::new();
    for number in answer.refs {
        let line = number.checked_sub(1).and_then(|at| context.get(at));
        // It points at nothing that was said.
        let line = line.ok_or(Reason::OffSchema)?;
        if !meant.contains(&line.as_str()) {
            meant.push(line);
        }
    }
    let mut missing: Vec<Missing> = Vec::new();
    for item in answer.missing {
        // What the message is about was just found.
        let is_known = item == Missing::Topic && !meant.is_empty();
        if !is_known && !missing.contains(&item) {
            missing.push(item);
        }
    }
    if meant.is_empty() && missing.is_empty() {
        return Ok(None);
    }
    let is_thai = text.chars().any(|c| ('\u{0E00}'..='\u{0E7F}').contains(&c));
    let mut parts = vec![text.trim().to_owned()];
    if !meant.is_empty() {
        let quoted: Vec<String> = meant.iter().map(|line| format!("“{line}”")).collect();
        let label = if is_thai {
            "หมายถึงที่บอกไว้ก่อนหน้านี้:"
        } else {
            "This refers to what I said earlier:"
        };
        parts.push(format!("{label} {}", quoted.join(" · ")));
    }
    if !missing.is_empty() {
        let words: Vec<&str> = missing.iter().map(|item| item.words(is_thai)).collect();
        parts.push(if is_thai {
            format!(
                "ยังไม่ได้บอกว่า{} — ถ้าดูจากที่คุยกันแล้วยังไม่ชัด ให้ถามก่อนเริ่ม",
                words.join(" และ")
            )
        } else {
            format!(
                "I have not said {}. If our chat does not make it clear, ask before you start.",
                words.join(" and ")
            )
        });
    }
    Ok(Some(parts.join("\n")))
}

/// After the intent step of a turn: what to offer the user instead of the message, or `None`, and then
/// it goes as typed. It has a wait of its own, as long as the intent step's, and says nothing about how
/// fast that one is or whether the runtime is down.
pub async fn propose(
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    brain: &Brain,
    turn_id: &str,
) -> Result<(Option<Proposal>, Option<Hold>), String> {
    let started = Instant::now();
    let nothing = Ok((None, None));
    let Some(running) = brain.begin(turn_id) else {
        return nothing;
    };
    let (turn, config, context, is_auto) = {
        let store = locked(store);
        let turn = store.brain_turn(turn_id).map_err(db_failed)?;
        let decision = store.brain_decision(turn_id).map_err(db_failed)?;
        let config = settings::load(&store).map_err(db_failed)?;
        let is_open = turn.is_running
            && config.enabled
            && turn.is_chat_enabled != Some(false)
            && is_worth_asking(&turn.text)
            && decision.is_some_and(|d| is_open_to_rewriting(&d) && !d.is_rewrite_asked());
        if !is_open || brain.rewrite_timeouts.load(Ordering::Relaxed) >= MAX_TIMEOUTS {
            return nothing;
        }
        let said = store.said_before(turn_id).map_err(db_failed)?;
        let is_auto = store
            .is_rewrite_auto(&turn.conversation_id)
            .map_err(db_failed)?;
        let context = usable(said, &turn.text);
        (turn, config, context, is_auto)
    };
    let call = Call {
        providers: &brain.providers,
        deadline: started + config.step_limit(),
        cancel: &running.cancel,
    };
    let mut asked = Asked::default();
    let body = |model: &str| request(model, &turn.text, &context);
    let answer = ask_model(brain, store, secrets, &config, &body, &call, &mut asked).await;
    let found = answer.and_then(|content| rewritten(&content, &turn.text, &context));
    let reason = found.as_ref().err().copied();
    let took = started.elapsed().as_millis() as i64;
    match reason {
        Some(Reason::Timeout) => _ = brain.rewrite_timeouts.fetch_add(1, Ordering::Relaxed),
        Some(Reason::Cancelled) => {}
        _ => brain.rewrite_timeouts.store(0, Ordering::Relaxed),
    }
    let ended = BrainDecision {
        duration_ms: took,
        reason: reason.map(|r| r.code().into()),
        ..BrainDecision::default()
    };
    let mut usage = usage_of(&turn.conversation_id, &asked, &ended);
    if let Some(usage) = &mut usage {
        // Without its turn, as the notes: `brain_times` measures the intent step only.
        usage.turn_id = None;
    }
    let offered = found.ok().flatten();
    let version = asked.is_sent.then_some(PROMPT_ID);
    let code = reason.map(Reason::code);
    locked(store)
        .save_rewrite(
            turn_id,
            offered.as_deref(),
            (code, took, version),
            usage.as_ref(),
        )
        .map_err(db_failed)?;
    let hold = hold_of(&config, &asked, reason);
    let proposal = offered.map(|rewritten| Proposal {
        original: turn.text,
        rewritten,
        is_auto,
    });
    Ok((proposal, hold))
}

/// The user's own choice; nothing but `accept` and `edit` ever replaces the message.
pub fn decide(
    store: &Mutex<Store>,
    turn_id: &str,
    choice: RewriteChoice,
    edited_text: Option<&str>,
) -> Result<(), String> {
    let saved = locked(store).decide_rewrite(turn_id, choice, edited_text);
    saved.map_err(|e| e.code().into())
}

#[cfg(test)]
mod tests;
