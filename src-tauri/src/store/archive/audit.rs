//! The audit log in an archive: kept only when it is provably this machine's own.
use super::read::{read_archive, values};
use super::{columns, ImportReport};
use crate::store::{AuditEntry, AuditRow, Result, Store, StoreError};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension};
use serde_json::Value;
use std::path::Path;

/// One row from its values, in the column order of audit-event.sql.
pub(super) fn audit_row(values: &[Option<Sql>]) -> Result<AuditRow> {
    let text = |i: usize| match values.get(i) {
        Some(Some(Sql::Text(s))) => Some(s.clone()),
        _ => None,
    };
    let number = |i: usize| match values.get(i) {
        Some(Some(Sql::Integer(n))) => Ok(*n),
        _ => Err(StoreError::InvalidArchive),
    };
    let needed = |i: usize| text(i).ok_or(StoreError::InvalidArchive);
    Ok(AuditRow {
        seq: number(0)?,
        ts: number(1)?,
        category: needed(2)?,
        actor_type: needed(3)?,
        actor_ref: text(4),
        action: needed(5)?,
        target: text(6),
        result: needed(7)?,
        command_request_id: text(8),
        device_id: text(9),
        user_id: text(10),
        details_json: text(11),
        prev_hash: text(12),
        hash: needed(13)?,
    })
}

/// Follows the file's chain one row at a time, so none has to be kept in memory.
#[derive(Default)]
pub(super) struct Chain {
    pub rows: u64,
    previous: Option<String>,
    is_broken: bool,
}

impl Store {
    /// Rows go back only when they are this machine's own chain (same keychain key) and agree
    /// with what is here. Anything else would be a history the app cannot vouch for.
    pub(super) fn follow(&self, tx: &Connection, chain: &mut Chain, row: AuditRow) -> Result<()> {
        chain.rows += 1;
        let here: Option<String> = tx
            .query_row(
                "SELECT hash FROM audit_events WHERE seq = ?1",
                [row.seq],
                |r| r.get(0),
            )
            .optional()?;
        let is_next = row.seq == chain.rows as i64 && row.prev_hash == chain.previous;
        let agrees = here.is_none_or(|hash| hash == row.hash);
        chain.is_broken |= !(is_next && agrees && row.hash == self.row_hash(&row));
        chain.previous = Some(row.hash);
        Ok(())
    }

    /// Reads the file a second time for the rows this machine does not have. Each is checked
    /// again: the file may have changed since `follow` saw it.
    pub(super) fn restore_audit(
        &self,
        tx: &Connection,
        path: &Path,
        chain: &Chain,
        report: &mut ImportReport,
    ) -> Result<()> {
        if chain.is_broken {
            report.audit_skipped = chain.rows;
            return Ok(());
        }
        let (mut last, mut previous): (i64, Option<String>) = tx
            .query_row(
                "SELECT seq, hash FROM audit_events ORDER BY seq DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .unwrap_or((0, None));
        if chain.rows as i64 <= last {
            return Ok(());
        }
        let columns = columns(tx, "audit_events")?;
        read_archive(path, |table, row| {
            if table != "audit_events" {
                return Ok(());
            }
            let row = audit_row(&values(&columns, row)?)?;
            if row.seq <= last {
                return Ok(());
            }
            if row.seq != last + 1 || row.prev_hash != previous || row.hash != self.row_hash(&row) {
                return Err(StoreError::InvalidArchive);
            }
            tx.execute(
                "INSERT INTO audit_events (seq, ts, category, actor_type, actor_ref, action, target, \
                 result, command_request_id, device_id, user_id, details_json, prev_hash, hash) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                rusqlite::params![
                    row.seq,
                    row.ts,
                    row.category,
                    row.actor_type,
                    row.actor_ref,
                    row.action,
                    row.target,
                    row.result,
                    row.command_request_id,
                    row.device_id,
                    row.user_id,
                    row.details_json,
                    row.prev_hash,
                    row.hash
                ],
            )?;
            report.imported += 1;
            (last, previous) = (row.seq, Some(row.hash));
            Ok(())
        })
    }
}

pub(super) fn data_audit(action: &str, details: Value) -> AuditEntry {
    AuditEntry {
        category: "backup",
        actor_type: "user",
        actor_ref: None,
        action: action.into(),
        target: None,
        result: "ok",
        command_request_id: None,
        device_id: None,
        user_id: None,
        details,
    }
}
