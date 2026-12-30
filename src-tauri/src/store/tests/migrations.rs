use super::super::migrations::{migrate, Migration, MIGRATIONS};
use super::*;

fn applied(store: &Store) -> Vec<(i64, String)> {
    let mut stmt = store
        .conn
        .prepare("SELECT version, checksum FROM schema_migrations ORDER BY version")
        .unwrap();
    let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    rows.map(|r| r.unwrap()).collect()
}

fn keyed_connection(dir: &TempDir) -> rusqlite::Connection {
    let conn = rusqlite::Connection::open(dir.db()).unwrap();
    conn.execute_batch(&format!("PRAGMA key = \"x'{}'\";", "ef".repeat(32)))
        .unwrap();
    conn
}

#[test]
fn nfr_rel_01_every_entity_migration_is_applied_once_with_its_checksum() {
    let dir = TempDir::new("migrate");
    let secrets = MemoryStore::default();
    drop(Store::open(&dir.db(), &secrets).unwrap());

    let store = Store::open(&dir.db(), &secrets).unwrap();
    let rows = applied(&store);

    assert_eq!(rows.len(), MIGRATIONS.len());
    assert!(rows.iter().all(|(_, sum)| sum.len() == 16));
}

#[test]
fn nfr_rel_01_an_applied_migration_edited_afterwards_is_refused() {
    let dir = TempDir::new("tamper");
    let secrets = MemoryStore::default();
    let store = Store::open(&dir.db(), &secrets).unwrap();
    store
        .conn
        .execute(
            "UPDATE schema_migrations SET checksum = '0' WHERE version = 1",
            [],
        )
        .unwrap();
    drop(store);

    let reopened = Store::open(&dir.db(), &secrets);

    assert_eq!(reopened.err(), Some(StoreError::MigrationTampered));
}

// The backup exists for the case it is needed: a migration that fails part way.
#[test]
fn nfr_rel_01_existing_database_is_backed_up_encrypted_before_new_migrations_and_kept_if_one_fails()
{
    let dir = TempDir::new("backup");
    let mut conn = keyed_connection(&dir);
    migrate(&mut conn, &dir.db(), &MIGRATIONS[..2], 0).unwrap();
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, created_at, updated_at) VALUES ('w1', 'w', 0, 0);          INSERT INTO conversations (id, workspace_id, title, created_at, updated_at)          VALUES ('c1', 'w1', 'BACKUP-MARKER-9', 0, 0);",
    )
    .unwrap();
    let mut broken = MIGRATIONS[..2].to_vec();
    broken.push(Migration {
        version: 3,
        name: "broken",
        sql: "CREATE TABLE (",
    });

    let result = migrate(&mut conn, &dir.db(), &broken, 0);
    drop(conn);

    let backup = dir.0.join("lite-code.db.bak-v2");
    assert!(result.is_err());
    assert!(backup.is_file());
    assert!(read_schema_with(&backup, None).is_err());
    assert!(read_schema_with(&backup, Some(&"ef".repeat(32))).unwrap() > 0);
    assert!(!contains(
        &std::fs::read(&backup).unwrap(),
        b"BACKUP-MARKER-9"
    ));
}

#[test]
fn nfr_rel_01_new_database_needs_no_backup() {
    let dir = TempDir::new("nobackup");
    let mut conn = keyed_connection(&dir);

    migrate(&mut conn, &dir.db(), MIGRATIONS, 0).unwrap();

    let mut names = std::fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name());
    assert!(names.all(|n| !n.to_string_lossy().contains(".bak")));
}

#[test]
fn nfr_rel_01_database_from_a_newer_app_is_refused() {
    let dir = TempDir::new("toonew");
    let secrets = MemoryStore::default();
    let store = Store::open(&dir.db(), &secrets).unwrap();
    store
        .conn
        .execute(
            "INSERT INTO schema_migrations VALUES (9999, 'from-the-future', 0, 'x')",
            [],
        )
        .unwrap();
    drop(store);

    let reopened = Store::open(&dir.db(), &secrets);

    assert_eq!(
        reopened.err().map(StoreError::code),
        Some("db_schema_too_new")
    );
}

#[test]
fn nfr_rel_01_successful_migration_leaves_no_backup_behind() {
    let dir = TempDir::new("bakgone");
    let mut conn = keyed_connection(&dir);
    migrate(&mut conn, &dir.db(), &MIGRATIONS[..2], 0).unwrap();

    migrate(&mut conn, &dir.db(), MIGRATIONS, 0).unwrap();

    let mut names = std::fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name());
    assert!(names.all(|n| !n.to_string_lossy().contains(".bak")));
}

#[test]
fn fr_mem_01_every_conversation_belongs_to_a_workspace() {
    let dir = TempDir::new("workspace");
    let store = Store::open(&dir.db(), &MemoryStore::default()).unwrap();
    let not_null: i64 = store
        .conn
        .query_row(
            "SELECT \"notnull\" FROM pragma_table_info('conversations') WHERE name = 'workspace_id'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let fk: String = store
        .conn
        .query_row(
            "SELECT \"table\" || ':' || on_delete FROM pragma_foreign_key_list('conversations') WHERE \"from\" = 'workspace_id'",
            [],
            |r| r.get(0),
        )
        .unwrap_or_default();

    assert_eq!((not_null, fk.as_str()), (1, "workspaces:CASCADE"));
}

#[test]
fn nfr_rel_01_a_database_of_the_previous_release_gains_connections_and_params() {
    let (dir, secrets) = (TempDir::new("upgrade"), MemoryStore::default());
    // The key `keyed_connection` uses.
    secrets.set(DB_KEY, &"ef".repeat(32)).unwrap();
    let mut conn = keyed_connection(&dir);
    migrate(&mut conn, &dir.db(), &MIGRATIONS[..7], 0).unwrap();
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, created_at, updated_at) VALUES ('w', 'w', 0, 0);
         INSERT INTO conversations (id, workspace_id, created_at, updated_at) VALUES ('c', 'w', 0, 0);",
    )
    .unwrap();
    drop(conn);

    let store = Store::open(&dir.db(), &secrets).unwrap();

    assert_eq!(store.load_params("c").unwrap().unwrap(), "{}");
    assert!(store.connections().unwrap().is_empty());
}

#[test]
fn d151_s28_a_chat_that_already_holds_tool_results_is_marked_by_the_migration() {
    let dir = TempDir::new("mark-old");
    let mut conn = keyed_connection(&dir);
    migrate(&mut conn, &dir.db(), &MIGRATIONS[..15], 0).unwrap();
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, created_at, updated_at) VALUES ('w1', 'w', 0, 0);
         INSERT INTO conversations (id, workspace_id, title, created_at, updated_at)
         VALUES ('tooled', 'w1', 't', 0, 0), ('plain', 'w1', 't', 0, 0);
         INSERT INTO messages (id, conversation_id, role, origin, content_json, created_at)
         VALUES ('m1', 'tooled', 'tool', 'tool_result', '[]', 0),
                ('m2', 'plain', 'user', 'user', '[]', 0);",
    )
    .unwrap();

    migrate(&mut conn, &dir.db(), MIGRATIONS, 0).unwrap();

    let marked: String = conn
        .query_row(
            "SELECT group_concat(id) FROM conversations WHERE has_outside_content = 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(marked, "tooled");
}

#[test]
fn fr_brain_08_15f_the_reason_too_slow_is_added_and_every_decision_is_kept() {
    let dir = TempDir::new("too-slow");
    let mut conn = keyed_connection(&dir);
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    migrate(&mut conn, &dir.db(), &MIGRATIONS[..19], 0).unwrap();
    conn.execute_batch(
        "INSERT INTO workspaces (id, name, created_at, updated_at) VALUES ('w1', 'w', 0, 0);
         INSERT INTO conversations (id, workspace_id, title, created_at, updated_at)
         VALUES ('c1', 'w1', 't', 0, 0);
         INSERT INTO messages (id, conversation_id, role, origin, content_json, created_at)
         VALUES ('m1', 'c1', 'user', 'user', '[]', 0), ('m2', 'c1', 'user', 'user', '[]', 0),
                ('m3', 'c1', 'user', 'user', '[]', 0);
         INSERT INTO turns (id, conversation_id, user_message_id, started_at)
         VALUES ('t1', 'c1', 'm1', 0), ('t2', 'c1', 'm2', 0), ('t3', 'c1', 'm3', 0);
         INSERT INTO brain_decisions VALUES
           ('t1', 'question', 0.5, 'o', 'r', 'edited', 'e', '{\"a\":1}', '[2]', '[3]', 2, 41, 0,
            'timeout', 1, 7, 'timeout', 'conn', 'ministral-3:3b', 1, '{\"intent\":\"v2\"}');
         INSERT INTO brain_decisions (turn_id, original_text, prompt_versions_json)
         VALUES ('t2', 'plain', '{}');",
    )
    .unwrap();
    let rows = |conn: &rusqlite::Connection| -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT * FROM brain_decisions ORDER BY turn_id")
            .unwrap();
        let names: Vec<String> = stmt.column_names().map(String::from).collect();
        let found = stmt.query_map([], |r| {
            let cell = |(at, name)| format!("{name}={:?}", r.get_ref(at).unwrap());
            Ok(names.iter().enumerate().map(cell).collect::<String>())
        });
        found.unwrap().map(|r| r.unwrap()).collect()
    };
    let before = rows(&conn);

    migrate(&mut conn, &dir.db(), &MIGRATIONS[..20], 0).unwrap();

    assert_eq!((before.len(), rows(&conn)), (2, before));
    let add = |reason: &str| {
        conn.execute(
            "INSERT INTO brain_decisions (turn_id, original_text, fallback, reason, prompt_versions_json)
             VALUES ('t3', 'q', 'timeout', ?1, '{}')",
            [reason],
        )
        .is_ok()
    };
    assert_eq!([add("whatever"), add("too_slow")], [false, true]);
    // Still goes with its turn.
    conn.execute("DELETE FROM turns WHERE id = 't1'", [])
        .unwrap();
    assert_eq!(rows(&conn).len(), 2);
}
