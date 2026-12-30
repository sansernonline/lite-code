//! Deterministic command policy (FR-EXEC-02–04, 06–07, 12–13, 15, 17–19). The authority lives here
//! in the Rust core; the UI only mirrors the types (src/core/policy). No model output is ever the
//! sole reason a command runs (CON-09), and reading command text is not the security boundary —
//! the OS sandbox of rows 5–6 is (CON-11).
mod analyze;
pub mod audit;
pub mod command;
mod denylist;
mod fold;
mod gate;
pub mod messages;
mod origin;
mod paths;
mod risk;
mod rules;
pub mod shell;

pub use analyze::{analyze, Analysis, Segment};
pub use audit::{evaluate_and_record, Outcome, RecordedDecision};
pub use denylist::HardDeny;
pub use gate::{
    facts_of, Action, ActorType, Caller, CommandFacts, DecidedBy, Decision, DenyReason, FileOp,
    HookVerdict, LayerOutcome, LayerVerdict, Request, Tool, Verdict, MAX_PROGRAM_CHARS,
};
pub use origin::{
    ExternalSource, ExternalText, TurnInput, TurnTaint, UserConfirmation, UserInput, UserText,
};
pub use paths::{normalize, protected_class, ProtectedClass};
pub use risk::RiskLevel;
pub use rules::is_hidden_char;
pub use rules::{tidy, CautionLevel, PolicyConfig, Rule, RuleError};
pub(crate) use shell::has_percent_modifier;
pub use shell::ShellKind;

#[cfg(test)]
mod tests;
