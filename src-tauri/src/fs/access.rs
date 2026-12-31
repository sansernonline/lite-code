//! The one door for agent file access (FR-FS-01, 03, 05, 07). Order: real path → secret file →
//! protected path (writes) → active grant → level. Every attempt, allowed or not, writes one
//! `file_access` audit row before anything is read or written (fail closed on audit errors).
use super::checkpoint::{Checkpoint, Restored};
use super::diff::line_diff;
use super::grants::{GrantLevel, Grants, NewGrant};
use super::local_only::{DataRoute, ModelMode};
use super::mask::{mask, mask_for_cloud, Masked};
use super::{messages, secrets};
use crate::policy::{messages::TOO_MANY_COMMANDS, protected_class, Caller, MAX_PROGRAM_CHARS};
use crate::store::{self, AuditEntry, Store};
use serde::Serialize;
use serde_json::json;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileOpKind {
    Read,
    Write,
    Delete,
    List,
}

impl FileOpKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Delete => "delete",
            Self::List => "list",
        }
    }

    fn changes_files(self) -> bool {
        matches!(self, Self::Write | Self::Delete)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "verdict", content = "reason", rename_all = "snake_case")]
pub enum Access {
    Allow,
    /// FR-FS-05: show the diff and wait for the user (row 8 part b).
    Ask,
    Deny(String),
}

#[derive(Debug)]
pub enum FsError {
    Denied(String),
    NeedsApproval,
    /// TC-FS-027: the write itself failed; the old file is untouched.
    WriteFailed(String),
    Io(io::Error),
    Audit(store::StoreError),
}

/// Who is asking, in which conversation, and when — one per tool call.
pub struct Session<'a> {
    pub store: &'a Store,
    pub caller: &'a Caller,
    pub conversation: Option<&'a str>,
    pub now: i64,
    /// This round's checkpoint: every write saves the file here first (FR-FS-06).
    pub checkpoint: &'a Checkpoint,
    pub mode: ModelMode,
}

/// FR-FS-05: a write waiting for the user, with the diff they read before deciding.
#[derive(Debug)]
pub struct PendingWrite {
    path: PathBuf,
    pub diff: String,
    bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Approve,
    Deny,
}

/// One file sent to a model is read up to here.
pub(crate) const MAX_LOAD_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Default)]
pub struct FileAccess {
    grants: Grants,
}

impl FileAccess {
    pub fn new(grants: Grants) -> Self {
        Self { grants }
    }

    pub fn grants(&self) -> &Grants {
        &self.grants
    }

    pub fn check(&self, s: &Session, op: FileOpKind, path: &Path) -> Result<Access, FsError> {
        let (access, grant_id) = self.decide(s, op, path);
        record(s, op.as_str(), &path.to_string_lossy(), &access, grant_id)?;
        Ok(access)
    }

    /// Raw bytes, for tests; content for a model goes through `send_to_model`.
    #[cfg(test)]
    pub(super) fn read(&self, s: &Session, path: &Path) -> Result<Vec<u8>, FsError> {
        allowed(self.check(s, FileOpKind::Read, path)?)?;
        std::fs::read(path).map_err(FsError::Io)
    }

    /// Writes only when the grant needs no question; otherwise the caller goes through approval.
    pub fn write(&self, s: &Session, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
        allowed(self.check(s, FileOpKind::Write, path)?)?;
        write_saved(s, path, bytes)
    }

    /// Any write the grant does not refuse becomes a pending write with its diff.
    pub fn propose_write(
        &self,
        s: &Session,
        path: &Path,
        bytes: Vec<u8>,
    ) -> Result<PendingWrite, FsError> {
        if let Access::Deny(reason) = self.check(s, FileOpKind::Write, path)? {
            return Err(FsError::Denied(reason));
        }
        let old = std::fs::read(path).unwrap_or_default();
        let diff = line_diff(
            &String::from_utf8_lossy(&old),
            &String::from_utf8_lossy(&bytes),
        );
        Ok(PendingWrite {
            path: path.to_path_buf(),
            diff,
            bytes,
        })
    }

    /// Approve re-checks the grant (it may have been revoked while the user read the diff).
    pub fn decide_write(
        &self,
        s: &Session,
        pending: PendingWrite,
        decision: Decision,
    ) -> Result<(), FsError> {
        let target = pending.path.to_string_lossy();
        if decision == Decision::Deny {
            let rejected = Access::Deny(messages::WRITE_REJECTED.into());
            record(s, "write_rejected", &target, &rejected, None)?;
            return Err(FsError::Denied(messages::WRITE_REJECTED.into()));
        }
        match self.check(s, FileOpKind::Write, &pending.path)? {
            Access::Deny(reason) => Err(FsError::Denied(reason)),
            Access::Allow | Access::Ask => write_saved(s, &pending.path, &pending.bytes),
        }
    }

    /// FR-FS-06: puts back every file this round changed, in one action.
    pub fn rollback(&self, s: &Session) -> Result<Restored, FsError> {
        let files = s.checkpoint.files().len();
        record(
            s,
            "rollback",
            &format!("{files} files"),
            &Access::Allow,
            None,
        )?;
        let restored = s.checkpoint.rollback().map_err(FsError::Io)?;
        for path in &restored.skipped {
            let shown = path.to_string_lossy();
            let refused = Access::Deny(messages::rollback_skipped(&shown));
            record(s, "rollback_skipped", &shown, &refused, None)?;
        }
        Ok(restored)
    }

    /// File content for a model (FR-FS-04, 08, 13). Cloud routes get masked text; a local-only
    /// workspace or grant sends nothing to the cloud.
    pub fn send_to_model(
        &self,
        s: &Session,
        path: &Path,
        route: DataRoute,
    ) -> Result<Masked, FsError> {
        self.check_send(s, path, route)?;
        load_for(path, route)
    }

    /// The part of `send_to_model` that needs the store; `load_for` follows it.
    pub(crate) fn check_send(
        &self,
        s: &Session,
        path: &Path,
        route: DataRoute,
    ) -> Result<(), FsError> {
        if route == DataRoute::Cloud {
            self.cloud_allowed(s, path)?;
        }
        allowed(self.check(s, FileOpKind::Read, path)?)
    }

    /// Audited as `grant_change`; a grant whose audit row fails is taken back (fail closed).
    pub fn add_grant(&self, s: &Session, new: NewGrant) -> Result<String, FsError> {
        let target = new.path.to_string_lossy().into_owned();
        let made = self.grants.create(new, s.now);
        let error = made.as_ref().err().map(|e| e.to_string());
        if let Err(e) = record_grant(s, "create", &target, error.as_deref()) {
            made.iter().for_each(|id| _ = self.grants.revoke(id, s.now));
            return Err(e);
        }
        made.map_err(|e| FsError::Denied(e.to_string()))
    }

    /// Revoke first: a failed audit row must not leave the grant open.
    pub fn revoke_grant(&self, s: &Session, id: &str) -> Result<bool, FsError> {
        let revoked = self.grants.revoke(id, s.now);
        record_grant(s, "revoke", id, None)?;
        Ok(revoked)
    }

    pub(crate) fn cloud_allowed(&self, s: &Session, path: &Path) -> Result<(), FsError> {
        if s.mode == ModelMode::LocalOnly {
            return Err(FsError::Denied(messages::LOCAL_ONLY_MODE.into()));
        }
        if self.is_kept_local(path, s.conversation, s.now) {
            return Err(FsError::Denied(messages::local_only_path(
                &path.to_string_lossy(),
            )));
        }
        Ok(())
    }

    /// `is_kept_local` for content already copied out of the file (FR-CTX-09). `real` was resolved
    /// then: it is only compared, as asking the disk about a stored path could call another machine.
    pub(crate) fn keeps_local(&self, real: &Path, conversation: Option<&str>, now: i64) -> bool {
        self.grants.is_local_only(real, conversation, now)
    }

    /// FR-FS-13: `path` is under a grant that says local-only.
    pub(super) fn is_kept_local(&self, path: &Path, conversation: Option<&str>, now: i64) -> bool {
        let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.grants.is_local_only(&real, conversation, now)
    }

    /// Entries of a granted folder; secret files are left out, not just refused (TC-FS-006).
    pub fn list(&self, s: &Session, dir: &Path) -> Result<Vec<PathBuf>, FsError> {
        allowed(self.check(s, FileOpKind::List, dir)?)?;
        let entries = std::fs::read_dir(dir).map_err(FsError::Io)?;
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| !secrets::is_secret(p))
            .collect();
        paths.sort();
        Ok(paths)
    }

    /// TC-FS-005 step 2: a shell command naming a secret file is refused and recorded. `None`
    /// means this layer has no objection; the command policy still decides.
    pub fn check_command(
        &self,
        s: &Session,
        command: &str,
        cwd: &Path,
    ) -> Result<Option<String>, FsError> {
        let found = secrets::command_reads_secret(command, cwd);
        self.refuse_secret(s, command, found)
    }

    /// The part of [`Self::check_command`] that needs the database. The lookups on disk can be
    /// done first, without holding its lock.
    pub fn refuse_secret(
        &self,
        s: &Session,
        command: &str,
        found: Option<String>,
    ) -> Result<Option<String>, FsError> {
        // Too long to have been looked through.
        if command.chars().count() > MAX_PROGRAM_CHARS {
            return Ok(Some(TOO_MANY_COMMANDS.into()));
        }
        let Some(arg) = found else {
            return Ok(None);
        };
        let reason = messages::secret_file(&arg);
        let access = Access::Deny(reason.clone());
        record(s, "shell_read", command, &access, None)?;
        Ok(Some(reason))
    }

    fn decide(&self, s: &Session, op: FileOpKind, path: &Path) -> (Access, Option<String>) {
        let shown = path.to_string_lossy();
        let Some(real) = real_path(path, op) else {
            return (Access::Deny(messages::path_not_found(&shown)), None);
        };
        if secrets::is_secret(path) || secrets::is_secret(&real) {
            return (Access::Deny(messages::secret_file(&shown)), None);
        }
        let is_protected =
            protected_class(&real.to_string_lossy()).is_some() || crate::app_folder::holds(&real);
        if op.changes_files() && is_protected {
            return (Access::Deny(messages::protected_write(&shown)), None);
        }
        let chat = s.conversation;
        let workspace = chat.and_then(|c| s.store.conversation_workspace(c).ok().flatten());
        let Some(grant) = self.grants.find(&real, chat, workspace.as_deref(), s.now) else {
            return (Access::Deny(messages::no_grant(&shown)), None);
        };
        let access = match (op.changes_files(), grant.level) {
            (false, _) | (true, GrantLevel::RwNoask) => Access::Allow,
            (true, GrantLevel::RwAsk) => Access::Ask,
            (true, GrantLevel::ReadOnly) => Access::Deny(messages::read_only(&shown)),
        };
        (access, Some(grant.id))
    }
}

pub(super) fn allowed(access: Access) -> Result<(), FsError> {
    match access {
        Access::Allow => Ok(()),
        Access::Ask => Err(FsError::NeedsApproval),
        Access::Deny(reason) => Err(FsError::Denied(reason)),
    }
}

/// The content of a file already checked, never more than `MAX_LOAD_BYTES` of it.
pub(crate) fn load_for(path: &Path, route: DataRoute) -> Result<Masked, FsError> {
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(FsError::Io)?;
    file.take(MAX_LOAD_BYTES)
        .read_to_end(&mut bytes)
        .map_err(FsError::Io)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    match route {
        DataRoute::OnDevice => Ok(Masked {
            text,
            counts: Default::default(),
        }),
        DataRoute::Cloud => mask_for_cloud(&text, mask).map_err(FsError::Denied),
    }
}

/// The real path to compare with grants: a new file's real folder plus its name.
fn real_path(path: &Path, op: FileOpKind) -> Option<PathBuf> {
    let real = std::fs::canonicalize(path);
    if real.is_ok() || !op.changes_files() {
        return real.ok();
    }
    let parent = std::fs::canonicalize(path.parent()?).ok()?;
    Some(parent.join(path.file_name()?))
}

fn write_saved(s: &Session, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
    s.checkpoint.save(path).map_err(FsError::Denied)?;
    crate::proc::write_whole(path, bytes).map_err(|e| {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        FsError::WriteFailed(messages::write_failed(&name, &e))
    })
}

fn record_grant(
    s: &Session,
    action: &str,
    target: &str,
    error: Option<&str>,
) -> Result<i64, FsError> {
    let entry = AuditEntry {
        category: "grant_change",
        actor_type: s.caller.actor().as_str(),
        actor_ref: s.caller.id().map(str::to_string),
        action: action.into(),
        target: Some(crate::fs::plain(Path::new(target))),
        result: if error.is_some() { "denied" } else { "ok" },
        command_request_id: None,
        device_id: None,
        user_id: None,
        details: json!({ "reason": error, "conversationId": s.conversation }),
    };
    s.store.append_audit(&entry).map_err(FsError::Audit)
}

fn record(
    s: &Session,
    action: &str,
    target: &str,
    access: &Access,
    grant_id: Option<String>,
) -> Result<i64, FsError> {
    let (verdict, reason) = match access {
        Access::Allow => ("allow", None),
        Access::Ask => ("ask", None),
        Access::Deny(r) => ("deny", Some(r.as_str())),
    };
    let entry = AuditEntry {
        category: "file_access",
        actor_type: s.caller.actor().as_str(),
        actor_ref: s.caller.id().map(str::to_string),
        action: action.into(),
        target: Some(crate::fs::plain(Path::new(target))),
        result: if verdict == "deny" { "denied" } else { "ok" },
        command_request_id: None,
        device_id: None,
        user_id: None,
        details: json!({ "verdict": verdict, "reason": reason, "grantId": grant_id, "conversationId": s.conversation }),
    };
    s.store.append_audit(&entry).map_err(FsError::Audit)
}
