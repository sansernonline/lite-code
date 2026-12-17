//! The one door for agent file access (FR-FS-01, 03, 05, 07). Order: real path → secret file →
//! protected path (writes) → active grant → level. Every attempt, allowed or not, writes one
//! `file_access` audit row before anything is read or written (fail closed on audit errors).
use super::checkpoint::{Checkpoint, Restored};
use super::diff::line_diff;
use super::grants::{GrantLevel, Grants, NewGrant};
use super::local_only::{DataRoute, ModelMode};
use super::mask::{mask, mask_for_cloud, Masked};
use super::{messages, secrets};
use crate::policy::{protected_class, Caller};
use crate::store::{self, AuditEntry, Store};
use serde::Serialize;
use serde_json::json;
use std::io::{self, BufRead, BufReader};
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub path: PathBuf,
    pub line_no: usize,
    pub line: String,
}

/// Stops a broad needle from filling memory; `is_truncated` tells the caller more were left out.
pub const MAX_SEARCH_HITS: usize = 1_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub hits: Vec<SearchHit>,
    pub is_truncated: bool,
}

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

    /// Raw bytes stay inside this module tree; content for a model goes through `send_to_model`.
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
        if route == DataRoute::Cloud {
            self.cloud_allowed(s, path)?;
        }
        let text = String::from_utf8_lossy(&self.read(s, path)?).into_owned();
        match route {
            DataRoute::OnDevice => Ok(Masked {
                text,
                counts: Default::default(),
            }),
            DataRoute::Cloud => mask_for_cloud(&text, mask).map_err(FsError::Denied),
        }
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

    fn cloud_allowed(&self, s: &Session, path: &Path) -> Result<(), FsError> {
        if s.mode == ModelMode::LocalOnly {
            return Err(FsError::Denied(messages::LOCAL_ONLY_MODE.into()));
        }
        let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if self.grants.is_local_only(&real, s.conversation, s.now) {
            return Err(FsError::Denied(messages::local_only_path(
                &path.to_string_lossy(),
            )));
        }
        Ok(())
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

    /// Lines containing `needle` under a granted folder, at most `MAX_SEARCH_HITS`. Secret files
    /// and symlinks are skipped, so no secret text and no path outside the grant reaches the
    /// result. Cloud-bound hits pass the same gate as `send_to_model`: local-only files drop out,
    /// and the whole file is masked before its lines are matched (a PEM body needs its header).
    pub fn search(
        &self,
        s: &Session,
        dir: &Path,
        needle: &str,
        route: DataRoute,
    ) -> Result<SearchResult, FsError> {
        if needle.is_empty() {
            return Err(FsError::Denied(messages::EMPTY_SEARCH.into()));
        }
        allowed(self.check(s, FileOpKind::List, dir)?)?;
        let is_cloud = route == DataRoute::Cloud;
        if is_cloud {
            self.cloud_allowed(s, dir)?;
        }
        let mut files = Vec::new();
        files_in(dir, &mut files);
        let mut hits = Vec::new();
        for path in files {
            let room = MAX_SEARCH_HITS + 1 - hits.len();
            if room == 0 {
                break;
            }
            // The raw scan reads line by line and filters out most files before any masking.
            let raw = search_file(&path, needle, room);
            if !is_cloud || raw.is_empty() {
                hits.extend(raw);
            } else if self.cloud_allowed(s, &path).is_ok() {
                hits.extend(search_masked(&path, needle, room)?);
            }
        }
        let is_truncated = hits.len() > MAX_SEARCH_HITS;
        hits.truncate(MAX_SEARCH_HITS);
        Ok(SearchResult { hits, is_truncated })
    }

    /// TC-FS-005 step 2: a shell command naming a secret file is refused and recorded. `None`
    /// means this layer has no objection; the command policy still decides.
    pub fn check_command(
        &self,
        s: &Session,
        command: &str,
        cwd: &Path,
    ) -> Result<Option<String>, FsError> {
        let Some(arg) = secrets::command_reads_secret(command, cwd) else {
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
        if op.changes_files() && protected_class(&real.to_string_lossy()).is_some() {
            return (Access::Deny(messages::protected_write(&shown)), None);
        }
        let Some(grant) = self.grants.find(&real, s.conversation, s.now) else {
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

fn allowed(access: Access) -> Result<(), FsError> {
    match access {
        Access::Allow => Ok(()),
        Access::Ask => Err(FsError::NeedsApproval),
        Access::Deny(reason) => Err(FsError::Denied(reason)),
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
        target: Some(target.into()),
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
        target: Some(target.into()),
        result: if verdict == "deny" { "denied" } else { "ok" },
        command_request_id: None,
        device_id: None,
        user_id: None,
        details: json!({ "verdict": verdict, "reason": reason, "grantId": grant_id, "conversationId": s.conversation }),
    };
    s.store.append_audit(&entry).map_err(FsError::Audit)
}

fn files_in(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_symlink() || secrets::is_secret(&path) {
            continue;
        }
        if meta.is_dir() {
            files_in(&path, files);
        } else {
            files.push(path);
        }
    }
}

/// Line by line, so a large file never sits in memory whole.
fn search_file(path: &Path, needle: &str, room: usize) -> Vec<SearchHit> {
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let lines = BufReader::new(file).lines().map_while(Result::ok);
    hits_in(path, lines, needle, room)
}

fn search_masked(path: &Path, needle: &str, room: usize) -> Result<Vec<SearchHit>, FsError> {
    let Ok(bytes) = std::fs::read(path) else {
        return Ok(Vec::new());
    };
    let masked = mask_for_cloud(&String::from_utf8_lossy(&bytes), mask).map_err(FsError::Denied)?;
    let lines = masked.text.lines().map(str::to_string);
    Ok(hits_in(path, lines, needle, room))
}

fn hits_in(
    path: &Path,
    lines: impl Iterator<Item = String>,
    needle: &str,
    room: usize,
) -> Vec<SearchHit> {
    lines
        .enumerate()
        .filter(|(_, l)| l.contains(needle))
        .take(room)
        .map(|(i, line)| SearchHit {
            path: path.to_path_buf(),
            line_no: i + 1,
            line,
        })
        .collect()
}
