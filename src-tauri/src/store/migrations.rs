use super::{Result, StoreError};
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy)]
pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

macro_rules! entity {
    ($version:literal, $name:literal) => {
        Migration {
            version: $version,
            name: $name,
            sql: include_str!(concat!("../../../src/core/schema/", $name, ".sql")),
        }
    };
}

/// One file per entity (BUILD-PLAN §3 rule 2), forward only. Append new entities; never edit one
/// that has shipped (none has yet: row 3 renumbered them to put `workspace` first).
pub const MIGRATIONS: &[Migration] = &[
    entity!(1, "workspace"),
    entity!(2, "conversation"),
    entity!(3, "message"),
    entity!(4, "turn"),
    entity!(5, "context-item"),
    entity!(6, "draft"),
    Migration {
        version: 7,
        name: "audit-event",
        sql: include_str!("../../../src/core/audit/audit-event.sql"),
    },
    entity!(8, "connection"),
    entity!(9, "conversation-params"),
    entity!(10, "usage-record"),
    entity!(11, "turn-trace"),
    entity!(12, "message-model"),
    entity!(13, "thread-toggle"),
    entity!(14, "tool-policy"),
    entity!(15, "grant"),
    entity!(16, "conversation-mark"),
    entity!(17, "started-call"),
    entity!(18, "message-parent"),
    entity!(19, "mini-brain"),
    entity!(20, "brain-too-slow"),
    entity!(21, "plan-doc"),
    entity!(22, "message-branch"),
    entity!(23, "context-compaction"),
    entity!(24, "memory-item"),
    entity!(25, "brain-rewrite"),
    entity!(26, "brain-route"),
    entity!(27, "attachment"),
    entity!(28, "model-price"),
    entity!(29, "eval-run"),
    entity!(30, "brain-context"),
    entity!(31, "prompt-queue"),
];

// FR-CTX-20 and FR-EXEC-15 rest on these; a database missing one was tampered with.
const REQUIRED_TRIGGERS: &[(&str, &str)] = &[
    ("message", "messages_append_only_insert"),
    ("message", "messages_append_only_update"),
    ("message", "messages_append_only_delete"),
    ("audit-event", "audit_events_append_only_insert"),
    ("audit-event", "audit_events_append_only_update"),
    ("audit-event", "audit_events_append_only_delete"),
    ("usage-record", "usage_records_append_only_insert"),
    ("usage-record", "usage_records_append_only_update"),
    ("usage-record", "usage_records_append_only_delete"),
];

const BOOTSTRAP: &str = "CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    applied_at INTEGER NOT NULL,
    checksum TEXT NOT NULL
) STRICT;";

pub fn migrate(
    conn: &mut Connection,
    db_path: &Path,
    migrations: &[Migration],
    now_ms: i64,
) -> Result<()> {
    conn.execute_batch(BOOTSTRAP)?;
    let applied = applied_checksums(conn)?;
    for (version, checksum) in &applied {
        let known = migrations.iter().find(|m| m.version == *version);
        if known.is_some_and(|m| &fnv1a(m.sql) != checksum) {
            return Err(StoreError::MigrationTampered);
        }
    }
    let latest = applied.last().map_or(0, |(v, _)| *v);
    if latest > migrations.last().map_or(0, |m| m.version) {
        return Err(StoreError::SchemaTooNew);
    }
    let pending: Vec<&Migration> = migrations.iter().filter(|m| m.version > latest).collect();
    if pending.is_empty() {
        return check_triggers(conn, migrations);
    }
    let backup = (latest > 0)
        .then(|| backup(conn, db_path, latest))
        .transpose()?;
    apply(conn, &pending, now_ms)?;
    // Kept only if a migration fails; once it succeeds the copy is stale data under a key that may rotate.
    if let Some(path) = backup {
        std::fs::remove_file(path)?;
    }
    check_triggers(conn, migrations)
}

fn apply(conn: &mut Connection, pending: &[&Migration], now_ms: i64) -> Result<()> {
    for m in pending {
        let tx = conn.transaction()?;
        tx.execute_batch(m.sql)?;
        tx.execute(
            "INSERT INTO schema_migrations (version, name, applied_at, checksum) VALUES (?1, ?2, ?3, ?4)",
            params![m.version, m.name, now_ms, fnv1a(m.sql)],
        )?;
        tx.commit()?;
    }
    Ok(())
}

/// Only once the schema that defines the triggers is present (tests migrate partial lists).
fn check_triggers(conn: &Connection, migrations: &[Migration]) -> Result<()> {
    for (entity, name) in REQUIRED_TRIGGERS {
        if !migrations.iter().any(|m| m.name == *entity) {
            continue;
        }
        let found: i64 = conn.query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'trigger' AND name = ?1",
            [name],
            |r| r.get(0),
        )?;
        if found == 0 {
            return Err(StoreError::MigrationTampered);
        }
    }
    Ok(())
}

fn applied_checksums(conn: &Connection) -> Result<Vec<(i64, String)>> {
    let mut stmt =
        conn.prepare("SELECT version, checksum FROM schema_migrations ORDER BY version")?;
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Copies the still-encrypted file aside before changing its schema (DATA-DICTIONARY 1.2).
fn backup(conn: &Connection, db_path: &Path, version: i64) -> Result<PathBuf> {
    conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    let mut name = db_path.as_os_str().to_owned();
    name.push(format!(".bak-v{version}"));
    std::fs::copy(db_path, &name)?;
    Ok(name.into())
}

// simple: FNV-1a only detects an edited script; it is not a security hash.
fn fnv1a(text: &str) -> String {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
    });
    format!("{hash:016x}")
}
