//! Encrypted local store (NFR-SEC-03, FR-DATA-01): SQLCipher, key only in the OS keychain.
//! Opens no socket and makes no network call (FR-DATA-05, FR-OBS-05).
mod archive;
mod attachments;
mod audit_log;
mod autosave;
mod brain;
mod branches;
mod chat;
mod compactions;
mod connections;
mod error;
mod evals;
mod grants;
mod key;
mod local_only;
mod memory;
mod migrations;
mod params;
mod plans;
mod prices;
mod queue;
mod raw_log;
mod tools;
mod trace;
mod usage;
mod working_context;

#[cfg(test)]
pub(crate) use archive::NOT_EXPORTED;
pub use archive::{ExportReport, ImportMode, ImportReport, ImportedConnection, ARCHIVE_TABLES};
pub use attachments::{Attachment, NewAttachment};
#[cfg(test)]
pub(crate) use audit_log::hmac_sha256;
pub use audit_log::{AuditEntry, AuditRow, AuditSink, AUDIT_KEY};
pub use autosave::{Autosave, AUTOSAVE_MAX_DELAY};
pub use brain::{
    BrainContext, BrainDecision, BrainReply, BrainRoute, BrainStats, BrainTurn, RewriteChoice,
};
pub use branches::Branch;
#[cfg(test)]
pub(crate) use chat::MAX_CONTENT_BYTES;
pub use chat::{ChatMessage, ConversationSummary, MessageUsage, TurnStarted};
pub use compactions::{Compaction, NewCompaction, TurnCompaction};
pub use connections::{ConnectionRow, IMPORTED};
pub use error::{Limit, StoreError};
pub use evals::{EvalAnswer, EvalCase, EvalRun, NewEvalRun, TrialQuestion};
pub use grants::GrantRow;
pub use memory::{Category, MemoryItem, MemorySource, NewMemory, Note, Tier, MAX_ITEM_CHARS};
pub use params::MAX_PARAMS_BYTES;
pub use plans::{PlanComment, PlanDoc};
pub use prices::{ModelPrice, PricedModel};
pub use queue::{NewQueued, Queue, QueueCount, QueueSent};
pub use raw_log::{Message, NewMessage};
pub use trace::{ContextPart, MaskCount, TraceInput, TurnTrace};
pub use usage::{cost_of, ModelCost, NewUsage, Priced, UsageRow, MAX_FIGURE};
pub use working_context::{ClosestCut, ContextItem, ContextLists, RestoredContext};

use crate::keychain::{Secret, SecretStore};
use rusqlite::Connection;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::{SystemTime, UNIX_EPOCH};

pub type Result<T> = std::result::Result<T, StoreError>;

/// SQLite reports itself ready before SQLCipher's own start-up step has run, so a second thread opening
/// at that moment fails with "SQL logic error". One thread does the first open; the others wait.
static CIPHER_READY: Once = Once::new();

/// One handle per database: `rotate_key` re-keys only this connection, so a second handle would be locked out.
pub struct Store {
    conn: Connection,
    /// HMAC key of the audit chain; lives in the keychain, never in the database.
    audit_key: Secret,
}

impl Store {
    pub fn open(path: &Path, secrets: &dyn SecretStore) -> Result<Self> {
        // Two first-time opens would each create a key and the second would overwrite the first.
        let _guard = open_lock(path)?;
        let key = key::load_or_create(secrets, path.exists())?;
        CIPHER_READY.call_once(|| drop(Connection::open_in_memory()));
        let mut conn = Connection::open(path)?;
        match key::unlock(&conn, &key) {
            Err(StoreError::KeyMismatch) => key::unlock_with_pending_rotation(&conn, secrets)?,
            other => other?,
        }
        // DATA-DICTIONARY 1.2: FULL sync so nothing already saved is lost on power cut (NFR-REL-01).
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = FULL; \
             PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;",
        )?;
        migrations::migrate(&mut conn, path, migrations::MIGRATIONS, now_ms())?;
        let audit_key = key::load_or_create_audit(secrets)?;
        Ok(Self { conn, audit_key })
    }

    /// Tests only: tampering with the file the way someone outside the app would.
    #[cfg(test)]
    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    /// TC-NFR-023. The new key is in the keychain before `rekey`, so a crash at any step still opens.
    pub fn rotate_key(&self, secrets: &dyn SecretStore) -> Result<()> {
        let next = key::generate()?;
        secrets.set(key::DB_KEY_NEXT, next.expose())?;
        key::rekey(&self.conn, &next)?;
        secrets.set(key::DB_KEY, next.expose())?;
        secrets.delete(key::DB_KEY_NEXT)?;
        Ok(())
    }
}

/// Held only while opening; the OS releases it if the process dies. The empty `.lock` file stays.
fn open_lock(db_path: &Path) -> Result<File> {
    let mut name = db_path.as_os_str().to_owned();
    name.push(".lock");
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(PathBuf::from(name))?;
    file.lock()?;
    Ok(file)
}

/// Unix epoch milliseconds UTC for `*_at` columns (DATA-DICTIONARY 1.2); never used to time anything.
fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
pub(crate) mod tests;
