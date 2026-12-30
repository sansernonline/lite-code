//! What lives in memory only: the calls waiting for the user, and what each run has read and was
//! allowed. A restart forgets all of it, so nothing is approved by leftovers.
use super::engine::Advised;
use super::input::Input;
use super::spec::Func;
use super::web::Web;
use crate::brain::risk::{Advice, Question};
use crate::fs::{Checkpoint, FileAccess};
use crate::policy::ExternalSource;
use crate::proc::Runner;
use crate::sandbox::SandboxBackend;
use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

pub const MAX_OPEN: usize = 100;
const KEEP_DECIDED: usize = 200;
const KEEP_RUNS: usize = 256;

/// The call as the user is asked about it; `input` is what runs, whatever the web view says later.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    pub pending_id: String,
    pub conversation_id: String,
    pub run_id: String,
    pub call_id: String,
    pub tool_key: &'static str,
    pub args: Value,
    pub title: String,
    pub target: String,
    /// The chat had read content from outside when this was asked for.
    pub outside: bool,
    pub risk: Option<u8>,
    /// What Mini Brain said of the command; `None` when it was not asked.
    pub(super) advice: Option<Advised>,
    /// FR-BRAIN-17: Mini Brain held too many commands of this chat, so all of it asks.
    pub asks_every_time: bool,
    pub waiting_since: i64,
    #[serde(skip)]
    pub func: Func,
    #[serde(skip)]
    pub input: Input,
}

/// Why a request is no longer open.
#[derive(Debug, Clone)]
pub enum Closed {
    Approved(String),
    Rejected(String),
    Stopped,
}

/// Sources kept per chat: any one is enough to taint, so more add nothing.
const KEEP_SOURCES: usize = 32;

pub(super) struct RunState {
    pub allowed: HashSet<Func>,
    pub checkpoint: Arc<Checkpoint>,
}

/// FR-BRAIN-17. Fixed on purpose: no setting and no command changes them (TC-BRAIN-022).
const MAX_HELD_IN_A_ROW: u32 = 3;
const MAX_HELD: u32 = 20;

/// The commands of one chat that Mini Brain raised, since the app started.
#[derive(Default)]
struct Held {
    in_a_row: u32,
    total: u32,
    /// Stays on once reached.
    is_over: bool,
}

#[derive(Default)]
pub(super) struct State {
    pub open: Vec<Pending>,
    pub closed: VecDeque<(String, Closed)>,
    runs: HashMap<(String, String), RunState>,
    /// Outside content each chat has read: it stays in the history the model sees, so later runs
    /// count as tainted too (FR-EXEC-12, D151).
    sources: HashMap<String, Vec<ExternalSource>>,
    /// Chats whose stored history has been looked at since the app started.
    pub recalled: HashSet<String>,
    order: VecDeque<(String, String)>,
    held: HashMap<String, Held>,
}

impl State {
    pub fn close(&mut self, pending_id: &str, why: Closed) -> Option<Pending> {
        let at = self.open.iter().position(|p| p.pending_id == pending_id)?;
        self.closed.push_back((pending_id.into(), why));
        if self.closed.len() > KEEP_DECIDED {
            self.closed.pop_front();
        }
        Some(self.open.remove(at))
    }

    pub fn taint(&mut self, conversation: &str, source: ExternalSource) {
        let sources = self.sources.entry(conversation.into()).or_default();
        if sources.len() < KEEP_SOURCES && !sources.contains(&source) {
            sources.push(source);
        }
    }

    /// A failure is asked about each time already, and says nothing about the command.
    pub fn count_advice(&mut self, conversation: &str, advice: &Advice) {
        let held = self.held.entry(conversation.into()).or_default();
        match advice {
            Advice::Raised { .. } => {
                held.in_a_row += 1;
                held.total += 1;
            }
            Advice::NoConcern => held.in_a_row = 0,
            Advice::Failed { .. } | Advice::Off => {}
        }
        held.is_over |= held.in_a_row >= MAX_HELD_IN_A_ROW || held.total >= MAX_HELD;
    }

    pub fn asks_every_time(&self, conversation: &str) -> bool {
        self.held.get(conversation).is_some_and(|held| held.is_over)
    }

    pub fn sources_of(&self, conversation: &str) -> Vec<ExternalSource> {
        self.sources.get(conversation).cloned().unwrap_or_default()
    }

    // simple: past `KEEP_RUNS` the oldest run forgets what it was allowed, and asks again.
    pub fn run(
        &mut self,
        conversation: &str,
        run: &str,
        checkpoints: &std::path::Path,
    ) -> &mut RunState {
        let key = (conversation.to_string(), run.to_string());
        if !self.runs.contains_key(&key) {
            self.order.push_back(key.clone());
            if self.order.len() > KEEP_RUNS {
                if let Some(oldest) = self.order.pop_front() {
                    self.runs.remove(&oldest);
                }
            }
        }
        self.runs.entry(key).or_insert_with(|| RunState {
            allowed: HashSet::new(),
            checkpoint: Arc::new(Checkpoint::new(
                checkpoints.join(Uuid::now_v7().to_string()),
            )),
        })
    }

    pub fn forget_allowed(&mut self, func: Func) {
        self.runs
            .values_mut()
            .for_each(|r| _ = r.allowed.remove(&func));
    }
}

pub type Events = Arc<dyn Fn(&str, Value) + Send + Sync>;

/// Mini Brain's second opinion on a command. It returns advice, never a verdict (CON-09).
pub type Advisor = Arc<dyn Fn(&Question) -> Advice + Send + Sync>;

/// The app's one set of built-in tools.
pub struct Toolbox {
    pub(super) files: FileAccess,
    pub(super) backend: Box<dyn SandboxBackend>,
    pub(super) web: Web,
    pub(super) checkpoints: PathBuf,
    /// Where interpreters are looked for.
    pub(super) search_path: Option<OsString>,
    /// Runs before each file of a search.
    #[cfg(test)]
    pub(super) on_file: Option<fn(super::engine::Host)>,
    /// One change of grants at a time, so a revoke is never written over.
    grant_writes: Mutex<()>,
    /// Where events for the screen go.
    events: OnceLock<Events>,
    advisor: OnceLock<Advisor>,
    state: Mutex<State>,
    web_stop: Mutex<CancellationToken>,
}

impl Toolbox {
    pub fn new(backend: Box<dyn SandboxBackend>, checkpoints: PathBuf) -> Self {
        Self {
            files: FileAccess::default(),
            backend,
            web: Web::default(),
            checkpoints,
            search_path: std::env::var_os("PATH"),
            #[cfg(test)]
            on_file: None,
            grant_writes: Mutex::default(),
            events: OnceLock::new(),
            advisor: OnceLock::new(),
            state: Mutex::default(),
            web_stop: Mutex::default(),
        }
    }

    /// Set once, before the grants of the last run are taken up.
    pub(crate) fn on_events(&self, events: Events) {
        let _ = self.events.set(events);
    }

    /// Set once. Without it the parser's level stands alone.
    pub(crate) fn on_command(&self, advisor: Advisor) {
        let _ = self.advisor.set(advisor);
    }

    pub(super) fn advisor(&self) -> Option<&Advisor> {
        self.advisor.get()
    }

    pub(super) fn events(&self) -> Option<&Events> {
        self.events.get()
    }

    pub(super) fn grant_writes(&self) -> MutexGuard<'_, ()> {
        self.grant_writes.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(super) fn web_stop(&self) -> CancellationToken {
        self.web_stop
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// An import changed what is stored: histories are looked at again, and after a replace the
    /// folders granted over the old data are gone.
    pub(crate) fn on_data_imported(&self, is_replaced: bool) {
        self.state().recalled.clear();
        if is_replaced {
            self.files.grants().clear();
        }
    }

    /// EXEC-010-E6: every open request is cancelled (and returned), every allowance for a run is
    /// taken back and a fetch in flight is dropped. New calls are refused by the runner until
    /// `resume_all`.
    pub fn on_emergency_stop(&self, runner: &Runner) -> Vec<Pending> {
        runner.halt();
        let mut stop = self.web_stop.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *stop).cancel();
        let mut state = self.state();
        state.runs.values_mut().for_each(|r| r.allowed.clear());
        let open: Vec<String> = state.open.iter().map(|p| p.pending_id.clone()).collect();
        open.iter()
            .filter_map(|id| state.close(id, Closed::Stopped))
            .collect()
    }
}
