use super::raw_log::new_id;
use super::{Result, Store};
use rusqlite::params;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextItem {
    pub item_type: String,
    pub ref_id: Option<String>,
    pub category: String,
    pub tokens: i64,
    pub included: bool,
    pub exclusion_reason: Option<String>,
}

/// The working context (FR-CTX-15): what one turn sent, rebuilt from the raw log, never written into it.
impl Store {
    /// Replaces the turn's items, so re-running compaction cannot pile up stale rows.
    pub fn save_working_context(&self, turn_id: &str, items: &[ContextItem]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM context_items WHERE turn_id = ?1", [turn_id])?;
        for (position, i) in items.iter().enumerate() {
            tx.execute(
                "INSERT INTO context_items                  (id, turn_id, item_type, ref_id, category, tokens, included, exclusion_reason, position)                  VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![new_id(), turn_id, i.item_type, i.ref_id, i.category, i.tokens, i.included, i.exclusion_reason, position as i64],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The included items of the latest turn, in the order they were sent.
    pub fn working_context(&self, conversation_id: &str) -> Result<Vec<ContextItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT item_type, ref_id, category, tokens, included, exclusion_reason FROM context_items              WHERE included = 1 AND turn_id = (SELECT id FROM turns WHERE conversation_id = ?1              ORDER BY started_at DESC, rowid DESC LIMIT 1) ORDER BY position",
        )?;
        let rows = stmt.query_map([conversation_id], |r| {
            Ok(ContextItem {
                item_type: r.get(0)?,
                ref_id: r.get(1)?,
                category: r.get(2)?,
                tokens: r.get(3)?,
                included: r.get(4)?,
                exclusion_reason: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
