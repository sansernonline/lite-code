//! Mini Brain: a small local model looks at the question before the turn is sent. It only advises:
//! nothing here approves, lowers a level or skips a gate (CON-09). Of its functions the intent one, the
//! rewriting of a short message (`rewrite.rs`), answering from memory (`route.rs`), adding older turns
//! (`context.rs`) and the notes for memory (`memory.rs`) run so far.
pub mod command;
mod context;
mod endpoint;
mod intent;
mod measure;
mod memory;
mod pace;
mod pick;
mod reason;
mod rewrite;
pub mod risk;
mod route;
mod settings;
mod status;
pub mod trial;

pub use crate::providers::is_local_model;
pub use context::{pick_turns, Offer};
pub use intent::INTENTS;
pub(crate) use memory::skip_while_off;
pub use memory::{take_notes, Noted};
pub use reason::Reason;
pub use rewrite::{decide, propose, Proposal};
pub use route::{answer_here, LargeModel, LocalAnswer};
pub use settings::{choose, settings, Change, Settings, MAX_MODEL_CHARS};
use settings::{HOLD_LIMIT, REMOTE_CHECK_FOR};
pub use status::{local_models, status, ListedModel, Model, Status};

use crate::keychain::SecretStore;
use crate::providers::{Providers, MAX_LIST_BODY};
use crate::store::{BrainDecision, BrainTurn, NewUsage, Store};
use endpoint::{is_key_unreadable, local_target, Call, MAX_ANSWER_BODY};
use measure::{timed, After, Measure, MEASURE_LIMIT};
use pace::{idle_of, Choice, Pace};
use pick::{pick, Pick};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

const NOT_RUN: [&str; 1] = ["skill"];
/// Of a step after the intent one, before this run of the app stops trying it: each timeout makes the
/// user wait for nothing.
const MAX_TIMEOUTS: u8 = 2;
const MAX_EARLY_STOPS: usize = 16;
/// The largest whole number every screen shows exactly.
const MAX_FIGURE: i64 = 1 << 53;

/// Whether the user has been told that the runtime is in trouble.
#[derive(Default)]
struct Health {
    is_down: bool,
    /// When the last timeout that counts ended; `None` after any other end.
    timed_out_at: Option<Instant>,
}

impl Health {
    /// The runtime has unloaded the model since, so this turn waits for a load of its own (D171).
    fn forget_old_timeout(&mut self, started: Instant, idle: Duration) {
        self.timed_out_at = self.timed_out_at.filter(|ended| started < *ended + idle);
    }

    /// D171: of a turn that began after another had timed out.
    fn is_second_timeout(&self, started: Instant, reason: Option<Reason>) -> bool {
        reason == Some(Reason::Timeout) && self.timed_out_at.is_some_and(|ended| started >= ended)
    }

    /// `true` when this is the turn to tell the user: the first of an outage. `started` is when the
    /// turn began.
    fn after(&mut self, started: Instant, reason: Option<Reason>, is_key_unreadable: bool) -> bool {
        let is_trouble = match reason {
            // A model was chosen and cannot be used, unlike having none at all (D172).
            Some(Reason::NoConnection) if is_key_unreadable => {
                self.timed_out_at = None;
                true
            }
            // Says nothing about the runtime.
            Some(
                Reason::Cancelled
                | Reason::NotLocal
                | Reason::TooSlow
                | Reason::NoTime
                | Reason::OverBudget
                | Reason::Paused
                | Reason::SwitchedOff,
            ) => return false,
            // D171: one timeout is a model still loading, and turns that ran beside it waited for
            // the same load.
            Some(Reason::Timeout) => {
                let is_second = self.is_second_timeout(started, reason);
                if self.timed_out_at.is_none() || is_second {
                    self.timed_out_at = Some(Instant::now());
                }
                if !is_second {
                    return false;
                }
                true
            }
            Some(Reason::NoModel | Reason::Unreachable | Reason::HttpStatus) => {
                self.timed_out_at = None;
                true
            }
            // The runtime answered, or there is none to be in trouble (D172).
            Some(
                Reason::NoConnection
                | Reason::TooLarge
                | Reason::BadBody
                | Reason::OffSchema
                | Reason::Abstain,
            )
            | None => {
                self.timed_out_at = None;
                false
            }
        };
        let is_new = is_trouble && !self.is_down;
        self.is_down = is_trouble;
        is_new
    }
}

#[derive(Default)]
struct Stops {
    running: HashMap<String, CancellationToken>,
    /// A stop can overtake the step it names; the last few are remembered.
    early: VecDeque<String>,
}

#[derive(Default)]
pub struct Brain {
    /// Its own calls, so that they never take one of the chat's slots.
    providers: Providers,
    stops: Mutex<Stops>,
    health: Mutex<Health>,
    /// The connection and model the search found, for this run of the app.
    found: Mutex<Option<(String, String)>>,
    /// The ids of the connections as the next search tries them; empty until one hung.
    order: Mutex<Vec<String>>,
    /// When each model was last seen to run here.
    checked: Mutex<HashMap<String, std::time::Instant>>,
    is_holding: AtomicBool,
    pace: Mutex<Pace>,
    /// Stops the notes being taken; a small computer runs one model call at a time.
    notes: Mutex<CancellationToken>,
    memory_timeouts: AtomicU8,
    rewrite_timeouts: AtomicU8,
    route_timeouts: AtomicU8,
    context_timeouts: AtomicU8,
}

impl Brain {
    pub fn cancel(&self, turn_id: &str) {
        let mut stops = locked(&self.stops);
        if let Some(token) = stops.running.get(turn_id) {
            return token.cancel();
        }
        stops.early.push_back(turn_id.into());
        if stops.early.len() > MAX_EARLY_STOPS {
            stops.early.pop_front();
        }
    }

    /// The emergency stop, and a page that was reloaded.
    pub fn cancel_all(&self) {
        for token in locked(&self.stops).running.values() {
            token.cancel();
        }
        self.stop_measuring();
        self.stop_notes();
        self.providers.cancel_all();
    }

    pub fn stop_notes(&self) {
        locked(&self.notes).cancel();
    }

    /// In place of any that still run.
    fn begin_notes(&self) -> CancellationToken {
        let mut notes = locked(&self.notes);
        notes.cancel();
        *notes = CancellationToken::new();
        notes.clone()
    }

    pub fn stop_measuring(&self) {
        locked(&self.pace).stop_measuring();
    }

    fn forget(&self) {
        *locked(&self.found) = None;
        locked(&self.checked).clear();
    }

    /// `None` when the turn is already being asked about.
    fn begin(&self, turn_id: &str) -> Option<Running<'_>> {
        let mut stops = locked(&self.stops);
        if stops.running.contains_key(turn_id) {
            return None;
        }
        let token = CancellationToken::new();
        if stops.early.iter().any(|id| id == turn_id) {
            token.cancel();
        }
        stops.running.insert(turn_id.into(), token.clone());
        Some(Running {
            brain: self,
            turn_id: turn_id.into(),
            cancel: token,
        })
    }

    fn end(&self, turn_id: &str) {
        locked(&self.stops).running.remove(turn_id);
    }
}

/// A turn being asked about, until this is dropped.
struct Running<'a> {
    brain: &'a Brain,
    turn_id: String,
    cancel: CancellationToken,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.brain.end(&self.turn_id);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Mini Brain or its intent step is switched off, or skipped by the user: no call, no step in the trace.
    Off,
    Ran,
    /// The question goes as typed; `decision.reason` says why.
    Skipped,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecisionView {
    pub turn_id: String,
    pub model: Option<String>,
    /// Said only of a model that was found to run here.
    pub is_on_device: bool,
    pub intent: Option<String>,
    pub intent_confidence: Option<f64>,
    pub fallback: String,
    pub reason: Option<String>,
    pub is_schema_valid: bool,
    pub duration_ms: i64,
    pub prompt_versions: Value,
    /// Functions that do not run yet.
    pub not_run: [&'static str; 1],
    /// Why the message was not looked at, when that was tried.
    pub rewrite_reason: Option<String>,
    /// What was offered instead of the message, and what the user did with it.
    pub rewritten_text: Option<String>,
    pub edited_text: Option<String>,
    pub rewrite_result: String,
    pub rewrite_ms: Option<i64>,
    /// The answer is a fact from memory; no other model was asked.
    pub is_answered_here: bool,
    pub route_reason: Option<String>,
    /// `null`: it was not a question to look at.
    pub route_ms: Option<i64>,
    pub route_confidence: Option<f64>,
    pub route_min: Option<f64>,
    pub context_reason: Option<String>,
    /// `null`: no older turn was asked about.
    pub context_ms: Option<i64>,
    /// Older turns it named.
    pub context_count: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub state: State,
    /// The first turn of an outage: tell the user once.
    pub is_notice_due: bool,
    /// Skipped because the chosen connection's key cannot be read, which the notice must say.
    pub is_key_unreadable: bool,
    pub decision: Option<DecisionView>,
}

impl Outcome {
    fn off() -> Self {
        Self {
            state: State::Off,
            is_notice_due: false,
            is_key_unreadable: false,
            decision: None,
        }
    }

    fn of(decision: BrainDecision, is_notice_due: bool) -> Self {
        let decision = DecisionView::from(decision);
        Self {
            state: match decision.reason {
                None => State::Ran,
                Some(_) => State::Skipped,
            },
            is_notice_due,
            is_key_unreadable: false,
            decision: Some(decision),
        }
    }
}

impl From<BrainDecision> for DecisionView {
    fn from(d: BrainDecision) -> Self {
        Self {
            turn_id: d.turn_id,
            is_on_device: d.is_on_device,
            model: d.model,
            intent: d.intent,
            intent_confidence: d.intent_confidence,
            fallback: d.fallback,
            reason: d.reason,
            is_schema_valid: d.is_schema_valid,
            duration_ms: d.duration_ms,
            prompt_versions: serde_json::from_str(&d.prompt_versions_json).unwrap_or_default(),
            not_run: NOT_RUN,
            rewrite_reason: d.rewrite_reason,
            rewritten_text: d.rewritten_text,
            edited_text: d.edited_text,
            // Nothing was offered when the decision is made.
            rewrite_result: match d.rewrite_result.as_str() {
                "" => "none".into(),
                _ => d.rewrite_result,
            },
            rewrite_ms: d.rewrite_ms,
            is_answered_here: d.route.is_answered,
            route_reason: d.route.reason,
            route_ms: d.route.took_ms,
            route_confidence: d.route.confidence,
            route_min: d.route.min,
            context_reason: d.context.reason,
            context_ms: d.context.took_ms,
            context_count: d.context.count,
        }
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn db_failed<E>(_: E) -> String {
    "db_failed".into()
}

pub fn view(store: &Mutex<Store>, turn_id: &str) -> Result<Option<DecisionView>, String> {
    let found = locked(store).brain_decision(turn_id).map_err(db_failed)?;
    Ok(found.map(DecisionView::from))
}

/// What one step did, for the decision and the record of the call.
#[derive(Default)]
struct Asked {
    pick: Option<Pick>,
    /// The pick was found to run here.
    is_on_device: bool,
    /// The question left for the model.
    is_sent: bool,
    response: Option<Value>,
}

/// Tells Ollama to keep the model loaded for the idle time (NFR-PERF-08); it also loads a model that
/// the wait time was too short for, so the next turn finds it. LM Studio is only asked whether the
/// model is loaded.
pub struct Hold {
    choice: Choice,
    is_ollama: bool,
    keep_alive_secs: u64,
    conversation_id: String,
    is_on: fn(&Settings, Option<bool>) -> bool,
}

impl Hold {
    /// One at a time: a runtime that hangs does not collect them.
    pub async fn send(
        self,
        store: &Mutex<Store>,
        secrets: &(dyn SecretStore + Sync),
        brain: &Brain,
    ) {
        if !is_still_on(store, (&self.conversation_id, self.is_on)) {
            return;
        }
        let target = local_target(store, secrets, &self.choice.connection_id).ok();
        let Some(target) = target.and_then(|target| target.at_origin()) else {
            return;
        };
        if brain.is_holding.swap(true, Ordering::SeqCst) {
            return;
        }
        let call = Call {
            providers: &brain.providers,
            deadline: Instant::now() + HOLD_LIMIT,
            cancel: &CancellationToken::new(),
        };
        let model = &self.choice.model;
        let is_loaded = if self.is_ollama {
            let body = json!({ "model": model, "keep_alive": self.keep_alive_secs });
            let held = call.json(target, "/api/generate", Some(&body), MAX_ANSWER_BODY);
            held.await.map(|_| true)
        } else {
            let list = call.json(target, "/api/v1/models", None, MAX_LIST_BODY);
            list.await.map(|list| is_loaded_in(&list, model))
        };
        brain.is_holding.store(false, Ordering::SeqCst);
        let mut pace = locked(&brain.pace);
        match is_loaded {
            Ok(true) => pace.saw_loaded(self.choice, Duration::from_secs(self.keep_alive_secs)),
            Ok(false) | Err(Reason::Unreachable | Reason::Timeout) => pace.lost(),
            // A runtime that cannot do this unloads on its own time.
            Err(_) => {}
        }
    }
}

/// Of LM Studio's list (lmstudio.ai/docs/developer/rest/list).
fn is_loaded_in(list: &Value, model: &str) -> bool {
    let name = model.split('@').next().unwrap_or(model);
    let models = list["models"].as_array().into_iter().flatten();
    models.into_iter().any(|entry| {
        let instances = entry["loaded_instances"].as_array().into_iter().flatten();
        let mut ids = instances.map(|instance| &instance["id"]).peekable();
        ids.peek().is_some() && (entry["key"] == name || ids.any(|id| id == model))
    })
}

/// The step before a turn. The question is read from the store, never taken from the web view.
pub async fn run(
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    brain: &Brain,
    turn_id: &str,
    is_direct: bool,
) -> Result<(Outcome, After), String> {
    let started = Instant::now();
    // A question that waits comes first.
    brain.stop_notes();
    // Before the decision is read: once the first press is over, its decision is there to find.
    let Some(running) = brain.begin(turn_id) else {
        return Ok((Outcome::off(), After::default()));
    };
    let (turn, config) = {
        let store = locked(store);
        let turn = store.brain_turn(turn_id).map_err(db_failed)?;
        // A second press must not ask again.
        if let Some(made) = store.brain_decision(turn_id).map_err(db_failed)? {
            return Ok((Outcome::of(made, false), After::default()));
        }
        if !turn.is_running {
            return Err("invalid_record".into());
        }
        if is_direct {
            store.mark_direct_send(turn_id).map_err(db_failed)?;
            return Ok((Outcome::off(), After::default()));
        }
        // Again with the memory of the turn: the user may take long to choose between two wordings first.
        let _ = skip_while_off(&store, &turn.conversation_id, turn_id);
        (turn, settings::load(&store).map_err(db_failed)?)
    };
    if !config.is_asking(turn.is_chat_enabled) {
        return Ok((Outcome::off(), After::default()));
    }
    let paused = {
        let mut pace = locked(&brain.pace);
        pace.follow(&config);
        pace.paused_choice()
    };
    if let Some(choice) = paused.filter(|_| !running.cancel.is_cancelled()) {
        return send_at_once(store, brain, config, (turn_id, turn), (started, choice));
    }

    let call = Call {
        providers: &brain.providers,
        deadline: started + config.step_limit(),
        cancel: &running.cancel,
    };
    let mut asked = Asked::default();
    let found = ask(
        brain, store, secrets, &config, &turn.text, &call, &mut asked,
    )
    .await;
    let reason = found.as_ref().err().copied();
    let found = found.ok();
    let took = started.elapsed();
    let decision = BrainDecision {
        turn_id: turn_id.into(),
        intent: found.map(String::from),
        // The prompt does not ask for one.
        intent_confidence: None,
        original_text: turn.text,
        duration_ms: took.as_millis() as i64,
        is_schema_valid: reason != Some(Reason::OffSchema),
        fallback: reason.map_or("none", Reason::fallback).into(),
        reason: reason.map(|r| r.code().into()),
        connection_id: asked.pick.as_ref().map(|p| p.row.id.clone()),
        model: asked.pick.as_ref().map(|p| p.model.clone()),
        is_on_device: asked.is_on_device,
        prompt_versions_json: prompt_versions(&config, asked.is_sent),
        ..BrainDecision::default()
    };
    let chosen = config.connection_id.as_deref();
    let is_key_unreadable = reason == Some(Reason::NoConnection)
        && chosen.is_some_and(|id| is_key_unreadable(store, secrets, id));
    let step = timed(&asked, &config, started, took, reason);
    let conversation_id = turn.conversation_id.as_str();
    let is_on = is_still_on(store, (conversation_id, Settings::is_asking));
    let step = step.filter(|_| is_on);
    let is_pausing = step.is_some_and(|step| locked(&brain.pace).count(&config, step));
    let (is_second_timeout, is_notice_due) = if !is_on {
        (false, false)
    } else {
        let mut health = locked(&brain.health);
        // One of a runtime that did not even list its models was no load.
        if asked.is_sent {
            health.forget_old_timeout(started, idle_of(&config));
        }
        let is_second = health.is_second_timeout(started, reason);
        let is_due = health.after(started, reason, is_key_unreadable);
        if is_pausing {
            // Too slow is not an outage.
            *health = Health::default();
        }
        (is_second, is_due && !is_pausing)
    };
    // One timeout is a model still loading: the next turn does not pay for the check again.
    if is_second_timeout {
        locked(&brain.checked).clear();
    }
    let usage = usage_of(&turn.conversation_id, &asked, &decision);
    let saved = locked(store).save_brain_decision(&decision, usage.as_ref());
    saved.map_err(db_failed)?;
    let hold = hold_of(
        &config,
        &asked,
        reason,
        (conversation_id, Settings::is_asking),
    );
    let hold = hold.filter(|_| is_on);
    let outcome = Outcome {
        is_key_unreadable,
        ..Outcome::of(decision, is_notice_due)
    };
    let after = After {
        hold,
        measure: None,
    };
    Ok((outcome, after))
}

/// The chat, and the switches of the function that asked.
type Caller<'a> = (&'a str, fn(&Settings, Option<bool>) -> bool);

/// Switched off while the model was asked: its answer is not used, it is not kept loaded, and its trouble
/// is no news.
fn is_still_on(store: &Mutex<Store>, (conversation_id, is_on): Caller) -> bool {
    let store = locked(store);
    let chat = store.chat_brain_enabled(conversation_id);
    matches!((settings::load(&store), chat), (Ok(config), Ok(chat)) if is_on(&config, chat))
}

/// `null` for a function that has not run; one that is switched off is left out, and so is its line in
/// the trace.
fn prompt_versions(config: &Settings, is_sent: bool) -> String {
    let mut versions = json!({
        "intent": is_sent.then_some(intent::PROMPT_ID),
        "skill": null,
    });
    let switches = [
        ("rewrite", config.functions.rewrite),
        ("route", config.functions.route),
        ("risk", config.functions.risk),
        ("context", config.functions.context),
    ];
    for (name, _) in switches.iter().filter(|(_, is_on)| *is_on) {
        versions[*name] = Value::Null;
    }
    versions.to_string()
}

/// A turn of a pause: nothing is waited for (D179).
fn send_at_once(
    store: &Mutex<Store>,
    brain: &Brain,
    config: Settings,
    (turn_id, turn): (&str, BrainTurn),
    (started, choice): (Instant, Choice),
) -> Result<(Outcome, After), String> {
    let decision = BrainDecision {
        turn_id: turn_id.into(),
        original_text: turn.text.clone(),
        duration_ms: started.elapsed().as_millis() as i64,
        is_schema_valid: true,
        fallback: Reason::TooSlow.fallback().into(),
        reason: Some(Reason::TooSlow.code().into()),
        connection_id: Some(choice.connection_id),
        model: Some(choice.model),
        prompt_versions_json: prompt_versions(&config, false),
        ..BrainDecision::default()
    };
    let saved = locked(store).save_brain_decision(&decision, None);
    saved.map_err(db_failed)?;
    let cancel = locked(&brain.pace).begin_measuring();
    let measure = cancel.map(|cancel| Measure {
        turn_id: turn_id.into(),
        turn,
        config,
        cancel,
        limit: MEASURE_LIMIT,
    });
    let after = After {
        hold: None,
        measure,
    };
    Ok((Outcome::of(decision, false), after))
}

async fn ask(
    brain: &Brain,
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    config: &Settings,
    text: &str,
    call: &Call<'_>,
    asked: &mut Asked,
) -> Result<&'static str, Reason> {
    let body = |model: &str| intent::request(model, text);
    let content = ask_model(brain, store, secrets, config, &body, call, asked).await?;
    intent::parse(&content)
}

/// What the local model says to the request `body` makes for it.
async fn ask_model(
    brain: &Brain,
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    config: &Settings,
    body: &(dyn Fn(&str) -> Value + Sync),
    call: &Call<'_>,
    asked: &mut Asked,
) -> Result<String, Reason> {
    let found = match pick(brain, store, secrets, config, call).await {
        Ok(found) => asked.pick.insert(found),
        Err((reason, refused)) => {
            asked.pick = refused;
            locked(&brain.pace).lost();
            return Err(reason);
        }
    };
    asked.is_on_device = true;
    let mut body = body(&found.model);
    if found.row.preset_id.as_deref() == Some("lmstudio") {
        body["ttl"] = json!(config.idle_unload_min * 60);
    }
    let target = local_target(store, secrets, &found.row.id)?;
    if call.cancel.is_cancelled() {
        return Err(Reason::Cancelled);
    }
    asked.is_sent = true;
    let sent = call
        .json(target, "/chat/completions", Some(&body), MAX_ANSWER_BODY)
        .await;
    if let Err(Reason::Unreachable | Reason::HttpStatus) = sent {
        // The next turn looks again.
        brain.forget();
        locked(&brain.pace).lost();
    }
    let response = asked.response.insert(sent?);
    let content = response["choices"][0]["message"]["content"].as_str();
    Ok(content.ok_or(Reason::BadBody)?.into())
}

/// Every request to a model leaves a usage record, as long as its turn is still there to be recorded;
/// a local one costs nothing.
fn usage_of(conversation_id: &str, asked: &Asked, decision: &BrainDecision) -> Option<NewUsage> {
    let found = asked.pick.as_ref().filter(|_| asked.is_sent)?;
    let usage = asked.response.as_ref().map(|r| &r["usage"]);
    // A count no runtime could mean is left out, not the whole record.
    let tokens = |field: &str| {
        let count = usage.and_then(|u| u[field].as_i64());
        count.filter(|n| (0..=MAX_FIGURE).contains(n))
    };
    let (tokens_in, tokens_out) = (tokens("prompt_tokens"), tokens("completion_tokens"));
    Some(NewUsage {
        kind: "brain".into(),
        conversation_id: Some(conversation_id.into()),
        turn_id: Some(decision.turn_id.clone()),
        message_id: None,
        route_id: Some(found.row.id.clone()),
        route_label: found.row.name.clone(),
        model_label: found.model.clone(),
        tokens_in: Some(tokens_in.unwrap_or(0)),
        tokens_out: Some(tokens_out.unwrap_or(0)),
        estimated: tokens_in.is_none() || tokens_out.is_none(),
        price_in_micros: Some(0),
        price_out_micros: Some(0),
        ttft_ms: None,
        total_ms: Some(decision.duration_ms),
        status: match decision.reason.as_deref() {
            None => "ok",
            Some("cancelled") => "cancelled",
            Some(_) => "error",
        }
        .into(),
        error_code: decision.reason.clone(),
    })
}

/// Of a step after the intent one. Without its turn: `brain_times` measures the intent step only.
fn side_usage(
    conversation_id: &str,
    asked: &Asked,
    took_ms: i64,
    reason: Option<Reason>,
) -> Option<NewUsage> {
    let ended = BrainDecision {
        duration_ms: took_ms,
        reason: reason.map(|r| r.code().into()),
        ..BrainDecision::default()
    };
    let mut usage = usage_of(conversation_id, asked, &ended)?;
    usage.turn_id = None;
    Some(usage)
}

fn count_timeouts(in_a_row: &AtomicU8, reason: Option<Reason>) {
    match reason {
        Some(Reason::Timeout) => _ = in_a_row.fetch_add(1, Ordering::Relaxed),
        Some(Reason::Cancelled) => {}
        _ => in_a_row.store(0, Ordering::Relaxed),
    }
}

/// Ollama needs a call of its own; LM Studio takes the time with the request (`ttl`), and after a
/// timeout only it can tell whether the model was loaded.
fn hold_of(
    config: &Settings,
    asked: &Asked,
    reason: Option<Reason>,
    (conversation_id, is_on): Caller,
) -> Option<Hold> {
    let found = asked
        .pick
        .as_ref()
        .filter(|p| asked.is_sent && (p.is_ollama() || reason == Some(Reason::Timeout)))?;
    if matches!(reason, Some(Reason::Unreachable | Reason::Cancelled)) {
        return None;
    }
    Some(Hold {
        choice: Choice {
            connection_id: found.row.id.clone(),
            model: found.model.clone(),
        },
        is_ollama: found.is_ollama(),
        keep_alive_secs: config.idle_unload_min * 60,
        conversation_id: conversation_id.into(),
        is_on,
    })
}

#[cfg(test)]
mod tests;
