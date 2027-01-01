//! `brain.*` of `app_settings`. Checked here on the way in and again on the way out.
use super::endpoint::Call;
use super::pick::is_choosable;
use super::{db_failed, locked, Brain, Health};
use crate::keychain::SecretStore;
use crate::providers::{is_local_model, is_on_this_machine};
use crate::store::{Result, Store};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::ops::RangeInclusive;
use std::sync::atomic::Ordering;
use std::sync::Mutex;
use std::time::Duration;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

// The mockup's field; FR-BRAIN-08 gives 800 as the default.
const TIMEOUT_MS: RangeInclusive<i64> = 100..=5000;
const DEFAULT_TIMEOUT_MS: u64 = 800;
// No source gives these (OQ): five minutes is Ollama's own default.
const IDLE_MIN: RangeInclusive<i64> = 1..=240;
const DEFAULT_IDLE_MIN: u64 = 5;
// The mockup's slider. 0.95 until it was measured (D92).
const ANSWER_MIN: RangeInclusive<f64> = 0.5..=0.99;
const DEFAULT_ANSWER_MIN: f64 = 0.95;
pub const MAX_MODEL_CHARS: usize = 200;
/// Of the wait time, for what follows the deadline: a late timer and storing the decision took 70 ms
/// at p95 and 114 ms at most (10,000 characters, debug build, `time_of_each_part_after_the_deadline`,
/// 2026-12-29).
const SAVE_TIME: Duration = Duration::from_millis(100);
/// How long a runtime's word that a model runs here is kept (security finding 66).
pub const REMOTE_CHECK_FOR: Duration = Duration::from_secs(60);
/// The longest a keep-alive call may hang.
pub const HOLD_LIMIT: Duration = Duration::from_secs(15);
/// Choosing a model is a press, not a turn, so it may wait for the runtime.
const CHOOSE_LIMIT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub enabled: bool,
    pub timeout_ms: u64,
    pub idle_unload_min: u64,
    /// How sure Mini Brain must be to answer from memory by itself (FR-BRAIN-13).
    pub answer_min: f64,
    /// With `model`; `None` takes the first local connection and its Ministral.
    pub connection_id: Option<String>,
    pub model: Option<String>,
    pub functions: Functions,
}

/// The switches of what Mini Brain does (FR-BRAIN-03). `enabled` and the chat's own switch win over them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Functions {
    pub intent: bool,
    pub rewrite: bool,
    pub route: bool,
    pub memory: bool,
    pub risk: bool,
    pub context: bool,
}

/// What is left out stays as it is.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FunctionsChange {
    intent: Option<bool>,
    rewrite: Option<bool>,
    route: Option<bool>,
    memory: Option<bool>,
    risk: Option<bool>,
    context: Option<bool>,
}

impl Settings {
    /// Only for a message whose intent was asked for. `chat` is the chat's own switch, here and below.
    pub(super) fn is_rewriting(&self, chat: Option<bool>) -> bool {
        self.is_asking(chat) && self.functions.rewrite
    }

    /// Only for a message whose intent is a question.
    pub(super) fn is_routing(&self, chat: Option<bool>) -> bool {
        self.is_asking(chat) && self.functions.route
    }

    /// Only for a message whose intent was asked for: that step finds out whether the model answers here.
    pub(super) fn is_picking(&self, chat: Option<bool>) -> bool {
        self.is_asking(chat) && self.functions.context
    }

    pub(super) fn is_advising(&self, chat: Option<bool>) -> bool {
        self.enabled && self.functions.risk && chat != Some(false)
    }

    pub(super) fn is_asking(&self, chat: Option<bool>) -> bool {
        self.enabled && self.functions.intent && chat != Some(false)
    }

    pub(super) fn is_noting(&self, chat: Option<bool>) -> bool {
        self.enabled && self.functions.memory && chat != Some(false)
    }

    /// How long the step may ask, so that all of it ends within the wait time.
    pub(super) fn step_limit(&self) -> Duration {
        let wait = Duration::from_millis(self.timeout_ms);
        // Of the shortest waits half is still for the model.
        wait - SAVE_TIME.min(wait / 2)
    }
}

/// What is left out stays as it is. An empty `connectionId` returns to the default.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Change {
    pub enabled: Option<bool>,
    pub timeout_ms: Option<i64>,
    pub idle_unload_min: Option<i64>,
    pub answer_min: Option<f64>,
    pub connection_id: Option<String>,
    pub model: Option<String>,
    #[serde(default)]
    pub functions: FunctionsChange,
}

pub(super) fn load(store: &Store) -> Result<Settings> {
    let number = |key: &str, range: RangeInclusive<i64>, default: u64| -> Result<u64> {
        let found = store.setting(key)?.and_then(|v| v.as_i64());
        let fits = found.filter(|n| range.contains(n));
        Ok(fits.map_or(default, |n| n as u64))
    };
    let text = |key: &str| -> Result<Option<String>> {
        let found = store.setting(key)?;
        Ok(found
            .and_then(|v| v.as_str().map(String::from))
            .filter(|t| !t.is_empty()))
    };
    let answer_min = store.setting("brain.answerMin")?.and_then(|v| v.as_f64());
    let switch =
        |key: &str| -> Result<Option<bool>> { Ok(store.setting(key)?.and_then(|v| v.as_bool())) };
    let is_on = |key: &str| -> Result<bool> { Ok(switch(key)?.unwrap_or(true)) };
    Ok(Settings {
        enabled: is_on("brain.enabled")?,
        timeout_ms: number("brain.timeoutMs", TIMEOUT_MS, DEFAULT_TIMEOUT_MS)?,
        idle_unload_min: number("brain.idleUnloadMin", IDLE_MIN, DEFAULT_IDLE_MIN)?,
        answer_min: answer_min
            .filter(|n| ANSWER_MIN.contains(n))
            .unwrap_or(DEFAULT_ANSWER_MIN),
        connection_id: text("brain.connectionId")?,
        model: text("brain.model")?,
        functions: Functions {
            intent: is_on("brain.functions.intent")?,
            rewrite: is_on("brain.functions.rewrite")?,
            route: is_on("brain.functions.route")?,
            memory: is_on("brain.functions.memory")?,
            risk: is_on("brain.functions.risk")?,
            // Off until it is measured to bring back what the app left out (D254).
            context: switch("brain.functions.context")?.unwrap_or(false),
        },
    })
}

pub fn settings(store: &Mutex<Store>) -> std::result::Result<Settings, String> {
    load(&locked(store)).map_err(db_failed)
}

/// All of the change or none of it.
pub(super) fn set_settings(
    store: &Mutex<Store>,
    change: Change,
) -> std::result::Result<Settings, String> {
    let is_out = |value: Option<i64>, range: &RangeInclusive<i64>| {
        value.is_some_and(|n| !range.contains(&n))
    };
    if is_out(change.timeout_ms, &TIMEOUT_MS) {
        return Err("brain_timeout_range".into());
    }
    if is_out(change.idle_unload_min, &IDLE_MIN) {
        return Err("brain_idle_range".into());
    }
    if change.answer_min.is_some_and(|n| !ANSWER_MIN.contains(&n)) {
        return Err("brain_answer_range".into());
    }
    let store = locked(store);
    let choice = match (&change.connection_id, &change.model) {
        (None, None) => None,
        (Some(id), None) if id.is_empty() => Some(("", "")),
        (Some(id), Some(model)) => {
            // TC-BRAIN-034: a cloud model cannot be chosen, whatever the screen offers.
            let row = store.connection(id).map_err(db_failed)?;
            let is_allowed =
                row.is_some_and(|row| is_on_this_machine(&row)) && is_local_model(model);
            if !is_allowed {
                return Err("brain_model_not_local".into());
            }
            Some((id.as_str(), model.as_str()))
        }
        _ => return Err("invalid_record".into()),
    };
    let functions = change.functions;
    let entries = [
        ("brain.enabled", change.enabled.map(|v| json!(v))),
        ("brain.timeoutMs", change.timeout_ms.map(|v| json!(v))),
        (
            "brain.idleUnloadMin",
            change.idle_unload_min.map(|v| json!(v)),
        ),
        ("brain.answerMin", change.answer_min.map(|v| json!(v))),
        ("brain.connectionId", choice.map(|c| json!(c.0))),
        ("brain.model", choice.map(|c| json!(c.1))),
        ("brain.functions.intent", functions.intent.map(|v| json!(v))),
        (
            "brain.functions.rewrite",
            functions.rewrite.map(|v| json!(v)),
        ),
        ("brain.functions.route", functions.route.map(|v| json!(v))),
        ("brain.functions.memory", functions.memory.map(|v| json!(v))),
        ("brain.functions.risk", functions.risk.map(|v| json!(v))),
        (
            "brain.functions.context",
            functions.context.map(|v| json!(v)),
        ),
    ];
    let entries: Vec<_> = entries
        .into_iter()
        .filter_map(|(key, value)| Some((key, value?)))
        .collect();
    store.save_settings(&entries).map_err(db_failed)?;
    load(&store).map_err(db_failed)
}

/// `set_settings` behind the runtime's own word on where a newly chosen model runs.
pub async fn choose(
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    brain: &Brain,
    change: Change,
) -> std::result::Result<Settings, String> {
    if let (Some(id), Some(model)) = (&change.connection_id, &change.model) {
        let call = Call {
            providers: &brain.providers,
            deadline: Instant::now() + CHOOSE_LIMIT,
            cancel: &CancellationToken::new(),
        };
        let is_allowed =
            is_local_model(model) && is_choosable(brain, store, secrets, id, model, &call).await;
        if !is_allowed {
            return Err("brain_model_not_local".into());
        }
    }
    let saved = set_settings(store, change)?;
    brain.forget();
    // Another model or a longer limit may be enough for the notes and the wording.
    brain.memory_timeouts.store(0, Ordering::Relaxed);
    brain.rewrite_timeouts.store(0, Ordering::Relaxed);
    brain.route_timeouts.store(0, Ordering::Relaxed);
    brain.context_timeouts.store(0, Ordering::Relaxed);
    locked(&brain.pace).follow(&saved);
    if !saved.enabled || !saved.functions.memory {
        brain.stop_notes();
    }
    if !saved.enabled || !saved.functions.intent {
        locked(&brain.pace).start_fresh();
        // The screen drops its notice, so an outage that goes on is told again after "on".
        *locked(&brain.health) = Health::default();
    }
    Ok(saved)
}
