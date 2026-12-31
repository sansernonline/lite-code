//! Mini Brain for the questions of an evaluation set (FR-BRAIN-14): the same steps, on a database in memory
//! and with a state of its own, so a run changes nothing that the chats use.
use super::{db_failed, locked, Brain};
use crate::store::{Store, TrialQuestion};
use std::sync::{Arc, Mutex};

pub struct Trial {
    pub store: Mutex<Store>,
    pub brain: Brain,
}

/// The run that is going on, if any.
#[derive(Default)]
pub struct Trials(Mutex<Option<Arc<Trial>>>);

impl Trials {
    /// In place of any before it.
    pub fn start(&self, store: &Mutex<Store>) -> Result<(), String> {
        let trial = Trial {
            store: Mutex::new(locked(store).for_trial().map_err(db_failed)?),
            brain: Brain::default(),
        };
        self.end();
        *locked(&self.0) = Some(Arc::new(trial));
        Ok(())
    }

    pub fn end(&self) {
        if let Some(trial) = locked(&self.0).take() {
            trial.brain.cancel_all();
        }
    }

    /// The turn that Mini Brain is then asked about, as one of a chat.
    pub fn ask(&self, question: &TrialQuestion) -> Result<String, String> {
        let trial = locked(&self.0).clone().ok_or("invalid_record")?;
        let asked = locked(&trial.store).begin_trial_question(question);
        asked.map_err(|e| e.code().into())
    }

    /// `None`: the turn is one of the user's chats.
    pub fn of(&self, turn_id: &str) -> Option<Arc<Trial>> {
        let trial = locked(&self.0).clone()?;
        let is_here = locked(&trial.store).brain_turn(turn_id).is_ok();
        is_here.then_some(trial)
    }
}
