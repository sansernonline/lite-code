//! PR-BRAIN-CONTEXT-001 (FR-BRAIN-03, FR-CTX-17): which of the older turns the app left out a question needs
//! after all. The model sees numbered lines and answers with numbers, so it can add a turn of the list and
//! nothing else; what the app chose to send is never taken away.
use super::endpoint::Call;
use super::intent::excerpt;
use super::{
    ask_model, count_timeouts, db_failed, hold_of, is_still_on, locked, settings, side_usage,
    Asked, Brain, Caller, Hold, Reason, Settings, MAX_TIMEOUTS,
};
use crate::attachments::tokens_in;
use crate::keychain::SecretStore;
use crate::store::{BrainContext, BrainDecision, Store, StoreError};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::Duration;
use tokio::time::Instant;

pub const PROMPT_ID: &str = "PR-BRAIN-CONTEXT-001 v1";
const PROMPT: &str = include_str!("../../../prompts/brain/context/PR-BRAIN-CONTEXT-001/v1.md");
const SCHEMA: &str = include_str!("../../../prompts/schemas/brain-context-v1.schema.json");
/// The same number stands in the schema, the prompt and the table.
const MAX_REFS: usize = 3;
/// A third of `HISTORY_BUDGET` of the web view, which offers no more than this.
const MAX_BUDGET: i64 = 4000;
/// Prompt, question and lines together.
const MAX_INPUT_TOKENS: i64 = 3000;
/// What the JSON around one line adds.
const LINE_TOKENS: i64 = 12;
const MAX_ANSWER_TOKENS: u32 = 32;
const MAX_ANSWER_BYTES: usize = 1024;
/// With less than this no model answers, so asking would only cost the user the wait.
const MIN_WAIT: Duration = Duration::from_millis(50);
/// Late with less than this says that the steps before were slow, not that the model is too slow for this
/// one. Chosen, not measured: under half of what the default wait time leaves.
const MIN_COUNTED_WAIT: Duration = Duration::from_millis(300);

/// The turns left out, newest first, and how many tokens of them may still be sent.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Offer {
    pub turns: Vec<LeftTurn>,
    pub budget: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeftTurn {
    pub id: String,
    /// Its first words and the names of its files.
    pub words: String,
    pub tokens: i64,
}

impl Offer {
    fn is_sound(&self) -> bool {
        let is_size = |tokens: i64| (0..=MAX_BUDGET).contains(&tokens);
        is_size(self.budget) && self.turns.iter().all(|turn| is_size(turn.tokens))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    refs: Vec<usize>,
}

fn system() -> &'static str {
    PROMPT.splitn(3, "---").nth(2).unwrap_or(PROMPT).trim()
}

/// The newest that fit beside the prompt and the question.
fn fitting<'a>(turns: &'a [LeftTurn], question: &str) -> &'a [LeftTurn] {
    let mut left = MAX_INPUT_TOKENS - tokens_in(system()) - tokens_in(question);
    let is_fit = |turn: &&LeftTurn| {
        left -= tokens_in(&turn.words) + LINE_TOKENS;
        left >= 0
    };
    let count = turns.iter().take_while(is_fit).count();
    &turns[..count]
}

fn request(model: &str, question: &str, turns: &[LeftTurn]) -> Value {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap_or_default();
    let older: Vec<Value> = turns
        .iter()
        .enumerate()
        .map(|(i, turn)| json!({ "ref": i + 1, "text": turn.words }))
        .collect();
    let input = json!({ "older_messages": older, "question": question });
    json!({
        "model": model,
        "stream": false,
        "temperature": 0,
        "max_tokens": MAX_ANSWER_TOKENS,
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": "brain_context", "strict": true, "schema": schema },
        },
        "messages": [
            { "role": "system", "content": system() },
            { "role": "user", "content": input.to_string() },
        ],
    })
}

/// The ids behind the numbers. One wrong number, or too much to send, and none of them counts.
fn picked(content: &str, turns: &[LeftTurn], budget: i64) -> Result<Vec<String>, Reason> {
    let content = content.trim();
    if content.len() > MAX_ANSWER_BYTES || !content.starts_with('{') {
        return Err(Reason::OffSchema);
    }
    let answer: Answer = serde_json::from_str(content).map_err(|_| Reason::OffSchema)?;
    if answer.refs.len() > MAX_REFS {
        return Err(Reason::OffSchema);
    }
    let mut ids: Vec<String> = Vec::new();
    let mut tokens = 0;
    for number in answer.refs {
        let turn = number.checked_sub(1).and_then(|at| turns.get(at));
        let turn = turn.ok_or(Reason::OffSchema)?;
        if !ids.contains(&turn.id) {
            ids.push(turn.id.clone());
            tokens += turn.tokens;
        }
    }
    (tokens <= budget).then_some(ids).ok_or(Reason::OverBudget)
}

/// What the steps before this one left of the wait time the user set. Time spent choosing between two
/// wordings is the user's own and does not count.
fn time_left(config: &Settings, decision: &BrainDecision) -> Duration {
    let steps = [
        Some(decision.duration_ms),
        decision.rewrite_ms,
        decision.route.took_ms,
    ];
    let spent: i64 = steps.into_iter().flatten().sum();
    let spent = Duration::from_millis(spent.max(0) as u64);
    config.step_limit().saturating_sub(spent)
}

/// The last step before a message is sent: the ids to send as well, or `None`, and then what the app
/// chose stands, as it does after any trouble.
pub async fn pick_turns(
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    brain: &Brain,
    turn_id: &str,
    offer: &Offer,
) -> Result<(Option<Vec<String>>, Option<Hold>), String> {
    let started = Instant::now();
    let nothing = Ok((None, None));
    if !offer.is_sound() {
        return Err(StoreError::InvalidRecord.code().into());
    }
    let Some(running) = brain.begin(turn_id) else {
        return nothing;
    };
    let (turn, config, decision, question) = {
        let store = locked(store);
        let turn = store.brain_turn(turn_id).map_err(db_failed)?;
        let decision = store.brain_decision(turn_id).map_err(db_failed)?;
        let config = settings::load(&store).map_err(db_failed)?;
        // Only after a model that answered this very message, and once.
        let is_asked = |d: &BrainDecision| {
            matches!(d.reason.as_deref(), None | Some("abstain")) && d.context.took_ms.is_none()
        };
        let is_open = turn.is_running && config.is_picking(turn.is_chat_enabled);
        let decision = match decision.filter(is_asked) {
            Some(decision) if is_open => decision,
            _ => return nothing,
        };
        // The words that are sent, which are not always the typed ones.
        let sent = store.sent_text(turn_id).map_err(db_failed)?;
        let question = excerpt(sent.as_deref().unwrap_or(&turn.text)).into_owned();
        (turn, config, decision, question)
    };
    let turns = fitting(&offer.turns, &question);
    if turns.is_empty() || question.trim().is_empty() {
        return nothing;
    }
    if brain.context_timeouts.load(Ordering::Relaxed) >= MAX_TIMEOUTS {
        let paused = BrainContext {
            reason: Some(Reason::Paused.code().into()),
            took_ms: Some(0),
            count: None,
        };
        let saved = locked(store).save_brain_context(turn_id, &paused, None, None);
        return saved.map_err(db_failed).and(nothing);
    }
    let left = time_left(&config, &decision);
    let call = Call {
        providers: &brain.providers,
        deadline: started + left,
        cancel: &running.cancel,
    };
    let mut asked = Asked::default();
    let body = |model: &str| request(model, &question, turns);
    let content = match left < MIN_WAIT {
        true => Err(Reason::NoTime),
        false => ask_model(brain, store, secrets, &config, &body, &call, &mut asked).await,
    };
    let result = content.and_then(|content| picked(&content, turns, offer.budget));
    // A stop that came as the answer did: nothing is sent any more.
    let result = result.and_then(|ids| match running.cancel.is_cancelled() {
        true => Err(Reason::Cancelled),
        false => Ok(ids),
    });
    let caller: Caller = (&turn.conversation_id, Settings::is_picking);
    let result = result.and_then(|ids| match is_still_on(store, caller) {
        true => Ok(ids),
        false => Err(Reason::SwitchedOff),
    });
    let took = started.elapsed().as_millis() as i64;
    let reason = result.as_ref().err().copied();
    let is_late = matches!(reason, Some(Reason::NoTime | Reason::Timeout));
    if !is_late || left >= MIN_COUNTED_WAIT {
        count_timeouts(&brain.context_timeouts, reason);
    }
    let usage = side_usage(&turn.conversation_id, &asked, took, reason);
    let ids = result.ok();
    let context = BrainContext {
        reason: reason.map(|r| r.code().into()),
        took_ms: Some(took),
        count: ids.as_ref().map(|ids| ids.len() as i64),
    };
    let version = asked.is_sent.then_some(PROMPT_ID);
    locked(store)
        .save_brain_context(turn_id, &context, version, usage.as_ref())
        .map_err(db_failed)?;
    Ok((ids, hold_of(&config, &asked, reason, caller)))
}

#[cfg(test)]
mod tests;
