//! Writing one vetted row.
use super::Column;
use crate::store::Result;
use rusqlite::types::Value as Sql;
use rusqlite::{params_from_iter, Connection, OptionalExtension};

/// The longest name a connection may have.
const MAX_NAME_CHARS: usize = 100;

pub(super) fn exists(
    conn: &Connection,
    table: &str,
    columns: &[Column],
    values: &[Option<Sql>],
) -> Result<bool> {
    let (names, keys): (Vec<_>, Vec<_>) = columns
        .iter()
        .zip(values)
        .filter(|(c, _)| c.is_key)
        .filter_map(|(c, v)| Some((format!("{} = ?", c.name), v.as_ref()?)))
        .unzip();
    let sql = format!("SELECT 1 FROM {table} WHERE {}", names.join(" AND "));
    Ok(conn
        .query_row(&sql, params_from_iter(keys), |_| Ok(()))
        .optional()?
        .is_some())
}

/// `false` when the row, or one that may not repeat it, is already there.
pub(super) fn insert(
    conn: &Connection,
    table: &str,
    columns: &[Column],
    values: &[Option<Sql>],
) -> Result<bool> {
    if exists(conn, table, columns, values)? {
        return Ok(false);
    }
    let (names, bound): (Vec<&str>, Vec<&Sql>) = columns
        .iter()
        .zip(values)
        .filter_map(|(c, v)| Some((c.name.as_str(), v.as_ref()?)))
        .unzip();
    let marks = vec!["?"; names.len()].join(", ");
    let sql = format!(
        "INSERT INTO {table} ({}) VALUES ({marks}) ON CONFLICT DO NOTHING",
        names.join(", ")
    );
    Ok(conn.execute(&sql, params_from_iter(bound))? == 1)
}

/// Workspace and connection names are unique; a second one of the same name gets a suffix.
pub(super) fn free_name(conn: &Connection, table: &str, name: &str) -> Result<String> {
    let sql = format!("SELECT 1 FROM {table} WHERE name = ?1");
    let mut free = name.to_string();
    for n in 1.. {
        if conn
            .query_row(&sql, [&free], |_| Ok(()))
            .optional()?
            .is_none()
        {
            break;
        }
        let suffix = format!(" (นำเข้า {n})");
        let kept = MAX_NAME_CHARS - suffix.chars().count();
        free = name.chars().take(kept).chain(suffix.chars()).collect();
    }
    Ok(free)
}
