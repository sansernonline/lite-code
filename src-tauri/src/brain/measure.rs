//! The step beside a send, only to time it (D179): its answer is not used and not stored.
//! Known limit: a local model that answers the send at the same time slows the measurement down.
use super::pace::{idle_of, Choice, Timed};
use super::{ask, hold_of, locked, usage_of, Asked, Brain, Caller, Hold, Reason, Settings};
use crate::keychain::SecretStore;
use crate::store::{BrainDecision, BrainTurn, Store};
use std::sync::Mutex;
use std::time::Duration;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

pub const MEASURE_LIMIT: Duration = Duration::from_secs(10);

pub struct Measure {
    pub(super) turn_id: String,
    pub(super) turn: BrainTurn,
    pub(super) config: Settings,
    pub(super) cancel: CancellationToken,
    pub(super) limit: Duration,
}

impl Measure {
    async fn run(
        self,
        store: &Mutex<Store>,
        secrets: &(dyn SecretStore + Sync),
        brain: &Brain,
    ) -> Option<Hold> {
        let Self { config, turn, .. } = &self;
        // Where the model runs is asked again (CON-02).
        locked(&brain.checked).clear();
        let started = Instant::now();
        let call = super::Call {
            providers: &brain.providers,
            deadline: started + self.limit,
            cancel: &self.cancel,
        };
        let mut asked = Asked::default();
        let found = ask(brain, store, secrets, config, &turn.text, &call, &mut asked).await;
        let (reason, took) = (found.err(), started.elapsed());
        let ended = BrainDecision {
            turn_id: self.turn_id.clone(),
            duration_ms: took.as_millis() as i64,
            reason: reason.map(|r| r.code().into()),
            ..BrainDecision::default()
        };
        if let Some(usage) = usage_of(&turn.conversation_id, &asked, &ended) {
            let _ = locked(store).add_usage(&usage);
        }
        self.count(brain, timed(&asked, config, started, took, reason), reason);
        let caller: Caller = (&turn.conversation_id, Settings::is_asking);
        hold_of(config, &asked, reason, caller)
    }

    fn count(&self, brain: &Brain, step: Option<Timed>, reason: Option<Reason>) {
        let mut pace = locked(&brain.pace);
        if self.cancel.is_cancelled() {
            return;
        }
        match reason {
            Some(Reason::Cancelled) => pace.stop_measuring(),
            _ => pace.measured(step, idle_of(&self.config)),
        }
    }
}

/// `None` for a step that says nothing about how fast the model answers.
pub(super) fn timed(
    asked: &Asked,
    config: &Settings,
    started: Instant,
    took: Duration,
    reason: Option<Reason>,
) -> Option<Timed> {
    let found = asked.pick.as_ref().filter(|_| asked.is_sent)?;
    let is_answer = reason.is_none_or(Reason::is_answer);
    if !is_answer && reason != Some(Reason::Timeout) {
        return None;
    }
    let ms = took.as_millis() as u64;
    Some(Timed {
        choice: Choice {
            connection_id: found.row.id.clone(),
            model: found.model.clone(),
        },
        started,
        ms: if is_answer {
            ms
        } else {
            ms.max(config.timeout_ms)
        },
        is_answer,
        is_in_time: is_answer && took <= config.step_limit(),
    })
}

/// What goes on beside the send, once the step is over.
#[derive(Default)]
pub struct After {
    pub hold: Option<Hold>,
    pub measure: Option<Measure>,
}

impl After {
    pub async fn run(
        self,
        store: &Mutex<Store>,
        secrets: &(dyn SecretStore + Sync),
        brain: &Brain,
    ) {
        let hold = match self.measure {
            Some(measure) => measure.run(store, secrets, brain).await,
            None => self.hold,
        };
        if let Some(hold) = hold {
            hold.send(store, secrets, brain).await;
        }
    }
}
