//! TC-TOOL-001, 007–010, 013, 015, 019–020, 023–024 on the core side, against the fake backend
//! (real programs, no OS confinement; the boundary itself is the sandbox rows' tests).
use super::command::add_rule;
use super::engine::{Answer, ApprovalPolicy, Call, Host, Outcome, Scope, ToolResult};
use super::spec::{Func, Group};
use super::state::Toolbox;
use crate::fs::{GrantExpiry, GrantLevel, NewGrant};
use crate::policy::{PolicyConfig, Rule};
use crate::proc::{RateLimits, Runner};
use crate::sandbox::{FakeBackend, SandboxBackend};
use crate::store::tests::{new_conversation, MemoryStore, TempDir};
use crate::store::Store;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

mod advice;
mod allowance;
mod approval;
mod attachments;
mod command_line;
mod grants;
mod network;
mod privacy;
mod request;
mod rules;
mod safety;
mod screens;
mod stop;
mod tools;
mod web;

struct Rig {
    ws: TempDir,
    store: Mutex<Store>,
    runner: Runner,
    policy: Mutex<PolicyConfig>,
    tools: Toolbox,
    chat: String,
    calls: AtomicU32,
    _db: TempDir,
    _checkpoints: TempDir,
}

impl Rig {
    fn new(name: &str) -> Self {
        Self::on(name, Box::new(FakeBackend::default()))
    }

    fn on(name: &str, backend: Box<dyn SandboxBackend>) -> Self {
        let (db, ws) = (
            TempDir::new(&format!("{name}-db")),
            TempDir::new(&format!("{name}-ws")),
        );
        let checkpoints = TempDir::new(&format!("{name}-checkpoints"));
        let store = Store::open(&db.db(), &MemoryStore::default()).unwrap();
        let chat = new_conversation(&store, "one");
        let tools = Toolbox::new(backend, checkpoints.0.clone());
        let grant = NewGrant {
            path: &ws.0,
            level: GrantLevel::RwAsk,
            expiry: GrantExpiry::UntilRevoked,
            conversation_id: None,
            local_only: false,
        };
        tools.files.grants().create(grant, 0).unwrap();
        Self {
            ws,
            store: Mutex::new(store),
            runner: Runner::new(RateLimits::default()),
            policy: Mutex::default(),
            tools,
            chat,
            calls: AtomicU32::new(0),
            _db: db,
            _checkpoints: checkpoints,
        }
    }

    fn host(&self) -> Host<'_> {
        Host {
            store: &self.store,
            runner: &self.runner,
            policy: &self.policy,
        }
    }

    fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.ws.0.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn call_in(&self, chat: &str, run: &str, func: Func, args: Value) -> Outcome {
        let call = Call {
            conversation_id: chat.into(),
            run_id: run.into(),
            call_id: format!("c{}", self.calls.fetch_add(1, Ordering::SeqCst)),
            name: func.name().into(),
            args,
        };
        self.tools.call(self.host(), &call).unwrap()
    }

    fn call(&self, run: &str, func: Func, args: Value) -> Outcome {
        self.call_in(&self.chat, run, func, args)
    }

    fn decide(&self, id: &str, answer: Answer, scope: Scope) -> Result<Outcome, String> {
        let decided = self.tools.decide(self.host(), id, answer, scope);
        decided.map(|(_, outcome)| outcome)
    }

    fn approve(&self, outcome: Outcome) -> ToolResult {
        let id = pending_id(outcome);
        done(self.decide(&id, Answer::Approve, Scope::ThisCall).unwrap())
    }

    fn audit(&self) -> Vec<(String, String)> {
        let rows = self.store.lock().unwrap().audit_events().unwrap();
        rows.into_iter().map(|r| (r.category, r.action)).collect()
    }

    fn rule(&self, rule: Rule, says_yes: bool) -> Result<(), String> {
        add_rule(self.host(), rule, |_| says_yes)
    }
}

fn pending_id(outcome: Outcome) -> String {
    match outcome {
        Outcome::AwaitingApproval { pending_id } => pending_id,
        other => panic!("expected a question, got {other:?}"),
    }
}

fn done(outcome: Outcome) -> ToolResult {
    match outcome {
        Outcome::Done { result } => result,
        other => panic!("expected a result, got {other:?}"),
    }
}

fn refusal(outcome: Outcome) -> String {
    match outcome {
        Outcome::Denied { message, .. } => message,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

fn is_question(outcome: &Outcome) -> bool {
    matches!(outcome, Outcome::AwaitingApproval { .. })
}

fn at(path: &Path) -> Value {
    json!({ "path": path })
}

fn write(path: &Path, content: &str) -> Value {
    json!({ "path": path, "content": content })
}

fn shell(line: &str) -> Value {
    json!({ "command": line })
}
