//! Per-chat tool switches (FR-TOOL-11) and stored approval policies (FR-TOOL-06).
use super::{now_ms, Result, Store};
use rusqlite::{params, OptionalExtension};

impl Store {
    pub fn set_thread_tool(&self, conversation_id: &str, tool: &str, is_on: bool) -> Result<()> {
        self.conn.execute(
            "INSERT INTO thread_toggles (conversation_id, kind, ref, enabled) \
             VALUES (?1, 'tool', ?2, ?3) \
             ON CONFLICT (conversation_id, kind, ref) DO UPDATE SET enabled = ?3",
            params![conversation_id, tool, is_on],
        )?;
        Ok(())
    }

    /// Every tool is on until switched off.
    pub fn disabled_tools(&self, conversation_id: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT ref FROM thread_toggles \
             WHERE conversation_id = ?1 AND kind = 'tool' AND enabled = 0",
        )?;
        let rows = stmt.query_map([conversation_id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn tool_policy(&self, tool_key: &str) -> Result<Option<String>> {
        let sql = "SELECT approval_policy FROM tool_policies WHERE tool_key = ?1";
        let found = self.conn.query_row(sql, [tool_key], |r| r.get(0));
        Ok(found.optional()?)
    }

    pub fn set_tool_policy(&self, tool_key: &str, policy: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO tool_policies (tool_key, approval_policy, updated_at) VALUES (?1, ?2, ?3) \
             ON CONFLICT (tool_key) DO UPDATE SET approval_policy = ?2, updated_at = ?3",
            params![tool_key, policy, now_ms()],
        )?;
        Ok(())
    }

    /// Whether the chat's workspace is local-only (FR-FS-08); `None` for an unknown chat.
    pub fn conversation_local_only(&self, conversation_id: &str) -> Result<Option<bool>> {
        let sql = "SELECT w.local_only FROM conversations c \
             JOIN workspaces w ON w.id = c.workspace_id WHERE c.id = ?1";
        let found = self.conn.query_row(sql, [conversation_id], |r| r.get(0));
        Ok(found.optional()?)
    }

    /// The wall clock the user reads, for "decided at".
    pub fn local_time(&self) -> Result<String> {
        let sql = "SELECT strftime('%H:%M:%S', 'now', 'localtime')";
        Ok(self.conn.query_row(sql, [], |r| r.get(0))?)
    }
}
