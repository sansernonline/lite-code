//! Folder and file grants (FR-FS-01, 02, 10, 11 · DATA-DICTIONARY 4.6.1 `grants`). Held in memory
//! behind one shared handle: every check reads the current list, so a revoke or an expiry applies
//! to the very next access of a running turn.
use super::messages;
use crate::policy::protected_class;
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use uuid::Uuid;

const HOUR_MS: i64 = 60 * 60 * 1000;

/// `grant_level`: read only · read and write, ask first · read and write, no question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantLevel {
    ReadOnly,
    RwAsk,
    RwNoask,
}

/// `grant_expiry` (FR-FS-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantExpiry {
    Conversation,
    #[serde(rename(deserialize = "1h"))]
    OneHour,
    #[serde(rename(deserialize = "24h"))]
    TwentyFourHours,
    UntilRevoked,
}

/// The words of the `grants` table, which are not the API's.
impl GrantLevel {
    const DB: [(Self, &'static str); 3] = [
        (Self::ReadOnly, "read_only"),
        (Self::RwAsk, "read_write_ask"),
        (Self::RwNoask, "read_write_noask"),
    ];

    pub(crate) fn as_db(self) -> &'static str {
        Self::DB[self as usize].1
    }

    pub(crate) fn from_db(text: &str) -> Option<Self> {
        Self::DB.iter().find(|(_, db)| *db == text).map(|(v, _)| *v)
    }
}

impl GrantExpiry {
    const DB: [(Self, &'static str); 4] = [
        (Self::Conversation, "conversation"),
        (Self::OneHour, "one_hour"),
        (Self::TwentyFourHours, "twenty_four_hours"),
        (Self::UntilRevoked, "until_revoked"),
    ];

    pub(crate) fn as_db(self) -> &'static str {
        Self::DB[self as usize].1
    }

    pub(crate) fn from_db(text: &str) -> Option<Self> {
        Self::DB.iter().find(|(_, db)| *db == text).map(|(v, _)| *v)
    }

    pub(crate) fn ends_at(self, now: i64) -> Option<i64> {
        match self {
            Self::OneHour => Some(now + HOUR_MS),
            Self::TwentyFourHours => Some(now + 24 * HOUR_MS),
            Self::Conversation | Self::UntilRevoked => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantStatus {
    Active,
    Expired,
    Revoked,
    /// The folder is no longer where it was granted, or may no longer be granted.
    Moved,
}

pub struct NewGrant<'a> {
    pub path: &'a Path,
    pub level: GrantLevel,
    pub expiry: GrantExpiry,
    pub conversation_id: Option<&'a str>,
    /// FR-FS-13: content under this path goes to on-device models only.
    pub local_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub id: String,
    /// The workspace whose chats it serves; `None` serves every chat.
    pub workspace_id: Option<String>,
    /// Canonical: symlinks resolved, so a check compares real paths only.
    #[serde(serialize_with = "as_plain")]
    pub path: PathBuf,
    pub is_dir: bool,
    pub level: GrantLevel,
    pub expiry_kind: GrantExpiry,
    pub expires_at: Option<i64>,
    pub conversation_id: Option<String>,
    pub revoked_at: Option<i64>,
    pub local_only: bool,
}

/// Without the `\\?\` spelling canonical paths carry on Windows: what a person reads. A volume
/// without a drive letter keeps it, meaning nothing without it.
pub fn plain(path: &Path) -> String {
    let text = path.to_string_lossy();
    let short = text.strip_prefix(r"\\?\");
    match short.filter(|p| p.as_bytes().get(1) == Some(&b':')) {
        Some(short) => short.to_string(),
        None => text.into_owned(),
    }
}

fn as_plain<S: serde::Serializer>(path: &Path, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(&plain(path))
}

/// One row of the grants screen (FR-FS-11): the grant and what it is worth right now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GrantView {
    #[serde(flatten)]
    pub grant: Grant,
    pub status: GrantStatus,
}

impl Grant {
    pub fn status(&self, now: i64) -> GrantStatus {
        if self.revoked_at.is_some() {
            GrantStatus::Revoked
        } else if self.expires_at.is_some_and(|at| now >= at) {
            GrantStatus::Expired
        } else {
            GrantStatus::Active
        }
    }

    fn covers(&self, real: &Path) -> bool {
        if self.is_dir {
            real.starts_with(&self.path)
        } else {
            real == self.path
        }
    }

    fn is_of(&self, workspace: Option<&str>) -> bool {
        self.workspace_id.is_none() || self.workspace_id.as_deref() == workspace
    }

    fn serves(&self, conversation: Option<&str>) -> bool {
        self.expiry_kind != GrantExpiry::Conversation
            || self.conversation_id.as_deref() == conversation
    }
}

#[derive(Debug, Clone, Default)]
pub struct Grants(Arc<RwLock<Vec<Grant>>>);

/// The real path a folder grant or a path rule may name: there, and not protected.
pub(crate) fn grantable(path: &Path) -> Result<PathBuf, String> {
    let real = std::fs::canonicalize(path)
        .map_err(|_| messages::path_not_found(&path.to_string_lossy()))?;
    let is_program = crate::app_folder::holds(&real);
    if is_program || protected_class(&real.to_string_lossy()).is_some() {
        return Err(messages::PROTECTED_GRANT.into());
    }
    Ok(real)
}

impl Grants {
    pub fn create(&self, new: NewGrant, now: i64) -> io::Result<String> {
        let grant = self.plan(new, now)?;
        let id = grant.id.clone();
        self.put(grant);
        Ok(id)
    }

    /// The grant `create` would add, checked but not yet in force.
    pub(crate) fn plan(&self, new: NewGrant, now: i64) -> io::Result<Grant> {
        let path = grantable(new.path).map_err(invalid)?;
        let is_conversation = new.expiry == GrantExpiry::Conversation;
        if is_conversation && new.conversation_id.is_none() {
            return Err(invalid(messages::CONVERSATION_MISSING.into()));
        }
        Ok(Grant {
            id: Uuid::now_v7().to_string(),
            workspace_id: None,
            is_dir: path.is_dir(),
            path,
            level: new.level,
            expiry_kind: new.expiry,
            expires_at: new.expiry.ends_at(now),
            conversation_id: new.conversation_id.map(str::to_string),
            revoked_at: None,
            local_only: new.local_only,
        })
    }

    /// Adds or replaces by id. A workspace has one grant in force per folder, as its table has.
    pub(crate) fn put(&self, grant: Grant) {
        let mut grants = self.write();
        grants.retain(|g| g.id != grant.id);
        if grant.workspace_id.is_some() {
            grants.retain(|g| {
                g.workspace_id != grant.workspace_id
                    || g.path != grant.path
                    || g.revoked_at.is_some()
            });
        }
        grants.push(grant);
    }

    /// The data they were given over has been replaced.
    pub(crate) fn clear(&self) {
        self.write().clear();
    }

    /// FR-FS-10: takes effect on the next check, including turns already running.
    pub fn revoke(&self, id: &str, now: i64) -> bool {
        let mut grants = self.write();
        let found = grants
            .iter_mut()
            .find(|g| g.id == id && g.revoked_at.is_none());
        found.map(|g| g.revoked_at = Some(now)).is_some()
    }

    /// Ends every grant tied to the conversation (expiry `conversation`).
    pub fn end_conversation(&self, conversation_id: &str, now: i64) {
        let mut grants = self.write();
        let tied = grants
            .iter_mut()
            .filter(|g| g.conversation_id.as_deref() == Some(conversation_id));
        tied.for_each(|g| g.expires_at = Some(g.expires_at.unwrap_or(now).min(now)));
    }

    pub fn list(&self, now: i64) -> Vec<GrantView> {
        let grants = self.0.read().unwrap_or_else(|e| e.into_inner());
        grants
            .iter()
            .map(|g| GrantView {
                grant: g.clone(),
                status: g.status(now),
            })
            .collect()
    }

    /// The active grant closest to `real` (the deepest path wins, so a narrower grant can lower
    /// what a folder grant allows).
    pub(super) fn find(
        &self,
        real: &Path,
        conversation: Option<&str>,
        workspace: Option<&str>,
        now: i64,
    ) -> Option<Grant> {
        let grants = self.0.read().unwrap_or_else(|e| e.into_inner());
        grants
            .iter()
            .filter(|g| g.status(now) == GrantStatus::Active && g.serves(conversation))
            .filter(|g| g.is_of(workspace))
            .filter(|g| g.covers(real))
            .max_by_key(|g| g.path.components().count())
            .cloned()
    }

    /// FR-FS-13: any active grant over `real` that says local-only keeps it local, so a deeper
    /// grant without the tick cannot open a cloud route under a local-only folder.
    pub(super) fn is_local_only(&self, real: &Path, conversation: Option<&str>, now: i64) -> bool {
        let grants = self.0.read().unwrap_or_else(|e| e.into_inner());
        grants.iter().any(|g| {
            g.local_only
                && g.status(now) == GrantStatus::Active
                && g.serves(conversation)
                && g.covers(real)
        })
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, Vec<Grant>> {
        self.0.write().unwrap_or_else(|e| e.into_inner())
    }
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
