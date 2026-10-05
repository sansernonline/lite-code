use super::{now_ms, Result, Store};
use rusqlite::params;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// NFR-REL-01: typed text is lost for at most this long (plus one tick) after a crash.
pub const AUTOSAVE_MAX_DELAY: Duration = Duration::from_secs(2);

/// Buffers composer text and writes it once the oldest unsaved edit is 2 s old, so steady typing
/// still saves every 2 s instead of waiting for a pause. Call `tick` often (e.g. every 100 ms).
/// Time comes in as `Instant` (monotonic), so a wall-clock change cannot delay a save.
#[derive(Default)]
pub struct Autosave {
    pending: HashMap<String, String>,
    oldest_unsaved: Option<Instant>,
}

impl Autosave {
    pub fn edit(&mut self, now: Instant, conversation_id: &str, text: &str) {
        self.pending
            .insert(conversation_id.to_string(), text.to_string());
        self.oldest_unsaved.get_or_insert(now);
    }

    /// Returns whether it wrote. Keeps the edits if the write fails, so the next tick retries.
    pub fn tick(&mut self, now: Instant, store: &Store) -> Result<bool> {
        let Some(oldest) = self.oldest_unsaved else {
            return Ok(false);
        };
        if now.saturating_duration_since(oldest) < AUTOSAVE_MAX_DELAY {
            return Ok(false);
        }
        store.save_drafts(&self.pending)?;
        self.pending.clear();
        self.oldest_unsaved = None;
        Ok(true)
    }
}

impl Store {
    /// A draft whose conversation was deleted meanwhile is dropped, not retried forever.
    fn save_drafts(&self, drafts: &HashMap<String, String>) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for (conversation_id, text) in drafts {
            tx.execute(
                "INSERT INTO drafts (conversation_id, text, updated_at) \
                 SELECT ?1, ?2, ?3 WHERE EXISTS (SELECT 1 FROM conversations WHERE id = ?1) \
                 ON CONFLICT (conversation_id) DO UPDATE \
                 SET text = excluded.text, updated_at = excluded.updated_at",
                params![conversation_id, text, now_ms()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn draft(&self, conversation_id: &str) -> Result<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT text FROM drafts WHERE conversation_id = ?1")?;
        let mut rows = stmt.query_map([conversation_id], |r| r.get(0))?;
        Ok(rows.next().transpose()?)
    }
}
