//! Folder grants on disk (DATA-DICTIONARY 4.6.1) and what a chat's history says about it.
use super::{Result, Store};
use rusqlite::{params, OptionalExtension};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantRow {
    pub id: String,
    pub workspace_id: String,
    pub path: String,
    pub is_dir: bool,
    pub level: String,
    pub expiry_kind: String,
    pub expires_at: Option<i64>,
    pub conversation_id: Option<String>,
    pub local_only: bool,
    pub revoked_at: Option<i64>,
}

const COLUMNS: &str = "id, workspace_id, path, is_dir, level, expiry_kind, expires_at, \
    conversation_id, local_only, revoked_at";
// simple: the grants screen shows the newest; paging when someone has more.
const MAX_LISTED: u32 = 200;

fn read(r: &rusqlite::Row) -> rusqlite::Result<GrantRow> {
    Ok(GrantRow {
        id: r.get(0)?,
        workspace_id: r.get(1)?,
        path: r.get(2)?,
        is_dir: r.get(3)?,
        level: r.get(4)?,
        expiry_kind: r.get(5)?,
        expires_at: r.get(6)?,
        conversation_id: r.get(7)?,
        local_only: r.get(8)?,
        revoked_at: r.get(9)?,
    })
}

impl Store {
    pub fn workspace_exists(&self, id: &str) -> Result<bool> {
        let sql = "SELECT 1 FROM workspaces WHERE id = ?1";
        let found = self.conn.query_row(sql, [id], |_| Ok(()));
        Ok(found.optional()?.is_some())
    }

    pub fn conversation_workspace(&self, conversation_id: &str) -> Result<Option<String>> {
        let sql = "SELECT workspace_id FROM conversations WHERE id = ?1";
        let found = self.conn.query_row(sql, [conversation_id], |r| r.get(0));
        Ok(found.optional()?)
    }

    /// One unrevoked grant per folder of a workspace: an older one for it ends here.
    pub fn save_grant(&self, grant: &GrantRow, now: i64) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE grants SET revoked_at = ?4, updated_at = ?4 \
             WHERE workspace_id = ?1 AND path = ?2 AND id <> ?3 AND revoked_at IS NULL",
            params![grant.workspace_id, grant.path, grant.id, now],
        )?;
        tx.execute(
            "INSERT INTO grants (id, workspace_id, path, is_dir, level, expiry_kind, expires_at, \
             conversation_id, local_only, confirm_writes, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11) \
             ON CONFLICT (id) DO UPDATE SET level = ?5, expiry_kind = ?6, expires_at = ?7, \
             conversation_id = ?8, local_only = ?9, confirm_writes = ?10, updated_at = ?11, \
             revision = revision + 1",
            params![
                grant.id,
                grant.workspace_id,
                grant.path,
                grant.is_dir,
                grant.level,
                grant.expiry_kind,
                grant.expires_at,
                grant.conversation_id,
                grant.local_only,
                grant.level != "read_write_noask",
                now
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Whether a grant in force was there to end.
    pub fn revoke_grant_row(&self, id: &str, now: i64) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE grants SET revoked_at = ?2, updated_at = ?2 WHERE id = ?1 AND revoked_at IS NULL",
            params![id, now],
        )?;
        Ok(changed > 0)
    }

    /// What a new start of the app takes up again: not revoked, not expired, not tied to a chat.
    pub fn restorable_grants(&self, now: i64) -> Result<Vec<GrantRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM grants WHERE revoked_at IS NULL \
             AND expiry_kind <> 'conversation' AND (expires_at IS NULL OR expires_at > ?1)"
        ))?;
        let rows = stmt.query_map([now], read)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every grant the workspace has had, in force or not (FR-FS-11).
    pub fn workspace_grants(&self, workspace_id: &str) -> Result<Vec<GrantRow>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM grants WHERE workspace_id = ?1 \
             ORDER BY created_at DESC, rowid DESC LIMIT ?2"
        ))?;
        let rows = stmt.query_map(params![workspace_id, MAX_LISTED], read)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn mark_outside_content(&self, conversation_id: &str) -> Result<()> {
        let sql = "UPDATE conversations SET has_outside_content = 1 WHERE id = ?1";
        self.conn.execute(sql, [conversation_id])?;
        Ok(())
    }

    /// Whether the chat is marked, or holds anything that is neither the user's nor the model's words.
    pub fn has_outside_content(&self, conversation_id: &str) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM conversations WHERE id = ?1 AND has_outside_content = 1) \
                   OR EXISTS (SELECT 1 FROM messages WHERE conversation_id = ?1 \
                   AND origin NOT IN ('user', 'model'))";
        Ok(self.conn.query_row(sql, [conversation_id], |r| r.get(0))?)
    }

    pub fn mark_call_started(&self, conversation_id: &str, call_id: &str) -> Result<()> {
        let sql = "INSERT OR IGNORE INTO started_calls (conversation_id, call_id) VALUES (?1, ?2)";
        self.conn.execute(sql, [conversation_id, call_id])?;
        Ok(())
    }
}
