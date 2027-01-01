//! PR-BRAIN-RISK-001 (FR-BRAIN-16, FR-EXEC-05): a second opinion on a command the parser has judged. The
//! model names one danger from a closed list; it has no word for "safe" or "allow", and what it says can only
//! raise the level (CON-09). It gets the command and what the parser found, never what a tool, a file or a web
//! page said.
use super::endpoint::Call;
use super::{
    ask_model, hold_of, locked, settings, side_usage, Asked, Brain, Caller, Hold, Reason, Settings,
};
use crate::keychain::SecretStore;
use crate::policy::{CommandFacts, RiskLevel};
use crate::store::Store;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Mutex;
use tokio::time::Instant;

const PROMPT: &str = include_str!("../../../prompts/brain/risk/PR-BRAIN-RISK-001/v1.md");
const SCHEMA: &str = include_str!("../../../prompts/schemas/brain-risk-v1.schema.json");
const MAX_ANSWER_TOKENS: u32 = 24;
const MAX_ANSWER_BYTES: usize = 1024;
/// A longer command is not cut, which could hide its end: it counts as one that could not be judged.
const MAX_CHARS: usize = 3000;
const MAX_WRITES: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Concern {
    DeletesData,
    SendsDataOut,
    ChangesLiveSystem,
    RunsUnknownCode,
    ChangesMachine,
}

/// What the step came to. Only `level` turns it into a risk level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Advice {
    /// Switched off, or no Mini Brain was ever set up: the parser's level stands.
    Off,
    NoConcern,
    Raised {
        concern: Concern,
    },
    /// On, but there is no usable answer (FR-BRAIN-09).
    Failed {
        reason: &'static str,
    },
}

impl Concern {
    fn code(self) -> &'static str {
        match self {
            Self::DeletesData => "deletes_data",
            Self::SendsDataOut => "sends_data_out",
            Self::ChangesLiveSystem => "changes_live_system",
            Self::RunsUnknownCode => "runs_unknown_code",
            Self::ChangesMachine => "changes_machine",
        }
    }
}

impl Advice {
    /// For the record of the decision.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::NoConcern => "no_concern",
            Self::Raised { concern } => concern.code(),
            Self::Failed { reason } => reason,
        }
    }

    /// The user stopped the chat, or everything, while the model was looking.
    pub fn is_stopped(&self) -> bool {
        let stopped = Reason::Cancelled.code();
        matches!(self, Self::Failed { reason } if *reason == stopped)
    }

    /// The level to hand to the gate, which takes the higher of this and its own.
    pub fn level(&self, judged: RiskLevel) -> Option<RiskLevel> {
        match self {
            Self::Off => None,
            Self::NoConcern => Some(judged),
            Self::Raised { .. } => Some(judged.escalated()),
            Self::Failed { .. } => Some(RiskLevel::Destructive),
        }
    }
}

/// A command as it was asked for. There is no field for content from outside, only that there was some.
pub struct Question<'a> {
    /// What `Brain::cancel` stops it by.
    pub stop_id: &'a str,
    pub conversation_id: &'a str,
    pub command: &'a str,
    pub facts: &'a CommandFacts,
    pub is_after_outside: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    concern: Named,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Named {
    None,
    Unsure,
    #[serde(untagged)]
    Some(Concern),
}

pub(super) fn request(model: &str, question: &Question) -> Value {
    let schema: Value = serde_json::from_str(SCHEMA).unwrap_or_default();
    let system = PROMPT.splitn(3, "---").nth(2).unwrap_or(PROMPT).trim();
    let facts = question.facts;
    let writes: Vec<&String> = facts.writes.iter().take(MAX_WRITES).collect();
    let input = json!({
        "app_level": facts.risk,
        "command": question.command,
        "found": {
            "after_outside_content": question.is_after_outside,
            "commands": facts.commands,
            "not_all_readable": facts.is_unclear,
            "uses_network": facts.uses_network,
            "writes": writes,
        },
    });
    json!({
        "model": model,
        "stream": false,
        "temperature": 0,
        "max_tokens": MAX_ANSWER_TOKENS,
        "response_format": {
            "type": "json_schema",
            "json_schema": { "name": "brain_risk", "strict": true, "schema": schema },
        },
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": input.to_string() },
        ],
    })
}

pub(super) fn read(content: &str) -> Result<Advice, Reason> {
    let content = content.trim();
    if content.len() > MAX_ANSWER_BYTES || !content.starts_with('{') {
        return Err(Reason::OffSchema);
    }
    let answer: Answer = serde_json::from_str(content).map_err(|_| Reason::OffSchema)?;
    match answer.concern {
        Named::None => Ok(Advice::NoConcern),
        Named::Unsure => Err(Reason::Abstain),
        Named::Some(concern) => Ok(Advice::Raised { concern }),
    }
}

/// Between the parser and the gate. Whatever goes wrong while it is on is a failure, never "no concern".
pub async fn advise(
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    brain: &Brain,
    question: &Question<'_>,
) -> (Advice, Option<Hold>) {
    let started = Instant::now();
    let failed = |reason: Reason| Advice::Failed {
        reason: reason.code(),
    };
    let config = {
        let store = locked(store);
        let chat = store.chat_brain_enabled(question.conversation_id);
        match (settings::load(&store), chat) {
            (Ok(config), Ok(chat)) if config.is_advising(chat) => config,
            (Ok(_), Ok(_)) => return (Advice::Off, None),
            _ => return (failed(Reason::BadBody), None),
        }
    };
    if question.command.chars().count() > MAX_CHARS {
        return (failed(Reason::TooLarge), None);
    }
    let is_paused = {
        let mut pace = locked(&brain.pace);
        pace.follow(&config);
        pace.paused_choice().is_some()
    };
    if is_paused {
        return (failed(Reason::TooSlow), None);
    }
    let Some(running) = brain.begin(question.stop_id) else {
        return (failed(Reason::Cancelled), None);
    };
    let call = Call {
        providers: &brain.providers,
        deadline: started + config.step_limit(),
        cancel: &running.cancel,
    };
    let mut asked = Asked::default();
    let body = |model: &str| request(model, question);
    let content = ask_model(brain, store, secrets, &config, &body, &call, &mut asked).await;
    let result = content.and_then(|content| read(&content));
    let result = match running.cancel.is_cancelled() {
        true => Err(Reason::Cancelled),
        false => result,
    };
    let reason = result.as_ref().err().copied();
    let took = started.elapsed().as_millis() as i64;
    if let Some(usage) = side_usage(question.conversation_id, &asked, took, reason) {
        // The figures are for the screens: a record that cannot be written changes no level.
        let _ = locked(store).add_usage(&usage);
    }
    let advice = result.unwrap_or_else(|reason| match reason {
        // Nobody chose a model and none ever answered here: there is no Mini Brain that could be down.
        Reason::NoConnection | Reason::NoModel | Reason::Unreachable | Reason::Timeout
            if config.connection_id.is_none()
                && locked(store).has_used_brain().is_ok_and(|used| !used) =>
        {
            Advice::Off
        }
        reason => failed(reason),
    });
    let caller: Caller = (question.conversation_id, Settings::is_advising);
    (advice, hold_of(&config, &asked, reason, caller))
}

#[cfg(test)]
mod tests;
