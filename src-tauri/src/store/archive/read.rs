//! Reads the file line by line, with every size bounded.
use super::{Column, Kind, FORMAT, MAX_FILE_BYTES, MAX_LINE_BYTES, MAX_ROWS, SCHEMA_VERSION};
use crate::store::{Limit, Result, StoreError};
use rusqlite::types::Value as Sql;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    format: String,
    #[serde(rename = "schemaVersion")]
    version: i64,
    #[serde(rename = "createdAt")]
    _created_at: i64,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Line {
    Row {
        table: String,
        row: Map<String, Value>,
    },
    End {
        end: u64,
    },
}

/// Calls `on_row` for every row of a whole, well-formed archive.
pub(super) fn read_archive(
    path: &Path,
    mut on_row: impl FnMut(&str, Map<String, Value>) -> Result<()>,
) -> Result<()> {
    let file = File::open(path)?;
    if file.metadata()?.len() > MAX_FILE_BYTES {
        return Err(StoreError::ArchiveTooLarge(Limit::File));
    }
    let mut reader = BufReader::new(file.take(MAX_FILE_BYTES));
    let mut line = Vec::new();
    let header: Header = next_line(&mut reader, &mut line)?;
    if header.format != FORMAT {
        return Err(StoreError::InvalidArchive);
    }
    if header.version != SCHEMA_VERSION {
        return Err(StoreError::ArchiveVersion);
    }
    let mut count = 0;
    loop {
        match next_line(&mut reader, &mut line)? {
            Line::Row { table, row } => {
                count += 1;
                if count > MAX_ROWS {
                    return Err(StoreError::ArchiveTooLarge(Limit::Rows));
                }
                on_row(&table, row)?;
            }
            Line::End { end } => {
                let is_last = reader.fill_buf()?.is_empty();
                return (end == count && is_last)
                    .then_some(())
                    .ok_or(StoreError::InvalidArchive);
            }
        }
    }
}

/// A line without its newline is a cut file.
fn next_line<T: serde::de::DeserializeOwned>(
    reader: &mut impl BufRead,
    line: &mut Vec<u8>,
) -> Result<T> {
    line.clear();
    reader
        .by_ref()
        .take(MAX_LINE_BYTES as u64 + 1)
        .read_until(b'\n', line)?;
    if line.len() > MAX_LINE_BYTES {
        return Err(StoreError::ArchiveTooLarge(Limit::Line));
    }
    if line.last() != Some(&b'\n') {
        return Err(StoreError::InvalidArchive);
    }
    serde_json::from_slice(line).map_err(|_| StoreError::InvalidArchive)
}

/// The values in the table's column order; `None` for a column the row leaves out.
pub(super) fn values(columns: &[Column], mut row: Map<String, Value>) -> Result<Vec<Option<Sql>>> {
    let values = columns
        .iter()
        .map(|column| {
            let value = match row.remove(&column.name) {
                None if column.is_key => return Err(StoreError::InvalidArchive),
                None => return Ok(None),
                Some(Value::Null) if !column.is_required => Sql::Null,
                Some(Value::String(s)) if column.kind == Kind::Text => Sql::Text(s),
                Some(Value::Number(n)) if column.kind == Kind::Integer => {
                    Sql::Integer(n.as_i64().ok_or(StoreError::InvalidArchive)?)
                }
                // JSON has no infinity, and a number too large for one does not parse.
                Some(Value::Number(n)) if column.kind == Kind::Real => {
                    Sql::Real(n.as_f64().ok_or(StoreError::InvalidArchive)?)
                }
                Some(_) => return Err(StoreError::InvalidArchive),
            };
            Ok(Some(value))
        })
        .collect::<Result<Vec<_>>>()?;
    row.is_empty()
        .then_some(values)
        .ok_or(StoreError::InvalidArchive)
}
