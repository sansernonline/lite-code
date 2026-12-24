use super::{now_ms, Result, Store, StoreError};
use rusqlite::{params, OptionalExtension};

/// Five small settings; anything bigger is not a parameter list.
pub const MAX_PARAMS_BYTES: usize = 4096;

/// `conversations.params_json` (FR-MDL-13).
impl Store {
    pub fn load_params(&self, conversation_id: &str) -> Result<Option<String>> {
        let sql = "SELECT params_json FROM conversations WHERE id = ?1";
        Ok(self
            .conn
            .query_row(sql, [conversation_id], |r| r.get(0))
            .optional()?)
    }

    /// Takes a JSON object for a conversation that exists; anything else is `InvalidRecord`.
    pub fn save_params(&self, conversation_id: &str, params_json: &str) -> Result<()> {
        let is_object = params_json.len() <= MAX_PARAMS_BYTES
            && serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(params_json)
                .is_ok();
        if !is_object {
            return Err(StoreError::InvalidRecord);
        }
        let changed = self.conn.execute(
            "UPDATE conversations SET params_json = ?2, updated_at = ?3, revision = revision + 1 \
             WHERE id = ?1",
            params![conversation_id, params_json, now_ms()],
        )?;
        if changed == 0 {
            return Err(StoreError::InvalidRecord);
        }
        Ok(())
    }
}
