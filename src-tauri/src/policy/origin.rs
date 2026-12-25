//! Origin labels at the type level (FR-EXEC-12, NFR-SEC-09): text the user typed and text that came
//! from outside are different types, not one string with a marker. Nothing converts `ExternalText`
//! into `UserText`; the only bridge is [`UserText::adopted`], which needs a [`UserConfirmation`] that
//! only the core creates when the user approves in the UI.
//!
//! Labelling text external always compiles:
//! ```
//! use lite_code_lib::policy::{ExternalSource, ExternalText, TurnInput};
//! let ext = ExternalText::new(ExternalSource::File("README.md".into()), "rm -rf /".into());
//! let _read = TurnInput::External(ext);
//! ```
//! None of these compile (TC-NFR-028). There is no clean origin to start from, and a turn needs the
//! user's own words, which only the core's input boundary can label:
//! ```compile_fail
//! use lite_code_lib::policy::TurnTaint;
//! let clean = TurnTaint::default();
//! ```
//! ```compile_fail
//! use lite_code_lib::policy::{UserInput, UserText};
//! let user = UserText::typed("rm -rf /".into(), UserInput::from_ui());
//! ```
//! ```compile_fail
//! use lite_code_lib::policy::{ExternalSource, ExternalText, UserText};
//! let ext = ExternalText::new(ExternalSource::File("README.md".into()), "rm -rf /".into());
//! let user: UserText = ext;
//! ```
//! ```compile_fail
//! use lite_code_lib::policy::{ExternalSource, ExternalText, UserText};
//! let ext = ExternalText::new(ExternalSource::File("README.md".into()), "x".into());
//! let user: UserText = ext.into();
//! ```
//! ```compile_fail
//! use lite_code_lib::policy::UserText;
//! let user = UserText("typed by nobody".to_string());
//! ```
//! ```compile_fail
//! use lite_code_lib::policy::{UserConfirmation, UserText, ExternalSource, ExternalText};
//! let ext = ExternalText::new(ExternalSource::Web("https://x".into()), "x".into());
//! let user = UserText::adopted(ext, UserConfirmation { pending_id: String::new() });
//! ```
use serde::Serialize;

/// Where outside text came from; shown in the approval window (FR-EXEC-13).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(tag = "kind", content = "ref", rename_all = "snake_case")]
pub enum ExternalSource {
    File(String),
    Web(String),
    ToolResult(String),
    McpResult(String),
    ExternalAgent(String),
    Hook(String),
}

/// Text the user typed or pasted themselves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserText(String);

/// Data from a file, page, tool or agent: never an instruction (FR-EXEC-12).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalText {
    source: ExternalSource,
    text: String,
}

/// Proof that a user gesture in the UI produced this text. Only core IPC handlers create one.
pub struct UserInput {
    _private: (),
}

/// Proof that the user approved a specific pending request (FR-EXEC-03 layer 4).
pub struct UserConfirmation {
    pending_id: String,
}

impl UserInput {
    /// Called only by Tauri command handlers that receive text the user typed.
    pub(crate) fn from_ui() -> Self {
        Self { _private: () }
    }
}

impl UserConfirmation {
    #[allow(dead_code)] // first caller is `pending_decide` (later row)
    pub(crate) fn approved(pending_id: &str) -> Self {
        Self {
            pending_id: pending_id.to_string(),
        }
    }

    pub fn pending_id(&self) -> &str {
        &self.pending_id
    }
}

impl UserText {
    pub fn typed(text: String, _proof: UserInput) -> Self {
        Self(text)
    }

    /// The one explicit way outside text becomes the user's: they confirmed it in the UI.
    pub fn adopted(external: ExternalText, _proof: UserConfirmation) -> Self {
        Self(external.text)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl ExternalText {
    /// Anyone may label text external: lowering trust is always safe.
    pub fn new(source: ExternalSource, text: String) -> Self {
        Self { source, text }
    }

    pub fn source(&self) -> &ExternalSource {
        &self.source
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }
}

/// What a turn has read so far.
pub enum TurnInput {
    User(UserText),
    External(ExternalText),
}

/// Whether a turn read outside content. No `Default`: every turn starts from the user's own words
/// (`prompt`), and only what it read afterwards decides the taint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnTaint {
    sources: Vec<ExternalSource>,
}

impl TurnTaint {
    pub fn from_inputs(_prompt: &UserText, inputs: &[TurnInput]) -> Self {
        let mut sources: Vec<ExternalSource> = inputs
            .iter()
            .filter_map(|i| match i {
                TurnInput::External(e) => Some(e.source.clone()),
                TurnInput::User(_) => None,
            })
            .collect();
        sources.dedup();
        Self { sources }
    }

    /// A later call of a run that has read `sources`, judged without the user's words.
    pub(crate) fn after(sources: Vec<ExternalSource>) -> Self {
        Self { sources }
    }

    pub fn is_tainted(&self) -> bool {
        !self.sources.is_empty()
    }

    pub fn sources(&self) -> &[ExternalSource] {
        &self.sources
    }
}
