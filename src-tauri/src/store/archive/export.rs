use super::audit::data_audit;
use super::{
    columns, ARCHIVE_TABLES, FORMAT, MAX_CONNECTIONS, MAX_FILE_BYTES, MAX_LINE_BYTES, MAX_ROWS,
    SCHEMA_VERSION,
};
use crate::store::{now_ms, Limit, Result, Store, StoreError};
use rusqlite::types::ValueRef;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportReport {
    pub rows: u64,
    /// `false`: the file is there, but the audit log could not be told.
    pub is_audited: bool,
}

/// Between the target's name and the id in the name of a file still being written.
const TEMP_MARK: &str = ".lite-code-";

impl Store {
    /// Written beside `target` and renamed at the end, so a failure leaves no half file and an
    /// earlier export at that name stays.
    pub fn export_archive(&self, target: &Path) -> Result<ExportReport> {
        self.export_within(target, MAX_FILE_BYTES)
    }

    pub(crate) fn export_within(&self, target: &Path, max_bytes: u64) -> Result<ExportReport> {
        if let Some(folder) = target.parent() {
            remove_leftovers(folder);
        }
        let mut name = target.as_os_str().to_owned();
        name.push(format!("{TEMP_MARK}{}.tmp", Uuid::now_v7()));
        let temp = std::path::PathBuf::from(name);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        let written = self
            .write_archive(file, max_bytes)
            .and_then(|rows| Ok(std::fs::rename(&temp, target).map(|()| rows)?));
        match written {
            Ok(rows) => {
                let entry = data_audit("data.export", json!({ "rows": rows }));
                let is_audited = self.append_audit(&entry).is_ok();
                Ok(ExportReport { rows, is_audited })
            }
            Err(error) => {
                let _ = std::fs::remove_file(&temp);
                Err(error)
            }
        }
    }

    fn write_archive(&self, file: File, max_bytes: u64) -> Result<u64> {
        let mut out = Lines {
            out: BufWriter::new(file),
            left: max_bytes,
        };
        // One read transaction: every table is seen at the same moment.
        let snapshot = self.conn.unchecked_transaction()?;
        let header =
            json!({ "format": FORMAT, "schemaVersion": SCHEMA_VERSION, "createdAt": now_ms() });
        out.write(&header)?;
        let mut rows = 0;
        for table in ARCHIVE_TABLES.iter().copied() {
            let count = write_table(&snapshot, table, &mut out)?;
            if table == "connections" && count > MAX_CONNECTIONS {
                return Err(StoreError::ArchiveTooLarge(Limit::Connections));
            }
            rows += count;
        }
        if rows > MAX_ROWS {
            return Err(StoreError::ArchiveTooLarge(Limit::Rows));
        }
        out.write(&json!({ "end": rows }))?;
        out.out
            .into_inner()
            .map_err(|e| StoreError::from(e.into_error()))?
            .sync_all()?;
        Ok(rows)
    }
}

/// Half-written exports a crash left behind: only files named the way this module names them.
fn remove_leftovers(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let id = name
            .to_str()
            .and_then(|n| n.strip_suffix(".tmp"))
            .and_then(|n| n.rsplit_once(TEMP_MARK));
        if id.is_some_and(|(_, id)| Uuid::parse_str(id).is_ok_and(|u| u.to_string() == id)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

struct Lines {
    out: BufWriter<File>,
    /// Bytes the file may still take.
    left: u64,
}

impl Lines {
    /// A line or a file the import would refuse must not be written.
    fn write(&mut self, value: &Value) -> Result<()> {
        let mut line = value.to_string();
        line.push('\n');
        if line.len() > MAX_LINE_BYTES {
            return Err(StoreError::ArchiveTooLarge(Limit::Line));
        }
        self.left = self
            .left
            .checked_sub(line.len() as u64)
            .ok_or(StoreError::ArchiveTooLarge(Limit::File))?;
        self.out.write_all(line.as_bytes())?;
        Ok(())
    }
}

fn write_table(conn: &rusqlite::Connection, table: &str, out: &mut Lines) -> Result<u64> {
    let columns = columns(conn, table)?;
    let names: Vec<&str> = columns.iter().map(|c| c.name.as_str()).collect();
    // An add that never finished is not data yet; the next start removes it.
    let filter = match table {
        "connections" => " WHERE status_checked_at IS NOT NULL",
        "model_prices" => {
            " WHERE connection_id IN (SELECT id FROM connections WHERE status_checked_at IS NOT NULL)"
        }
        _ => "",
    };
    let sql = format!(
        "SELECT {} FROM {table}{filter} ORDER BY rowid",
        names.join(", ")
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([])?;
    let mut count = 0;
    while let Some(row) = rows.next()? {
        let mut record = Map::new();
        for (i, name) in names.iter().enumerate() {
            let value = match row.get_ref(i)? {
                ValueRef::Null => Value::Null,
                ValueRef::Integer(n) => n.into(),
                ValueRef::Text(t) => String::from_utf8_lossy(t).into(),
                ValueRef::Real(n) if n.is_finite() => n.into(),
                ValueRef::Real(_) | ValueRef::Blob(_) => return Err(StoreError::Failed),
            };
            record.insert((*name).into(), value);
        }
        out.write(&json!({ "table": table, "row": record }))?;
        count += 1;
    }
    Ok(count)
}
