//! Audit log storage (FR-EXEC-15, BR-EXEC-060, DATA-DICTIONARY 4.6.4). Rows are append-only (triggers
//! in src/core/audit/audit-event.sql) and chained with HMAC-SHA256 under a key kept only in the OS
//! keychain (`audit/chain-key`), separate from the database key.
//!
//! What this detects: an edit, insert, reorder or removal inside the chain, even when the rows after
//! it are re-hashed, by anyone holding the database file but not the keychain entry. What it does
//! not: someone who can read this user's keychain can re-key the whole chain, and removing the newest
//! rows together with lowering `sqlite_sequence` leaves a valid shorter chain (OQ-D17: anchoring the
//! head outside the file is not built). The OS sandbox (rows 5–6) keeps agents away from both.
use super::{now_ms, Result, Store};
use crate::keychain::redact;
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Keychain entry for the chain key (proposed name; not yet in DATA-DICTIONARY 9.1).
pub const AUDIT_KEY: &str = "audit/chain-key";

#[derive(Debug, Clone, PartialEq)]
pub struct AuditEntry {
    pub category: &'static str,
    pub actor_type: &'static str,
    pub actor_ref: Option<String>,
    pub action: String,
    pub target: Option<String>,
    pub result: &'static str,
    pub command_request_id: Option<String>,
    pub device_id: Option<String>,
    pub user_id: Option<String>,
    pub details: Value,
}

impl AuditEntry {
    /// ADR-002: which paired device and user issued it (`None` locally until server mode exists).
    pub fn on_device(mut self, device_id: Option<String>, user_id: Option<String>) -> Self {
        self.device_id = device_id;
        self.user_id = user_id;
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRow {
    pub seq: i64,
    pub ts: i64,
    pub category: String,
    pub actor_type: String,
    pub actor_ref: Option<String>,
    pub action: String,
    pub target: Option<String>,
    pub result: String,
    pub command_request_id: Option<String>,
    pub device_id: Option<String>,
    pub user_id: Option<String>,
    pub details_json: Option<String>,
    pub prev_hash: Option<String>,
    pub hash: String,
}

impl AuditRow {
    fn fields(&self) -> [Option<String>; 11] {
        [
            Some(self.ts.to_string()),
            Some(self.category.clone()),
            Some(self.actor_type.clone()),
            self.actor_ref.clone(),
            Some(self.action.clone()),
            self.target.clone(),
            Some(self.result.clone()),
            self.command_request_id.clone(),
            self.device_id.clone(),
            self.user_id.clone(),
            self.details_json.clone(),
        ]
    }
}

/// Where the gate and the launcher write. A shared store is locked for each row only, so a long
/// command never holds the database.
pub trait AuditSink {
    fn record_audit(&self, entry: &AuditEntry) -> Result<i64>;
}

impl AuditSink for Store {
    fn record_audit(&self, entry: &AuditEntry) -> Result<i64> {
        self.append_audit(entry)
    }
}

impl AuditSink for std::sync::Mutex<Store> {
    fn record_audit(&self, entry: &AuditEntry) -> Result<i64> {
        self.lock()
            .unwrap_or_else(|e| e.into_inner())
            .append_audit(entry)
    }
}

impl Store {
    /// Masks secrets (NFR-SEC-02) before hashing, so the chain covers exactly what is stored.
    pub fn append_audit(&self, e: &AuditEntry) -> Result<i64> {
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let seq = self.insert_audit(&tx, e)?;
        tx.commit()?;
        Ok(seq)
    }

    /// `append_audit` inside a transaction the caller already holds.
    pub(super) fn insert_audit(&self, tx: &Connection, e: &AuditEntry) -> Result<i64> {
        let prev: Option<String> = tx
            .query_row(
                "SELECT hash FROM audit_events ORDER BY seq DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let row = AuditRow {
            seq: 0,
            ts: now_ms(),
            category: e.category.into(),
            actor_type: e.actor_type.into(),
            actor_ref: e.actor_ref.clone(),
            action: e.action.clone(),
            target: e.target.as_deref().map(redact),
            result: e.result.into(),
            command_request_id: e.command_request_id.clone(),
            device_id: e.device_id.clone(),
            user_id: e.user_id.clone(),
            details_json: (!e.details.is_null()).then(|| redact(&e.details.to_string())),
            prev_hash: prev,
            hash: String::new(),
        };
        let hash = self.row_hash(&row);
        tx.execute(
            "INSERT INTO audit_events (ts, category, actor_type, actor_ref, action, target, result, command_request_id, device_id, user_id, details_json, prev_hash, hash) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![row.ts, row.category, row.actor_type, row.actor_ref, row.action, row.target, row.result, row.command_request_id, row.device_id, row.user_id, row.details_json, row.prev_hash, hash],
        )?;
        Ok(tx.last_insert_rowid())
    }

    pub fn audit_events(&self) -> Result<Vec<AuditRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT seq, ts, category, actor_type, actor_ref, action, target, result, command_request_id, device_id, user_id, details_json, prev_hash, hash \
             FROM audit_events ORDER BY seq",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(AuditRow {
                seq: r.get(0)?,
                ts: r.get(1)?,
                category: r.get(2)?,
                actor_type: r.get(3)?,
                actor_ref: r.get(4)?,
                action: r.get(5)?,
                target: r.get(6)?,
                result: r.get(7)?,
                command_request_id: r.get(8)?,
                device_id: r.get(9)?,
                user_id: r.get(10)?,
                details_json: r.get(11)?,
                prev_hash: r.get(12)?,
                hash: r.get(13)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The first `seq` that was edited, removed or reordered; `None` when the chain is intact.
    pub fn verify_audit_chain(&self) -> Result<Option<i64>> {
        let rows = self.audit_events()?;
        let mut prev: Option<String> = None;
        for (i, r) in rows.iter().enumerate() {
            if r.seq != i as i64 + 1 || r.prev_hash != prev || r.hash != self.row_hash(r) {
                return Ok(Some(r.seq));
            }
            prev = Some(r.hash.clone());
        }
        // A removed last row leaves no gap; the AUTOINCREMENT counter still remembers it.
        let issued: Option<i64> = self
            .conn
            .query_row(
                "SELECT seq FROM sqlite_sequence WHERE name = 'audit_events'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let count = rows.len() as i64;
        Ok((issued.unwrap_or(0) != count).then_some(count + 1))
    }

    pub(super) fn row_hash(&self, r: &AuditRow) -> String {
        hmac_sha256(self.audit_key.expose().as_bytes(), &chain_message(r))
    }
}

/// `prev` then length-prefixed fields, so no value can imitate a field boundary.
fn chain_message(r: &AuditRow) -> Vec<u8> {
    let mut m = r.prev_hash.clone().unwrap_or_default().into_bytes();
    for field in r.fields() {
        match field {
            Some(v) => {
                m.push(1);
                m.extend((v.len() as u64).to_le_bytes());
                m.extend(v.as_bytes());
            }
            None => m.push(0),
        }
    }
    m
}

const BLOCK: usize = 64;

/// RFC 2104 over the SHA-256 already in the tree (the `hmac` crate there needs a newer `digest`).
pub(crate) fn hmac_sha256(key: &[u8], message: &[u8]) -> String {
    let mut k = [0u8; BLOCK];
    if key.len() > BLOCK {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let inner = Sha256::new()
        .chain_update(k.map(|b| b ^ 0x36))
        .chain_update(message)
        .finalize();
    let outer = Sha256::new()
        .chain_update(k.map(|b| b ^ 0x5c))
        .chain_update(inner)
        .finalize();
    format!("{outer:x}")
}
