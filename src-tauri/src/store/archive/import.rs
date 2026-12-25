//! The file is hostile until proven otherwise: bounded reads, only known tables and columns, types
//! checked, values bound as parameters, and everything in one transaction.
use super::audit::{audit_row, data_audit, Chain};
use super::read::{read_archive, values};
use super::rows::{exists, free_name, insert};
use super::{columns, Column, ARCHIVE_TABLES, MAX_CONNECTIONS};
use crate::store::chat::{check_imported, end_interrupted, Interrupted};
use crate::store::usage::is_bounded;
use crate::store::{ConnectionRow, Limit, Result, Store, StoreError};
use rusqlite::types::Value as Sql;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::Path;

/// Longer than any field of a connection the app writes.
const MAX_CONNECTION_TEXT_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportMode {
    /// Adds what is not here yet; what is here stays as it is.
    Merge,
    /// Removes the conversations and connections first. Usage and audit records are append-only
    /// and stay.
    Replace,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub imported: u64,
    /// Left as they were: already here.
    pub skipped: u64,
    /// Audit rows that do not continue this machine's chain, so they were left out.
    pub audit_skipped: u64,
    /// Connections that now need their key entered again.
    pub connections: u64,
}

/// A connection a file holds. `row` is what the caller vets and may correct.
#[derive(Debug, Clone)]
pub struct ImportedConnection {
    pub row: ConnectionRow,
    pub created_at: i64,
}

struct Importer<'a> {
    conn: &'a Connection,
    columns: Vec<Vec<Column>>,
    /// A digest per row, so the memory is bounded by the row limit and not by what ids hold.
    seen: HashSet<u128>,
    /// Chats that got anything from the file.
    touched: HashSet<String>,
    store: &'a Store,
    chain: Chain,
    report: ImportReport,
}

impl Importer<'_> {
    fn row(&mut self, table: &str, row: Map<String, Value>) -> Result<()> {
        let index = ARCHIVE_TABLES
            .iter()
            .position(|t| *t == table)
            .ok_or(StoreError::InvalidArchive)?;
        let columns = &self.columns[index];
        let mut values = values(columns, row)?;
        let key: String = columns
            .iter()
            .zip(&values)
            .filter(|(c, _)| c.is_key)
            .map(|(_, v)| format!("{v:?}"))
            .collect();
        let digest = Sha256::digest(format!("{index}:{key}"));
        let mut short = [0; 16];
        short.copy_from_slice(&digest[..16]);
        if !self.seen.insert(u128::from_le_bytes(short)) {
            return Err(StoreError::InvalidArchive);
        }
        match table {
            "audit_events" => {
                let row = audit_row(&values)?;
                return self.store.follow(self.conn, &mut self.chain, row);
            }
            // Only the ones the caller vetted go in, after the loop.
            "connections" => return Ok(()),
            "workspaces" => self.neutral_workspace(index, &mut values)?,
            "usage_records" if !values.iter().flatten().all(is_bounded) => {
                return Err(StoreError::InvalidArchive);
            }
            "messages" => check_message(columns, &values)?,
            _ => {}
        }
        let chat_column = match table {
            "conversations" => "id",
            _ => "conversation_id",
        };
        let chat = columns.iter().zip(&values).find_map(|(c, v)| match v {
            Some(Sql::Text(id)) if c.name == chat_column => Some(id.clone()),
            _ => None,
        });
        match insert(self.conn, table, columns, &values)? {
            true => {
                self.report.imported += 1;
                self.touched.extend(chat);
            }
            false => self.report.skipped += 1,
        }
        Ok(())
    }

    /// No folder path is taken from a file, and a clashing name gets a suffix.
    fn neutral_workspace(&self, index: usize, values: &mut [Option<Sql>]) -> Result<()> {
        let columns = &self.columns[index];
        let is_here = exists(self.conn, "workspaces", columns, values)?;
        for (column, value) in columns.iter().zip(values) {
            match (column.name.as_str(), value) {
                ("root_path", value) => *value = None,
                ("name", Some(Sql::Text(name))) if !is_here => {
                    *name = free_name(self.conn, "workspaces", name)?;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

fn check_message(columns: &[Column], values: &[Option<Sql>]) -> Result<()> {
    let text = |name: &str| {
        let found = columns.iter().zip(values).find(|(c, _)| c.name == name);
        match found {
            Some((_, Some(Sql::Text(text)))) => text.as_str(),
            _ => "",
        }
    };
    check_imported(
        text("role"),
        text("origin"),
        text("content_json"),
        text("model_label"),
    )
}

impl Store {
    /// The connections a file holds, for the caller to vet before `import_archive`.
    pub fn archive_connections(&self, path: &Path) -> Result<Vec<ImportedConnection>> {
        let columns = columns(&self.conn, "connections")?;
        let mut found = Vec::new();
        read_archive(path, |table, row| {
            if table != "connections" {
                return Ok(());
            }
            let is_finished = row.get("status_checked_at").is_some_and(Value::is_i64);
            values(&columns, row.clone())?;
            let created_at = row.get("created_at").and_then(Value::as_i64);
            let parsed = connection_row(&row).filter(|_| is_finished);
            let (Some(row), Some(created_at)) = (parsed, created_at) else {
                return Err(StoreError::InvalidArchive);
            };
            found.push(ImportedConnection { row, created_at });
            (found.len() as u64 <= MAX_CONNECTIONS)
                .then_some(())
                .ok_or(StoreError::ArchiveTooLarge(Limit::Connections))
        })?;
        Ok(found)
    }

    /// All or nothing. `connections` are the vetted ones. No key is touched: the ids returned are
    /// records this import dropped, left marked unfinished so that their keys and then the records
    /// go now, by the caller, or at the next start.
    pub fn import_archive(
        &self,
        path: &Path,
        mode: ImportMode,
        connections: &[ImportedConnection],
    ) -> Result<(ImportReport, Vec<String>)> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
        let dropped = match mode {
            ImportMode::Replace => self.clear_for_replace(&tx, connections)?,
            ImportMode::Merge => Vec::new(),
        };
        let mut importer = Importer {
            conn: &tx,
            columns: ARCHIVE_TABLES
                .iter()
                .map(|t| columns(&tx, t))
                .collect::<Result<_>>()?,
            seen: HashSet::new(),
            touched: HashSet::new(),
            store: self,
            chain: Chain::default(),
            report: ImportReport::default(),
        };
        read_archive(path, |table, row| importer.row(table, row))?;
        let Importer {
            chain,
            mut report,
            touched,
            ..
        } = importer;
        // Whatever origin a file writes, what it brings is someone else's words (D151).
        for chat in touched {
            tx.execute(
                "UPDATE conversations SET has_outside_content = 1 WHERE id = ?1",
                [chat],
            )?;
        }
        for connection in connections {
            if self.connection(&connection.row.id)?.is_some() {
                report.skipped += 1;
                continue;
            }
            self.add_imported_connection(&tx, connection)?;
            report.connections += 1;
            report.imported += 1;
        }
        // Nothing that was mid-answer when the file was written is still arriving here.
        end_interrupted(&tx, Interrupted::InAnArchive)?;
        self.restore_audit(&tx, path, &chain, &mut report)?;
        let is_broken = tx
            .query_row("SELECT 1 FROM pragma_foreign_key_check", [], |_| Ok(()))
            .optional()?
            .is_some();
        if is_broken {
            return Err(StoreError::InvalidArchive);
        }
        let details = json!({ "rows": report.imported });
        self.insert_audit(&tx, &data_audit("data.import", details))?;
        tx.commit()?;
        Ok((report, dropped))
    }

    /// A connection that comes back under its own id is rewritten and keeps its key. The others
    /// give up their name and become unfinished adds.
    fn clear_for_replace(
        &self,
        tx: &Connection,
        incoming: &[ImportedConnection],
    ) -> Result<Vec<String>> {
        tx.execute_batch("DELETE FROM workspaces")?;
        let mut dropped = Vec::new();
        for local in self.connections()? {
            if incoming.iter().any(|c| c.row.id == local.id) {
                tx.execute("DELETE FROM connections WHERE id = ?1", [&local.id])?;
                continue;
            }
            tx.execute(
                "UPDATE connections SET status_checked_at = NULL, name = name || ' ' || id \
                 WHERE id = ?1",
                [&local.id],
            )?;
            dropped.push(local.id);
        }
        Ok(dropped)
    }

    fn add_imported_connection(
        &self,
        tx: &Connection,
        imported: &ImportedConnection,
    ) -> Result<()> {
        let row = &imported.row;
        tx.execute(
            "INSERT INTO connections (id, name, dialect, base_url, preset_id, data_route, status, \
             status_checked_at, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            rusqlite::params![
                row.id,
                free_name(tx, "connections", &row.name)?,
                row.dialect,
                row.base_url,
                row.preset_id,
                row.data_route,
                row.status,
                row.status_checked_at,
                imported.created_at,
            ],
        )?;
        Ok(())
    }
}

fn connection_row(row: &Map<String, Value>) -> Option<ConnectionRow> {
    let is_endless = row
        .values()
        .filter_map(Value::as_str)
        .any(|text| text.len() > MAX_CONNECTION_TEXT_BYTES);
    if is_endless {
        return None;
    }
    let text = |name: &str| row.get(name)?.as_str().map(String::from);
    Some(ConnectionRow {
        id: text("id")?,
        name: text("name")?,
        dialect: text("dialect")?,
        base_url: text("base_url")?,
        preset_id: text("preset_id"),
        data_route: text("data_route")?,
        status: text("status")?,
        status_checked_at: row.get("status_checked_at").and_then(Value::as_i64),
    })
}
