//! Every command and every file write passes here on its way to the machine: sandbox ready, policy
//! checked again at run time, then the backend. The approval checked earlier is not trusted alone
//! (FR-SBX-08 case 4), and nothing runs without a sandbox unless the user waived it once (FR-SBX-09).
use super::backend::{
    BlockKind, Blocked, CommandSpec, Confinement, Run, SandboxBackend, SandboxStatus, Step,
    WriteError,
};
use super::messages;
use super::profile::Profile;
use super::switch::{DisableRefused, OrgPolicy, SandboxSwitch};
use crate::policy::{
    evaluate_and_record, Action, ActorType, FileOp, PolicyConfig, Request, UserConfirmation,
    Verdict,
};
use crate::proc::Stop;
use crate::store::{AuditEntry, AuditSink, StoreError};
use serde_json::{json, Value};
use std::io;
use std::path::Path;
use uuid::Uuid;

/// The policy and the audit log the run-time re-check uses.
pub struct Gate<'a> {
    pub store: &'a dyn AuditSink,
    pub policy: &'a PolicyConfig,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    Normal,
    /// FR-SBX-09: read files only; no writes, commands or process control.
    ReadOnly {
        reason: String,
        remedy: String,
    },
}

impl Mode {
    /// UC-SBX-020 step 3: what the read-only banner says, with the reason.
    pub fn banner(&self) -> Option<String> {
        match self {
            Self::Normal => None,
            Self::ReadOnly { reason, remedy } => Some(format!(
                "{} — {reason} · {remedy}",
                messages::READ_ONLY_BANNER
            )),
        }
    }
}

/// What a command job starts: a program, or the steps of a test probe.
pub enum Work {
    Command(CommandSpec),
    Probe(Vec<Step>),
}

/// A request the gate already let through, the id of its pending entry, and the user's approval
/// of that entry when the gate asked for one.
pub struct Job {
    pub pending_id: String,
    pub request: Request,
    pub approval: Option<UserConfirmation>,
}

#[derive(Debug)]
pub enum Refusal {
    /// Carries the text for the user (SBX-020-E1).
    ReadOnly(&'static str),
    /// `messages::DENIED_AT_RUN` (SBX-010-E1).
    DeniedAtRun,
    NotApproved,
    NotAFileWrite,
    Disable(DisableRefused),
    Blocked(Blocked),
    Audit(StoreError),
    Io(io::Error),
}

pub struct Launcher<'a> {
    backend: &'a dyn SandboxBackend,
    gate: Gate<'a>,
    profile: Profile,
    switch: SandboxSwitch,
    mode: Mode,
}

impl<'a> Launcher<'a> {
    /// `org` comes from the organisation policy file; there is no default, so a missing policy
    /// cannot quietly let the user turn the sandbox off.
    pub fn new(
        backend: &'a dyn SandboxBackend,
        gate: Gate<'a>,
        profile: Profile,
        org: OrgPolicy,
    ) -> Self {
        let mode = mode_of(backend.status());
        Self {
            backend,
            gate,
            profile,
            switch: SandboxSwitch::new(org),
            mode,
        }
    }

    pub fn mode(&self) -> &Mode {
        &self.mode
    }

    pub fn sandbox_enabled(&self) -> bool {
        self.switch.is_enabled()
    }

    /// FR-SBX-03: waives the sandbox for the pending command `pending_id` only, audited now.
    pub fn disable_once(&mut self, confirm: &str, pending_id: &str) -> Result<(), Refusal> {
        self.switch
            .disable_once(confirm, pending_id)
            .map_err(Refusal::Disable)?;
        let armed = AuditEntry {
            category: "sandbox_disabled",
            action: "disable_once_confirmed".into(),
            command_request_id: Some(pending_id.into()),
            ..user_entry()
        };
        self.record(&armed).inspect_err(|_| {
            self.switch.take(pending_id);
        })
    }

    /// Tests only: production commands come through `proc::Runner`, which holds the stop button.
    #[cfg(test)]
    pub(crate) fn run(&mut self, job: &Job, work: &Work) -> Result<Run, Refusal> {
        self.run_with(job, work, &Stop::new())
    }

    /// Firing `stop` ends the command's whole process tree (FR-EXEC-10, FR-EXEC-16). Only
    /// `proc::Runner` calls this, after the emergency stop, rate limits and approval checks.
    pub(crate) fn run_stoppable(
        &mut self,
        job: &Job,
        command: &CommandSpec,
        stop: &Stop,
    ) -> Result<Run, Refusal> {
        self.run_with(job, &Work::Command(command.clone()), stop)
    }

    fn run_with(&mut self, job: &Job, work: &Work, stop: &Stop) -> Result<Run, Refusal> {
        let confinement = self.switch.take(&job.pending_id);
        self.require_sandbox(messages::RUN_READ_ONLY)?;
        let id = self.recheck(job)?;
        if confinement == Confinement::WaivedOnce {
            self.record(&AuditEntry {
                category: "sandbox_disabled",
                action: "ran_without_sandbox_once".into(),
                ..base_entry(&id, &job.request)
            })?;
        }
        let run = match work {
            Work::Command(command) => {
                self.backend
                    .spawn_stoppable(command, &self.profile, confinement, stop)
            }
            Work::Probe(steps) => self.backend.probe(steps, &self.profile, confinement),
        }
        .map_err(Refusal::Io)?;
        for blocked in &run.blocked {
            self.record(&blocked_entry(&id, &job.request, blocked))?;
        }
        Ok(run)
    }

    /// Lite Code's own file tool, which runs outside the sandbox (FR-SBX-05); the backend opens
    /// and checks the file. Only `proc::Runner` calls this, after its own checks.
    pub(crate) fn write_file(&mut self, job: &Job, text: &str) -> Result<(), Refusal> {
        self.require_sandbox(messages::WRITE_READ_ONLY)?;
        let Action::File(FileOp::Write(path)) = job.request.action() else {
            return Err(Refusal::NotAFileWrite);
        };
        let id = self.recheck(job)?;
        match self
            .backend
            .write_file(Path::new(path), text, &self.profile)
        {
            Ok(()) => Ok(()),
            Err(WriteError::Io(e)) => Err(Refusal::Io(e)),
            Err(WriteError::Blocked(blocked)) => {
                self.record(&blocked_entry(&id, &job.request, &blocked))?;
                Err(Refusal::Blocked(blocked))
            }
        }
    }

    /// UC-SBX-020 step 1: asked again before every run, so a sandbox that breaks mid-session stops
    /// the next command instead of letting it run bare.
    fn require_sandbox(&mut self, refusal: &'static str) -> Result<(), Refusal> {
        self.mode = mode_of(self.backend.status());
        match self.mode {
            Mode::Normal => Ok(()),
            Mode::ReadOnly { .. } => Err(Refusal::ReadOnly(refusal)),
        }
    }

    /// FR-SBX-08 case 4: the policy decides again at run time and the decision is audited.
    /// An approval counts only for the pending entry it was given on (FR-EXEC-03 layer 4).
    fn recheck(&self, job: &Job) -> Result<String, Refusal> {
        let id = Uuid::now_v7().to_string();
        let decision = evaluate_and_record(self.gate.store, &id, &job.request, self.gate.policy)
            .map_err(Refusal::Audit)?;
        let approved = job
            .approval
            .as_ref()
            .is_some_and(|a| a.pending_id() == job.pending_id);
        match decision.verdict {
            Verdict::Allow => Ok(id),
            Verdict::Ask if approved => Ok(id),
            Verdict::Ask => Err(Refusal::NotApproved),
            Verdict::Deny => Err(Refusal::DeniedAtRun),
        }
    }

    fn record(&self, entry: &AuditEntry) -> Result<(), Refusal> {
        self.gate
            .store
            .record_audit(entry)
            .map_err(Refusal::Audit)?;
        Ok(())
    }
}

fn base_entry(id: &str, request: &Request) -> AuditEntry {
    let category = match request.action() {
        Action::Shell(_) => "command",
        Action::File(_) => "file_access",
    };
    AuditEntry {
        category,
        actor_type: request.caller().actor().as_str(),
        actor_ref: request.caller().id().map(str::to_string),
        target: Some(request.action().describe()),
        command_request_id: Some(id.to_string()),
        ..user_entry()
    }
}

/// A row for something the user did in the app.
fn user_entry() -> AuditEntry {
    AuditEntry {
        category: "",
        actor_type: ActorType::User.as_str(),
        actor_ref: None,
        action: String::new(),
        target: None,
        result: "ok",
        command_request_id: None,
        device_id: None,
        user_id: None,
        details: Value::Null,
    }
}

/// UC-SBX-010 step 4: the command, the path or host, and the time (the row's own `ts`).
fn blocked_entry(id: &str, request: &Request, blocked: &Blocked) -> AuditEntry {
    let base = base_entry(id, request);
    AuditEntry {
        category: match blocked.kind {
            BlockKind::ProtectedPath => "protected_path_block",
            _ => base.category,
        },
        action: "sandbox_blocked".into(),
        result: "denied",
        details: json!({ "kind": blocked.kind, "target": blocked.target }),
        ..base
    }
}

fn mode_of(status: SandboxStatus) -> Mode {
    match status {
        SandboxStatus::Available => Mode::Normal,
        SandboxStatus::Unavailable { reason, remedy } => Mode::ReadOnly { reason, remedy },
    }
}
