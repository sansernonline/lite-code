//! `workspaces.local_only` for the send path (FR-CONN-07); `conversation_local_only` is for a known chat.
use super::{Result, Store};
use rusqlite::{params, OptionalExtension};

impl Store {
    /// Of the workspace that a chat not created yet will belong to.
    pub fn new_chat_local_only(&self) -> Result<bool> {
        let sql = "SELECT local_only FROM workspaces WHERE id = ?1";
        let id = self.default_workspace()?;
        Ok(self.conn.query_row(sql, params![id], |r| r.get(0))?)
    }

    /// Of the chat a running turn belongs to; `None` when there is no such turn.
    pub fn running_turn_local_only(&self, turn_id: &str) -> Result<Option<bool>> {
        let sql = "SELECT w.local_only FROM turns t \
                   JOIN conversations c ON c.id = t.conversation_id \
                   JOIN workspaces w ON w.id = c.workspace_id \
                   WHERE t.id = ?1 AND t.status = 'running'";
        let found = self.conn.query_row(sql, params![turn_id], |r| r.get(0));
        Ok(found.optional()?)
    }

    /// The chat a running turn belongs to.
    pub fn running_turn_chat(&self, turn_id: &str) -> Result<Option<String>> {
        let sql = "SELECT conversation_id FROM turns WHERE id = ?1 AND status = 'running'";
        let found = self.conn.query_row(sql, params![turn_id], |r| r.get(0));
        Ok(found.optional()?)
    }

    pub fn has_local_only_workspace(&self) -> Result<bool> {
        let sql = "SELECT EXISTS (SELECT 1 FROM workspaces WHERE local_only = 1)";
        Ok(self.conn.query_row(sql, [], |r| r.get(0))?)
    }
}
