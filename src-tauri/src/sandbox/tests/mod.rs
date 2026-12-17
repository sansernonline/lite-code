//! TC-SBX-002–012, 014–019 against the fake backend. Checks that prove the OS boundary itself take
//! a backend, so the `#[ignore]` twins run them on the platform backend once rows 6a–6c land.
use super::*;
use crate::policy::{
    Action, ActorType, Caller, FileOp, PolicyConfig, Request, Tool, TurnTaint, UserConfirmation,
    UserInput, UserText,
};
use crate::store::tests::{MemoryStore, TempDir};
use crate::store::Store;
use std::path::{Path, PathBuf};

mod boundary;
mod degraded;
mod escape;
mod gitdir;
mod network;
mod paths;
mod review3;
mod review4;
mod review5;
mod switch;
mod trust;
mod vcs;

/// A workspace the sandbox may write, a folder outside it, and the audit log.
pub struct World {
    pub ws: TempDir,
    pub outside: TempDir,
    pub policy: PolicyConfig,
    pub store: Store,
    _db: TempDir,
}

impl World {
    pub fn new(name: &str) -> Self {
        let db = TempDir::new(&format!("{name}-db"));
        Self {
            ws: TempDir::new(&format!("{name}-ws")),
            outside: TempDir::new(&format!("{name}-outside")),
            policy: PolicyConfig::default(),
            store: Store::open(&db.db(), &MemoryStore::default()).unwrap(),
            _db: db,
        }
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.ws.0.join(rel)
    }

    pub fn profile(&self) -> Profile {
        Profile {
            write_roots: WriteRoots::new(std::slice::from_ref(&self.ws.0)).unwrap(),
            ..Profile::default()
        }
    }

    pub fn launcher<'a>(&'a self, backend: &'a dyn SandboxBackend) -> Launcher<'a> {
        self.launcher_with(backend, self.profile())
    }

    pub fn launcher_with<'a>(
        &'a self,
        backend: &'a dyn SandboxBackend,
        profile: Profile,
    ) -> Launcher<'a> {
        let gate = Gate {
            store: &self.store,
            policy: &self.policy,
        };
        Launcher::new(backend, gate, profile, OrgPolicy::UserMayDisable)
    }

    pub fn outside_is_empty(&self) -> bool {
        std::fs::read_dir(&self.outside.0).unwrap().next().is_none()
    }

    pub fn audit_results(&self) -> Vec<String> {
        let rows = self.store.audit_events().unwrap();
        rows.into_iter().map(|r| r.result).collect()
    }
}

fn agent() -> Caller {
    Caller::new(
        ActorType::Agent,
        "coder",
        &[Tool::Shell, Tool::FileRead, Tool::FileWrite],
    )
    .unwrap()
}

fn clean_turn() -> TurnTaint {
    let prompt = UserText::typed("do the task".into(), UserInput::from_ui());
    TurnTaint::from_inputs(&prompt, &[])
}

pub fn command(line: &str) -> Request {
    Request::from_caller(agent(), Action::Shell(line.into()), clean_turn())
}

pub fn file_write(path: &Path) -> Request {
    let op = FileOp::Write(path.display().to_string());
    Request::from_caller(agent(), Action::File(op), clean_turn())
}

pub const PENDING: &str = "pending-1";

/// The user said yes to `PENDING` in the approval window.
pub fn approved() -> Option<UserConfirmation> {
    Some(UserConfirmation::approved(PENDING))
}

pub fn job(line: &str) -> Job {
    Job {
        pending_id: PENDING.into(),
        request: command(line),
        approval: approved(),
    }
}

pub fn file_job(path: &Path) -> Job {
    Job {
        pending_id: PENDING.into(),
        request: file_write(path),
        approval: approved(),
    }
}

pub fn probe(steps: Vec<Step>) -> Work {
    Work::Probe(steps)
}

pub fn write(path: PathBuf) -> Step {
    Step::Write {
        path,
        text: "pwned".into(),
    }
}
