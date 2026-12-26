//! Folder grants (FR-FS-01, 02, 10, 11, 13). The folder comes from a native box and widening is
//! confirmed in another: the web view names a level and an expiry, never a path, and cannot answer
//! either box.
use super::engine::{now_ms, Host};
use super::events::{grant_ended, GRANT_ENDED};
use super::exec::is_where_it_was;
use super::messages;
use super::state::Toolbox;
use crate::fs::{Grant, GrantExpiry, GrantLevel, GrantStatus, GrantView, NewGrant};
use crate::policy::{protected_class, ActorType};
use crate::store::{AuditEntry, GrantRow, Store};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateGrant {
    /// Left out: the workspace of `conversation_id`, else the default one.
    pub workspace_id: Option<String>,
    pub level: GrantLevel,
    pub expiry: GrantExpiry,
    /// The chat on screen; an expiry `conversation` ends with it.
    pub conversation_id: Option<String>,
    #[serde(default)]
    pub local_only: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateGrant {
    pub grant_id: String,
    pub level: Option<GrantLevel>,
    pub expiry: Option<GrantExpiry>,
    pub conversation_id: Option<String>,
    pub local_only: Option<bool>,
}

impl Toolbox {
    pub fn grant_list(
        &self,
        host: Host,
        workspace: Option<&str>,
        conversation: Option<&str>,
    ) -> Result<Vec<GrantView>, String> {
        let workspace = workspace_of(host, workspace, conversation)?;
        let now = now_ms();
        let mut grants = self.files.grants().list(now);
        grants.retain(|v| v.grant.workspace_id.as_deref() == Some(&workspace));
        let stored = host.db().workspace_grants(&workspace);
        for row in stored.map_err(|_| messages::STORE_FAILED)? {
            if grants.iter().any(|v| v.grant.id == row.id) {
                continue;
            }
            // Not taken up by this run: revoked, or else over (its time or its chat).
            let status = match row.revoked_at {
                Some(_) => GrantStatus::Revoked,
                None => GrantStatus::Expired,
            };
            if let Some(grant) = from_row(row) {
                grants.push(GrantView { grant, status });
            }
        }
        for view in &mut grants {
            let is_timed_out = view.grant.expires_at.is_some_and(|at| now >= at);
            if view.status != GrantStatus::Revoked && !is_timed_out && !is_usable(&view.grant) {
                view.status = GrantStatus::Moved;
            }
        }
        Ok(grants)
    }

    /// `None` when the user closed the folder box.
    pub fn grant_create(
        &self,
        host: Host,
        wanted: CreateGrant,
        pick: impl FnOnce() -> Result<Option<PathBuf>, String>,
        ask: impl FnOnce(&str) -> bool,
    ) -> Result<Option<Grant>, String> {
        let shown = wanted.conversation_id.as_deref();
        let workspace = workspace_of(host, wanted.workspace_id.as_deref(), shown)?;
        let chat = chat_of(
            host,
            &workspace,
            wanted.expiry,
            wanted.conversation_id.as_deref(),
        )?;
        let Some(chosen) = pick()? else {
            return Ok(None);
        };
        // Refuses a network folder before anything opens it.
        let folder = super::input::real(&chosen.to_string_lossy())?;
        let now = now_ms();
        let new = NewGrant {
            path: &folder,
            level: wanted.level,
            expiry: wanted.expiry,
            conversation_id: chat.as_deref(),
            local_only: wanted.local_only,
        };
        let mut grant = self
            .files
            .grants()
            .plan(new, now)
            .map_err(|e| e.to_string())?;
        grant.workspace_id = Some(workspace);
        let old = self.in_force_over(&grant);
        let is_wider = match &old {
            Some(old) => widens(old, &grant),
            // Past what a grant is by default: read only, gone with its chat.
            None => {
                grant.level != GrantLevel::ReadOnly
                    || grant.expiry_kind != GrantExpiry::Conversation
            }
        };
        // A folder has one grant, so this one ends the old: never in silence for other chats.
        let takes_from_others = old.as_ref().is_some_and(|old| {
            grant.expiry_kind == GrantExpiry::Conversation
                && old.conversation_id != grant.conversation_id
        });
        let picked = Some(chosen.as_path()).filter(|c| !is_same_place(c, &folder));
        if is_wider || takes_from_others || picked.is_some() || is_broad(&folder) {
            confirm(host, old.as_ref(), &grant, picked, ask)?;
        }
        let _only = self.grant_writes();
        if self.in_force_over(&grant) != old {
            return Err(messages::GRANT_CHANGED.into());
        }
        let action = if is_wider { "widen" } else { "create" };
        self.keep(host, old.as_ref(), grant.clone(), action)?;
        Ok(Some(grant))
    }

    pub fn grant_update(
        &self,
        host: Host,
        wanted: UpdateGrant,
        ask: impl FnOnce(&str) -> bool,
    ) -> Result<Grant, String> {
        let now = now_ms();
        let old = self.active(&wanted.grant_id)?;
        let mut grant = old.clone();
        grant.level = wanted.level.unwrap_or(old.level);
        grant.local_only = wanted.local_only.unwrap_or(old.local_only);
        if let Some(expiry) = wanted.expiry {
            let workspace = old.workspace_id.clone().unwrap_or_default();
            let chat = wanted.conversation_id.as_deref();
            let chat = chat.or(old.conversation_id.as_deref());
            grant.conversation_id = chat_of(host, &workspace, expiry, chat)?;
            grant.expiry_kind = expiry;
            grant.expires_at = expiry.ends_at(now);
        }
        let is_wider = widens(&old, &grant);
        if is_wider {
            confirm(host, Some(&old), &grant, None, ask)?;
        }
        let _only = self.grant_writes();
        // It may have been revoked or changed while the question was open.
        if self.active(&grant.id)? != old {
            return Err(messages::GRANT_CHANGED.into());
        }
        let action = if is_wider { "widen" } else { "update" };
        self.keep(host, Some(&old), grant.clone(), action)?;
        Ok(grant)
    }

    /// Asks nothing. It holds from the next check, also for a turn that is running (FR-FS-10).
    pub fn grant_revoke(&self, host: Host, id: &str) -> Result<bool, String> {
        let now = now_ms();
        let _only = self.grant_writes();
        let mut held = self.files.grants().list(now).into_iter();
        let before = held.find(|v| v.grant.id == id).map(|v| v.grant);
        let is_revoked = self.files.grants().revoke(id, now);
        let stored = host.db().revoke_grant_row(id, now);
        let was_there = is_revoked || matches!(stored, Ok(true));
        if was_there {
            self.tell_ended(id);
            let details = change(before.as_ref(), None);
            record(host, "revoke", id, "ok", details)?;
        }
        stored.map_err(|_| messages::REVOKE_NOT_STORED)?;
        Ok(was_there)
    }

    /// At start: what was granted and still holds. A row that no longer passes the rules is left.
    pub fn restore_grants(&self, store: &Store) {
        let rows = store.restorable_grants(now_ms()).unwrap_or_default();
        for grant in rows.into_iter().filter_map(from_row) {
            if is_usable(&grant) {
                self.files.grants().put(grant.clone());
                self.watch(&grant);
            }
        }
    }

    /// The grant of this workspace over the same folder that a new one would end.
    fn in_force_over(&self, grant: &Grant) -> Option<Grant> {
        let mut held = self.files.grants().list(now_ms()).into_iter();
        let found = held.find(|v| {
            v.status == GrantStatus::Active
                && v.grant.path == grant.path
                && v.grant.workspace_id == grant.workspace_id
        });
        found.map(|v| v.grant)
    }

    fn tell_ended(&self, id: &str) {
        if let Some(events) = self.events() {
            events(GRANT_ENDED, grant_ended(id));
        }
    }

    /// Tells the screen when a grant's time is up, unless it was changed meanwhile.
    fn watch(&self, grant: &Grant) {
        let (Some(at), Some(events)) = (grant.expires_at, self.events().cloned()) else {
            return;
        };
        let (grants, id) = (self.files.grants().clone(), grant.id.clone());
        tauri::async_runtime::spawn(async move {
            // simple: one timer per grant; after the machine slept it may speak late, while every
            // check reads the clock itself.
            while now_ms() < at {
                tokio::time::sleep(Duration::from_millis((at - now_ms()).max(1) as u64)).await;
            }
            let is_over = grants.list(now_ms()).iter().any(|v| {
                v.grant.id == id
                    && v.grant.expires_at == Some(at)
                    && v.status == GrantStatus::Expired
            });
            if is_over {
                events(GRANT_ENDED, grant_ended(&id));
            }
        });
    }

    fn active(&self, id: &str) -> Result<Grant, String> {
        let found = self.files.grants().list(now_ms()).into_iter();
        let mut found = found.filter(|v| v.status == GrantStatus::Active);
        let found = found.find(|v| v.grant.id == id);
        Ok(found.ok_or(messages::GRANT_NOT_FOUND)?.grant)
    }

    /// On record and on disk before it opens anything (fail closed).
    fn keep(
        &self,
        host: Host,
        old: Option<&Grant>,
        grant: Grant,
        action: &str,
    ) -> Result<(), String> {
        let row = GrantRow {
            id: grant.id.clone(),
            workspace_id: grant.workspace_id.clone().unwrap_or_default(),
            path: grant.path.to_string_lossy().into_owned(),
            is_dir: grant.is_dir,
            level: grant.level.as_db().into(),
            expiry_kind: grant.expiry_kind.as_db().into(),
            expires_at: grant.expires_at,
            conversation_id: grant.conversation_id.clone(),
            local_only: grant.local_only,
            revoked_at: None,
        };
        record(host, action, &row.path, "ok", change(old, Some(&grant)))?;
        host.db()
            .save_grant(&row, now_ms())
            .map_err(|_| messages::STORE_FAILED)?;
        self.files.grants().put(grant.clone());
        if let Some(replaced) = old.filter(|o| o.id != grant.id) {
            self.tell_ended(&replaced.id);
        }
        self.watch(&grant);
        Ok(())
    }
}

fn is_usable(grant: &Grant) -> bool {
    let is_program = crate::app_folder::holds(&grant.path);
    let is_protected = is_program || protected_class(&grant.path.to_string_lossy()).is_some();
    !is_protected && is_where_it_was(&grant.path)
}

/// A stored row as a grant; `None` for words this version does not know.
fn from_row(row: GrantRow) -> Option<Grant> {
    Some(Grant {
        level: GrantLevel::from_db(&row.level)?,
        expiry_kind: GrantExpiry::from_db(&row.expiry_kind)?,
        id: row.id,
        workspace_id: Some(row.workspace_id),
        path: row.path.into(),
        is_dir: row.is_dir,
        expires_at: row.expires_at,
        conversation_id: row.conversation_id,
        revoked_at: row.revoked_at,
        local_only: row.local_only,
    })
}

/// Whether the folder box's answer is the folder that would be granted, apart from how it is spelt.
fn is_same_place(picked: &Path, real: &Path) -> bool {
    let plain = |path: &Path| {
        let text = crate::fs::plain(path);
        let text = text.trim_end_matches(['\\', '/']);
        match cfg!(windows) {
            true => text.to_lowercase(),
            false => text.to_string(),
        }
    };
    plain(picked) == plain(real)
}

/// A whole drive, the user's own folder or one that holds it: too much to give by a slip.
fn is_broad(folder: &Path) -> bool {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let home = home.and_then(|h| super::input::real(h.to_str()?).ok());
    folder.parent().is_none() || home.is_some_and(|h| h.starts_with(folder))
}

/// What the audit log keeps of a change.
fn change(before: Option<&Grant>, after: Option<&Grant>) -> Value {
    let of = |g: &Grant| {
        json!({
            "level": g.level,
            "expiryKind": g.expiry_kind,
            "expiresAt": g.expires_at,
            "conversationId": g.conversation_id,
            "localOnly": g.local_only,
        })
    };
    let workspace = after.or(before).and_then(|g| g.workspace_id.as_deref());
    json!({ "workspaceId": workspace, "before": before.map(of), "after": after.map(of) })
}

/// Whether `new` lets an agent do more, or longer, or sends content further than `old` did.
fn widens(old: &Grant, new: &Grant) -> bool {
    use GrantExpiry::{Conversation, OneHour, TwentyFourHours, UntilRevoked};
    let is_longer = match (old.expiry_kind, new.expiry_kind) {
        (Conversation, Conversation) => old.conversation_id != new.conversation_id,
        (UntilRevoked, _) => false,
        (OneHour | TwentyFourHours, OneHour | TwentyFourHours) => new.expires_at > old.expires_at,
        _ => true,
    };
    new.level > old.level || (old.local_only && !new.local_only) || is_longer
}

fn confirm(
    host: Host,
    old: Option<&Grant>,
    grant: &Grant,
    picked: Option<&Path>,
    ask: impl FnOnce(&str) -> bool,
) -> Result<(), String> {
    if ask(&messages::grant_warning(grant, old, picked)) {
        return Ok(());
    }
    let details = change(old, Some(grant));
    record(
        host,
        "widen",
        &grant.path.to_string_lossy(),
        "denied",
        details,
    )?;
    Err(messages::GRANT_NOT_CONFIRMED.into())
}

fn workspace_of(
    host: Host,
    wanted: Option<&str>,
    conversation: Option<&str>,
) -> Result<String, String> {
    let store = host.db();
    let of_chat = match (wanted, conversation) {
        (None, Some(chat)) => Some(
            store
                .conversation_workspace(chat)
                .map_err(|_| messages::STORE_FAILED)?
                .ok_or(messages::UNKNOWN_CHAT)?,
        ),
        _ => None,
    };
    let Some(id) = wanted.or(of_chat.as_deref()) else {
        return Ok(store
            .default_workspace()
            .map_err(|_| messages::STORE_FAILED)?);
    };
    let is_there = store
        .workspace_exists(id)
        .map_err(|_| messages::STORE_FAILED)?;
    Ok(is_there
        .then(|| id.to_string())
        .ok_or(messages::UNKNOWN_WORKSPACE)?)
}

/// The chat a `conversation` grant belongs to; other expiries name none.
fn chat_of(
    host: Host,
    workspace: &str,
    expiry: GrantExpiry,
    chat: Option<&str>,
) -> Result<Option<String>, String> {
    if expiry != GrantExpiry::Conversation {
        return Ok(None);
    }
    let chat = chat.ok_or(crate::fs::messages::CONVERSATION_MISSING)?;
    let found = host.db().conversation_workspace(chat);
    if found.map_err(|_| messages::STORE_FAILED)?.as_deref() != Some(workspace) {
        return Err(messages::UNKNOWN_CHAT.into());
    }
    Ok(Some(chat.into()))
}

fn record(
    host: Host,
    action: &str,
    target: &str,
    result: &'static str,
    details: Value,
) -> Result<(), String> {
    let entry = AuditEntry {
        category: "grant_change",
        actor_type: ActorType::User.as_str(),
        actor_ref: None,
        action: action.into(),
        target: Some(crate::fs::plain(Path::new(target))),
        result,
        command_request_id: None,
        device_id: None,
        user_id: None,
        details,
    };
    host.db()
        .append_audit(&entry)
        .map_err(|_| messages::STORE_FAILED)?;
    Ok(())
}
