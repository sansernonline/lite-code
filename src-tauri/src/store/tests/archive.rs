use super::super::{ImportMode, Limit, ARCHIVE_TABLES};
use super::usage::usage;
use super::*;
use crate::store::BrainContext;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const MINE: &str = "0198a000-0000-7000-8000-000000000001";
const PRICE: ModelPrice = ModelPrice {
    in_micros: 1_500_000,
    out_micros: 7_500_000,
};

/// At least one row in every exported table.
fn seed(store: &Store) {
    let conv = seed_turns(store, 3);
    let turn: String = store
        .conn()
        .query_row("SELECT id FROM turns LIMIT 1", [], |r| r.get(0))
        .unwrap();
    store
        .conn()
        .execute_batch(&format!(
            "INSERT INTO thread_toggles VALUES ('{conv}', 'tool', 'builtin:web', 0);
             INSERT INTO drafts VALUES ('{conv}', 'ร่าง \n \"x\"', 1);
             INSERT INTO context_items (id, turn_id, item_type, category, included)
               VALUES ('i1', '{turn}', 'message', 'history', 1);
             INSERT INTO context_ledger_entries VALUES ('l1', '{turn}', 'history', 5, 1);
             INSERT INTO redaction_events VALUES ('r1', '{turn}', 'email', 2, 1);
             INSERT INTO brain_decisions (turn_id, intent, intent_confidence, original_text, prompt_versions_json)
               VALUES ('{turn}', 'question', 0.9, 'ถาม', '{{\"intent\":\"PR-BRAIN-INTENT-001 v1\",\"risk\":null}}');
             INSERT INTO message_branches
               SELECT user_message_id, user_message_id, 1 FROM turns WHERE id = '{turn}';
             INSERT INTO context_compactions (id, conversation_id, trigger, covers_json, summary_text,
                 tokens_before, tokens_after, created_at)
               SELECT 'cc1', '{conv}', 'auto_window',
                 json_object('throughMessageId', user_message_id, 'messageCount', 1), 'สรุป', 9, 1, 1
               FROM turns WHERE id = '{turn}';
             UPDATE turns SET compaction_id = 'cc1' WHERE id = '{turn}';
             INSERT INTO plan_docs (id, conversation_id, turn_id, created_at) VALUES ('p1', '{conv}', '{turn}', 1);
             INSERT INTO plan_comments (id, plan_doc_id, rev, quote, text) VALUES ('k1', 'p1', 1, 'ก', 'ข');
             UPDATE turns SET memory_read_at = started_at;
             INSERT INTO prompt_queue (id, owner_kind, owner_id, position, text, model_choice_id,
                 model_label, is_local, caution_level, status, created_at, updated_at)
               VALUES ('q1', 'chat', '{conv}', 1, 'รอส่ง', 'c', 'm', 1, 'balanced', 'cancelled', 1, 1);
             INSERT INTO queue_state VALUES ('chat', '{conv}', 1, 'user', 1);
             INSERT INTO attachments (id, conversation_id, message_id, kind, path, mime, size_bytes,
                 token_estimate, created_at)
               SELECT 'at1', '{conv}', user_message_id, 'path', 'a.txt', 'text/plain', 2, 1, 1
               FROM turns WHERE id = '{turn}';
             INSERT INTO attachments (id, conversation_id, message_id, kind, path, mime, size_bytes,
                 token_estimate, created_at, data_base64)
               SELECT 'at2', '{conv}', user_message_id, 'path', 'b.png', 'image/png', 3, 1600, 1, 'iVBO'
               FROM turns WHERE id = '{turn}';
             INSERT INTO attachment_chunks (id, attachment_id, seq, text, tokens)
               VALUES ('ch1', 'at1', 0, 'กข', 2);
             INSERT INTO memory_items (id, tier, conversation_id, category, content_text, author,
                 token_estimate, is_from_file, created_at, updated_at)
               VALUES ('0198a000-0000-7000-8000-0000000000a1', 'session', '{conv}', 'goal', 'เป้าหมาย', 'mini_brain', 5, 1, 1, 1);"
        ))
        .unwrap();
    store
        .insert_connection(&connection("0198a000-0000-7000-8000-000000000001", "mine"))
        .unwrap();
    store
        .confirm_connection("0198a000-0000-7000-8000-000000000001", "ready")
        .unwrap();
    store.set_model_price(MINE, "m", Some(&PRICE)).unwrap();
    store.add_usage(&usage(&conv, "A")).unwrap();
    store.append_audit(&audit_entry()).unwrap();
}

pub fn connection(id: &str, name: &str) -> ConnectionRow {
    ConnectionRow {
        id: id.into(),
        name: name.into(),
        dialect: "openai_compat".into(),
        base_url: "https://api.openai.com/v1".into(),
        preset_id: Some("openai".into()),
        data_route: "direct".into(),
        status: "unreachable".into(),
        status_checked_at: None,
    }
}

fn audit_entry() -> AuditEntry {
    AuditEntry {
        category: "other",
        actor_type: "user",
        actor_ref: None,
        action: "seed".into(),
        target: None,
        result: "ok",
        command_request_id: None,
        device_id: None,
        user_id: None,
        details: serde_json::Value::Null,
    }
}

/// Every row of every table, as text.
fn dump(store: &Store, table: &str) -> Vec<String> {
    let mut stmt = store
        .conn()
        .prepare(&format!("SELECT * FROM {table} ORDER BY 1, 2"))
        .unwrap();
    let columns = stmt.column_count();
    let rows = stmt
        .query_map([], |r| {
            let cells: Vec<String> = (0..columns)
                .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
                .collect();
            Ok(cells.join("|"))
        })
        .unwrap();
    rows.map(|r| r.unwrap()).collect()
}

fn schema_tables(store: &Store) -> BTreeSet<String> {
    let mut stmt = store
        .conn()
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' \
             AND name NOT LIKE 'sqlite_%' AND name <> 'schema_migrations'",
        )
        .unwrap();
    let rows = stmt.query_map([], |r| r.get(0)).unwrap();
    rows.map(|r| r.unwrap()).collect()
}

struct App {
    dir: TempDir,
    secrets: MemoryStore,
    store: Store,
}

fn app(name: &str) -> App {
    let dir = TempDir::new(name);
    let secrets = MemoryStore::default();
    let store = Store::open(&dir.db(), &secrets).unwrap();
    App {
        dir,
        secrets,
        store,
    }
}

/// Imports what the file holds, agreeing to every connection in it.
pub fn import(store: &Store, path: &Path, mode: ImportMode) -> Result<super::super::ImportReport> {
    let connections = store.archive_connections(path)?;
    Ok(store.import_archive(path, mode, &connections)?.0)
}

#[test]
fn fr_data_02_every_table_of_the_schema_is_in_the_export() {
    let a = app("tables");

    let covered = ARCHIVE_TABLES.iter().chain(crate::store::NOT_EXPORTED);
    let exported: BTreeSet<String> = covered.map(|t| t.to_string()).collect();

    assert_eq!(schema_tables(&a.store), exported);
}

#[test]
fn fr_data_02_tc_data_003_export_wipe_and_import_brings_every_table_back() {
    let a = app("data003");
    seed(&a.store);
    add_eval(&a.store);
    // A turn still running does not come back as running: the import ends it.
    a.store.recover_interrupted().unwrap();
    let file = a.dir.0.join("all.jsonl");
    let before: Vec<_> = ARCHIVE_TABLES.iter().map(|t| dump(&a.store, t)).collect();
    a.store.export_archive(&file).unwrap();
    assert!(
        before.iter().all(|rows| !rows.is_empty()),
        "seed misses a table"
    );

    let App {
        dir,
        secrets,
        store,
    } = a;
    drop(store);
    std::fs::remove_file(dir.db()).unwrap();
    let fresh = Store::open(&dir.db(), &secrets).unwrap();
    let report = import(&fresh, &file, ImportMode::Merge).unwrap();

    assert_eq!(report.audit_skipped, 0);
    // An import marks every chat it brings (S28); all else must come back as it was.
    fresh
        .conn()
        .execute("UPDATE conversations SET has_outside_content = 0", [])
        .unwrap();
    for (table, rows) in ARCHIVE_TABLES.iter().zip(before) {
        let mut after = dump(&fresh, table);
        // The import writes one audit row of its own; the export's row is not inside its own file.
        if *table == "audit_events" {
            after.truncate(rows.len());
        }
        assert_eq!(after, rows, "{table}");
    }
    assert_eq!(fresh.verify_audit_chain().unwrap(), None);
}

#[test]
fn fr_data_02_the_export_holds_no_key_from_the_keychain() {
    let a = app("nokey");
    seed(&a.store);
    a.secrets
        .set(
            "conn/0198a000-0000-7000-8000-000000000001",
            "KEY-EXPORT-MARKER",
        )
        .unwrap();
    let file = a.dir.0.join("all.jsonl");

    a.store.export_archive(&file).unwrap();

    let bytes = std::fs::read(&file).unwrap();
    let keys: Vec<String> = a.secrets.0.lock().unwrap().values().cloned().collect();
    assert!(keys.len() >= 3);
    for key in keys {
        assert!(!contains(&bytes, key.as_bytes()));
    }
}

#[test]
fn fr_data_02_on_another_machine_the_audit_log_is_not_forged_into_the_new_chain() {
    let a = app("machine-a");
    seed(&a.store);
    let file = a.dir.0.join("all.jsonl");
    a.store.export_archive(&file).unwrap();
    let b = app("machine-b");

    let report = import(&b.store, &file, ImportMode::Merge).unwrap();

    assert!(report.audit_skipped > 0);
    assert_eq!(b.store.verify_audit_chain().unwrap(), None);
    assert_eq!(b.store.conversation_count().unwrap(), 1);
}

#[test]
fn fr_data_02_replace_removes_local_data_but_keeps_the_append_only_logs() {
    let a = app("replace");
    seed(&a.store);
    let file = a.dir.0.join("all.jsonl");
    a.store.export_archive(&file).unwrap();
    new_conversation(&a.store, "added later");
    a.store.add_usage(&usage("gone", "B")).unwrap();
    let audit_before = a.store.audit_events().unwrap().len();
    let added = "0198a000-0000-7000-8000-000000000002";
    a.store
        .insert_connection(&connection(added, "added"))
        .unwrap();
    a.store.confirm_connection(added, "ready").unwrap();

    let connections = a.store.archive_connections(&file).unwrap();
    let (_, dropped) = a
        .store
        .import_archive(&file, ImportMode::Replace, &connections)
        .unwrap();

    assert_eq!(a.store.conversation_count().unwrap(), 1);
    assert_eq!(a.store.usage_requests(10).unwrap().len(), 2);
    assert!(a.store.audit_events().unwrap().len() > audit_before);
    assert_eq!(a.store.verify_audit_chain().unwrap(), None);
    assert_eq!(dropped, [added]);
    assert!(a.store.raw_log("nothing").unwrap().is_empty());
    let delete = a.store.conn().execute("DELETE FROM messages", []);
    assert!(delete.is_err());
}

#[test]
fn fr_data_02_merge_keeps_what_is_here_and_renames_a_clashing_workspace() {
    let a = app("merge-a");
    a.store.create_workspace("งานหลัก").unwrap();
    let file = a.dir.0.join("all.jsonl");
    a.store.export_archive(&file).unwrap();
    let b = app("merge-b");
    b.store.create_workspace("งานหลัก").unwrap();

    import(&b.store, &file, ImportMode::Merge).unwrap();
    let again = import(&b.store, &file, ImportMode::Merge).unwrap();

    assert_eq!(dump(&b.store, "workspaces").len(), 2);
    assert_eq!(again.imported, 0);
}

/// TC-DATA-017: the target cannot be written, so nothing new is left and nothing changes.
#[test]
fn fr_data_02_tc_data_017_an_unwritable_target_leaves_no_file_and_no_change() {
    let a = app("data017");
    seed(&a.store);
    let audit_before = a.store.audit_events().unwrap().len();
    let folder = a.dir.0.join("target");
    std::fs::create_dir(&folder).unwrap();
    let taken = folder.join("taken.jsonl");
    std::fs::create_dir(&taken).unwrap();
    let missing = folder.join("no-such-folder").join("all.jsonl");

    for target in [&taken, &missing] {
        let result = a.store.export_archive(target);

        assert!(matches!(result, Err(StoreError::Io(_))), "{result:?}");
    }
    let left: Vec<_> = std::fs::read_dir(&folder).unwrap().collect();
    assert_eq!(left.len(), 1, "a half-written file stayed");
    assert_eq!(a.store.audit_events().unwrap().len(), audit_before);
}

const HEADER: &str = r#"{"format":"lite-code-archive","schemaVersion":1,"createdAt":0}"#;
const WORKSPACE: &str = r#"{"table":"workspaces","row":{"id":"w1","name":"n","created_at":0,"updated_at":0,"revision":1,"local_only":0,"project_memory_enabled":1,"is_vcs_repo":0}}"#;

fn refused(store: &Store, dir: &Path, text: &str) -> StoreError {
    let file = dir.join("bad.jsonl");
    std::fs::write(&file, text).unwrap();
    import(store, &file, ImportMode::Replace).expect_err(&text[..text.len().min(300)])
}

#[test]
fn fr_data_02_a_hostile_file_is_refused_and_nothing_changes() {
    let a = app("hostile");
    seed(&a.store);
    let before: Vec<_> = ARCHIVE_TABLES.iter().map(|t| dump(&a.store, t)).collect();
    let row = |body: &str| format!("{HEADER}\n{WORKSPACE}\n{body}\n{{\"end\":2}}\n");
    let conversation = |ws: &str| {
        format!(
            r#"{{"table":"conversations","row":{{"id":"c9","workspace_id":{ws},"created_at":0,"updated_at":0}}}}"#
        )
    };
    let huge_line = format!("{HEADER}\n{}\n", "x".repeat(65 * 1024 * 1024));
    let cases = [
        ("truncated", format!("{HEADER}\n{WORKSPACE}\n")),
        ("cut in a line", format!("{HEADER}\n{}", &WORKSPACE[..40])),
        (
            "wrong count",
            format!("{HEADER}\n{WORKSPACE}\n{{\"end\":5}}\n"),
        ),
        (
            "after the end",
            format!("{HEADER}\n{{\"end\":0}}\n{WORKSPACE}\n"),
        ),
        ("not an archive", "{\"a\":1}\n".into()),
        ("empty", String::new()),
        ("huge line", huge_line),
        ("duplicate id", row(WORKSPACE)),
        ("wrong type", row(&conversation("7"))),
        ("missing parent", row(&conversation("\"nowhere\""))),
        (
            "null key",
            row(r#"{"table":"drafts","row":{"conversation_id":null}}"#),
        ),
        (
            "unknown table",
            row(r#"{"table":"sqlite_master","row":{"name":"x"}}"#),
        ),
        (
            "schema table",
            row(r#"{"table":"schema_migrations","row":{"version":99}}"#),
        ),
        (
            "unknown column",
            row(r#"{"table":"drafts","row":{"conversation_id":"c","text) VALUES (1":1}}"#),
        ),
        (
            "check constraint",
            row(
                r#"{"table":"usage_records","row":{"id":"u","kind":"nope","route_label":"r","model_label":"m","created_at":0}}"#,
            ),
        ),
    ];

    for (name, text) in cases {
        let error = refused(&a.store, &a.dir.0, &text);

        assert!(
            matches!(
                error,
                StoreError::InvalidArchive
                    | StoreError::InvalidRecord
                    | StoreError::ArchiveTooLarge(Limit::Line)
            ),
            "{name}: {error}"
        );
        for (table, rows) in ARCHIVE_TABLES.iter().zip(&before) {
            assert_eq!(&dump(&a.store, table), rows, "{name}: {table}");
        }
    }
}

#[test]
fn fr_data_02_an_unknown_version_is_told_apart() {
    let a = app("version");
    let header = HEADER.replace("\"schemaVersion\":1", "\"schemaVersion\":2");

    let error = refused(&a.store, &a.dir.0, &format!("{header}\n{{\"end\":0}}\n"));

    assert_eq!(error, StoreError::ArchiveVersion);
}

#[test]
fn fr_data_02_no_path_is_taken_from_the_file() {
    let a = app("paths");
    let workspace = WORKSPACE.replace(
        "\"name\":\"n\"",
        "\"name\":\"n\",\"root_path\":\"C:/Windows\"",
    );
    let file = a.dir.0.join("p.jsonl");
    std::fs::write(&file, format!("{HEADER}\n{workspace}\n{{\"end\":1}}\n")).unwrap();

    import(&a.store, &file, ImportMode::Merge).unwrap();

    let path: Option<String> = a
        .store
        .conn()
        .query_row("SELECT root_path FROM workspaces", [], |r| r.get(0))
        .unwrap();
    assert_eq!(path, None);
}

#[test]
fn fr_data_02_a_failure_before_commit_changes_nothing() {
    let a = app("rollback");
    seed(&a.store);
    let file = a.dir.0.join("all.jsonl");
    a.store.export_archive(&file).unwrap();
    let extra = new_conversation(&a.store, "keep me");
    let before = dump(&a.store, "conversations");

    a.store
        .conn()
        .execute_batch(
            "CREATE TRIGGER no_audit BEFORE INSERT ON audit_events BEGIN SELECT RAISE(ABORT, 'no'); END",
        )
        .unwrap();

    let result = a.store.import_archive(&file, ImportMode::Replace, &[]);

    assert!(result.is_err());
    assert_eq!(dump(&a.store, "conversations"), before);
    assert_eq!(a.store.raw_log(&extra).unwrap().len(), 0);
    assert_eq!(before.len(), 2);
}

#[test]
fn fr_data_02_a_usage_row_outside_the_bounds_of_a_new_one_is_refused() {
    let a = app("usage-bounds");
    let row = |extra: &str| {
        format!(
            r#"{{"table":"usage_records","row":{{"id":"u","kind":"chat","route_label":"r","model_label":"m","created_at":0,{extra}}}}}"#
        )
    };
    let long = format!(r#""error_code":"{}""#, "x".repeat(201));
    let cases = [
        r#""cost_usd_micros":9007199254740993"#,
        r#""tokens_in":9007199254740993"#,
        r#""total_ms":9007199254740993"#,
        r#""status":"weird""#,
        long.as_str(),
    ];

    for extra in cases {
        let text = format!("{HEADER}\n{}\n{{\"end\":1}}\n", row(extra));

        refused(&a.store, &a.dir.0, &text);

        assert!(a.store.usage_requests(1).unwrap().is_empty(), "{extra}");
    }
}

#[test]
fn fr_data_02_export_refuses_more_connections_than_import_takes() {
    let a = app("many-connections");
    for i in 0..101 {
        let id = uuid::Uuid::now_v7().to_string();
        a.store
            .insert_connection(&connection(&id, &format!("c{i}")))
            .unwrap();
        a.store.confirm_connection(&id, "ready").unwrap();
    }
    let file = a.dir.0.join("all.jsonl");

    let result = a.store.export_archive(&file);

    assert!(result.is_err());
    assert!(!file.exists());
}

#[test]
fn fr_data_02_one_long_message_does_not_block_export_or_import() {
    let a = app("long-message");
    let conv = new_conversation(&a.store, "long");
    let text = text_json(&"x".repeat(17 * 1024 * 1024));
    a.store.append_message(&user_says(&conv, &text)).unwrap();
    let file = a.dir.0.join("all.jsonl");

    a.store.export_archive(&file).unwrap();
    let b = app("long-message-to");
    import(&b.store, &file, ImportMode::Merge).unwrap();

    assert_eq!(b.store.raw_log(&conv).unwrap()[0].content_json, text);
}

#[test]
fn fr_data_02_a_renamed_connection_still_exports_to_a_readable_file() {
    let name = "n".repeat(100);
    let (a, b) = (app("long-name-a"), app("long-name-b"));
    for (app, id) in [
        (&a, "0198a000-0000-7000-8000-00000000000a"),
        (&b, "0198a000-0000-7000-8000-00000000000b"),
    ] {
        app.store.insert_connection(&connection(id, &name)).unwrap();
        app.store.confirm_connection(id, "ready").unwrap();
    }
    let file = a.dir.0.join("all.jsonl");
    a.store.export_archive(&file).unwrap();

    import(&b.store, &file, ImportMode::Merge).unwrap();

    let names: Vec<usize> = b
        .store
        .connections()
        .unwrap()
        .iter()
        .map(|c| c.name.chars().count())
        .collect();
    assert_eq!(names.len(), 2);
    assert!(names.iter().all(|n| *n <= 100), "{names:?}");
}

#[test]
fn fr_data_02_an_export_whose_audit_entry_fails_still_reports_the_file() {
    let a = app("audit-fails");
    a.store
        .conn()
        .execute_batch(
            "CREATE TRIGGER no_audit BEFORE INSERT ON audit_events BEGIN SELECT RAISE(ABORT, 'no'); END",
        )
        .unwrap();
    let file = a.dir.0.join("all.jsonl");

    let result = a.store.export_archive(&file);

    assert!(result.is_ok(), "{result:?}");
    assert!(file.is_file());
}

#[test]
fn fr_data_02_the_next_export_removes_only_our_own_leftover_temp_files() {
    let a = app("leftover");
    let ours = a
        .dir
        .0
        .join("old.jsonl.lite-code-0198a000-0000-7000-8000-000000000001.tmp");
    let others = [
        a.dir.0.join("notes.tmp"),
        a.dir.0.join("x.lite-code-mine.tmp"),
        a.dir.0.join("x.0198a000-0000-7000-8000-000000000001.tmp"),
    ];
    for file in others.iter().chain([&ours]) {
        std::fs::write(file, "half").unwrap();
    }

    a.store.export_archive(&a.dir.0.join("all.jsonl")).unwrap();

    assert!(!ours.exists());
    assert!(others.iter().all(|f| f.exists()));
}

#[test]
fn fr_data_02_an_audit_chain_that_went_another_way_is_left_out() {
    let a = app("diverged");
    let file = a.dir.0.join("all.jsonl");
    a.store.append_audit(&audit_entry()).unwrap();
    a.store.export_archive(&file).unwrap();
    // Same keychain, another history.
    let other = TempDir::new("diverged-other");
    let b = Store::open(&other.db(), &a.secrets).unwrap();
    b.append_audit(&AuditEntry {
        action: "elsewhere".into(),
        ..audit_entry()
    })
    .unwrap();

    let report = import(&b, &file, ImportMode::Merge).unwrap();

    assert_eq!(report.audit_skipped, 1);
    assert_eq!(b.verify_audit_chain().unwrap(), None);
    let actions: Vec<String> = b
        .audit_events()
        .unwrap()
        .into_iter()
        .map(|r| r.action)
        .collect();
    assert_eq!(actions, ["elsewhere", "data.import"]);
}

#[test]
fn fr_data_02_a_connection_row_with_an_endless_text_is_refused() {
    let a = app("endless");
    let row = format!(
        r#"{{"table":"connections","row":{{"id":"c","name":"n","dialect":"openai_compat","base_url":"https://x/{}","data_route":"direct","status":"ready","status_checked_at":1,"created_at":1}}}}"#,
        "a".repeat(5000)
    );
    let file = a.dir.0.join("c.jsonl");
    std::fs::write(&file, format!("{HEADER}\n{row}\n{{\"end\":1}}\n")).unwrap();

    let result = a.store.archive_connections(&file);

    assert_eq!(result.err(), Some(StoreError::InvalidArchive));
}

#[test]
fn fr_data_02_export_refuses_a_file_too_big_to_import() {
    let a = app("too-big");
    seed(&a.store);
    let file = a.dir.0.join("all.jsonl");

    let result = a.store.export_within(&file, 500);

    assert_eq!(result.err(), Some(StoreError::ArchiveTooLarge(Limit::File)));
    assert!(!file.exists());
}

fn chat_file(messages: &[String], turns: &[String]) -> String {
    let conversation = r#"{"table":"conversations","row":{"id":"c9","workspace_id":"w1","created_at":0,"updated_at":0}}"#;
    let rows: Vec<&str> = [WORKSPACE, conversation]
        .into_iter()
        .chain(messages.iter().chain(turns).map(String::as_str))
        .collect();
    format!(
        "{HEADER}\n{}\n{{\"end\":{}}}\n",
        rows.join("\n"),
        rows.len()
    )
}

fn message_row(id: &str, role: &str, origin: &str, content: &str, status: &str) -> String {
    let row = serde_json::json!({"table": "messages", "row": {
        "id": id, "conversation_id": "c9", "role": role, "origin": origin,
        "content_json": content, "status": status, "created_at": 0,
    }});
    row.to_string()
}

const SAID: &str = r#"[{"type":"text","text":"hi"}]"#;

#[test]
fn nfr_sec_13b_a_file_cannot_bring_in_a_message_the_app_could_not_have_written() {
    let a = app("bad-message");
    let good = message_row("m1", "user", "user", SAID, "complete");
    let cases = [
        ("system role", "system", "user", SAID),
        ("tool role", "tool", "tool_result", SAID),
        ("a user message from the model", "user", "model", SAID),
        ("an answer from the user", "assistant", "user", SAID),
        ("provider shape", "user", "user", r#"{"choices":[]}"#),
        (
            "unknown field",
            "user",
            "user",
            r#"[{"type":"text","text":"x","cache_control":{}}]"#,
        ),
    ];

    for (name, role, origin, content) in cases {
        let bad = message_row("m2", role, origin, content, "complete");
        let text = chat_file(&[good.clone(), bad], &[]);

        let error = refused(&a.store, &a.dir.0, &text);

        assert_eq!(error, StoreError::InvalidArchive, "{name}");
        assert!(a.store.conversations().unwrap().is_empty(), "{name}");
    }
}

#[test]
fn nfr_rel_01_13b_imported_running_turns_and_streaming_answers_are_ended_at_once() {
    let a = app("imported-running");
    let file = a.dir.0.join("running.jsonl");
    let messages = [
        message_row("m1", "user", "user", SAID, "complete"),
        message_row("m2", "assistant", "model", SAID, "streaming"),
    ];
    let turn = r#"{"table":"turns","row":{"id":"t1","conversation_id":"c9","user_message_id":"m1","status":"running","started_at":0}}"#;
    std::fs::write(&file, chat_file(&messages, &[turn.into()])).unwrap();

    import(&a.store, &file, ImportMode::Merge).unwrap();

    assert_eq!(
        dump_column(&a.store, "SELECT status FROM messages WHERE id = 'm2'"),
        "partial"
    );
    assert_eq!(
        dump_column(&a.store, "SELECT status || ' ' || error_code FROM turns"),
        "error interrupted"
    );
}

fn dump_column(store: &Store, sql: &str) -> String {
    store.conn().query_row(sql, [], |r| r.get(0)).unwrap()
}

/// The rows of an exported file, changed by `edit(table, row)`, as a new file.
fn edited(app: &App, edit: impl Fn(&str, &mut serde_json::Value)) -> PathBuf {
    let file = app.dir.0.join("edited.jsonl");
    app.store.export_archive(&file).unwrap();
    let lines: Vec<String> = std::fs::read_to_string(&file)
        .unwrap()
        .lines()
        .map(|line| {
            let mut entry: serde_json::Value = serde_json::from_str(line).unwrap();
            if let Some(table) = entry["table"].as_str().map(String::from) {
                edit(&table, &mut entry["row"]);
            }
            entry.to_string()
        })
        .collect();
    std::fs::write(&file, lines.join("\n") + "\n").unwrap();
    file
}

const OPEN_CALL: &str = r#"[{"type":"tool_use","callId":"c1","name":"shell","args":{}}]"#;

#[test]
fn nfr_sec_n32_a_message_that_is_its_own_parent_does_not_hang_an_import() {
    let a = app("n32-loop");
    let id = a.store.new_conversation("t").unwrap();
    let turn = a
        .store
        .start_turn(&id, r#"[{"type":"text","text":"q"}]"#)
        .unwrap();
    a.store
        .save_answer(&turn.turn_id, OPEN_CALL, "streaming", "m")
        .unwrap();
    let answer = a.store.chat_messages(&id).unwrap()[1].id.clone();
    let file = edited(&a, |table, row| match table {
        "messages" if row["id"] == answer.as_str() => row["parent_id"] = answer.clone().into(),
        "turns" => row["user_message_id"] = answer.clone().into(),
        _ => {}
    });
    let b = app("n32-loop-b");

    let started = std::time::Instant::now();
    import(&b.store, &file, ImportMode::Merge).unwrap();

    assert!(started.elapsed().as_secs() < 5);
}

#[test]
fn nfr_rel_01_an_open_call_from_a_file_is_never_said_not_to_have_run() {
    let a = app("n32-open");
    let id = a.store.new_conversation("t").unwrap();
    let turn = a
        .store
        .start_turn(&id, r#"[{"type":"text","text":"q"}]"#)
        .unwrap();
    a.store
        .save_answer(&turn.turn_id, OPEN_CALL, "complete", "m")
        .unwrap();
    let file = edited(&a, |_, _| {});
    let b = app("n32-open-b");

    import(&b.store, &file, ImportMode::Merge).unwrap();

    let rows = b.store.chat_messages(&id).unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows[2].content_json.contains("อาจทำไปแล้ว"));
    assert!(rows[2].content_json.contains(r#""state":"unknown""#));
}

/// An export with one line of `brain_decisions` changed, as someone else's file could be.
fn export_with_decision(
    name: &str,
    change: &[(&str, serde_json::Value)],
) -> (App, std::path::PathBuf) {
    let a = app(name);
    seed(&a.store);
    a.store.recover_interrupted().unwrap();
    let file = a.dir.0.join("all.jsonl");
    a.store.export_archive(&file).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            let mut value: serde_json::Value = serde_json::from_str(line).unwrap();
            if value["table"] == "brain_decisions" {
                for (column, new) in change {
                    value["row"][*column] = new.clone();
                }
            }
            value.to_string() + "\n"
        })
        .collect();
    std::fs::write(&file, lines.concat()).unwrap();
    (a, file)
}

#[test]
fn fr_brain_10_a_decision_from_a_file_is_held_to_what_the_app_writes() {
    use serde_json::json;
    let long = "x".repeat(2000);
    let cases = [
        ("intent", json!("delete everything")),
        ("model", json!(long)),
        ("model", json!("gpt-oss:120b-cloud")),
        ("connection_id", json!(long)),
        ("prompt_versions_json", json!("[1]")),
        ("prompt_versions_json", json!("{\"intent\":1}")),
        (
            "prompt_versions_json",
            json!(format!("{{\"intent\":\"{long}\"}}")),
        ),
        ("risk_suggested", json!(0)),
        // A choice about nothing that was offered.
        ("edited_text", json!("other words")),
        ("rewrite_result", json!("accepted")),
        ("rewrite_result", json!("edited")),
        ("reason", json!("whatever")),
        // Said of no model.
        ("is_on_device", json!(1)),
    ];
    for (at, (column, value)) in cases.into_iter().enumerate() {
        let (_from, file) =
            export_with_decision(&format!("brain-from{at}"), &[(column, value.clone())]);
        let into = app(&format!("brain-into{at}"));

        let imported = into.store.import_archive(&file, ImportMode::Merge, &[]);

        assert!(imported.is_err(), "{column} {value}");
    }
}

#[test]
fn fr_brain_10_a_decision_made_on_this_machine_says_so_after_export_and_import() {
    use serde_json::json;
    let (a, _) = export_with_decision("brain-on-device", &[]);
    a.store
        .conn()
        .execute(
            "UPDATE brain_decisions SET model = 'ministral-3:3b', is_on_device = 1",
            [],
        )
        .unwrap();
    let file = a.dir.0.join("on-device.jsonl");
    a.store.export_archive(&file).unwrap();
    let b = app("brain-on-device-b");

    b.store
        .import_archive(&file, ImportMode::Merge, &[])
        .unwrap();

    let made = b.store.newest_brain_decision().unwrap().unwrap();
    assert_eq!(
        (made.model, made.is_on_device),
        (Some("ministral-3:3b".into()), true)
    );
    // The same, when the file says it of a model that was refused.
    let refused = [
        ("model", json!("ministral-3:3b")),
        ("reason", json!("not_local")),
        ("fallback", json!("error")),
        ("is_on_device", json!(1)),
    ];
    let (_from, file) = export_with_decision("brain-on-device-refused", &refused);
    let into = app("brain-on-device-c");
    assert!(into
        .store
        .import_archive(&file, ImportMode::Merge, &[])
        .is_err());
}

#[test]
fn fr_brain_10_15f_a_decision_that_was_not_waited_for_travels() {
    let (a, _) = export_with_decision("brain-too-slow", &[]);
    a.store
        .conn()
        .execute(
            "UPDATE brain_decisions SET intent = NULL, reason = 'too_slow', fallback = 'timeout'",
            [],
        )
        .unwrap();
    let file = a.dir.0.join("too-slow.jsonl");
    a.store.export_archive(&file).unwrap();
    let b = app("brain-too-slow-b");

    b.store
        .import_archive(&file, ImportMode::Merge, &[])
        .unwrap();

    let made = b.store.newest_brain_decision().unwrap().unwrap();
    assert_eq!(
        (made.reason.as_deref(), made.fallback.as_str()),
        (Some("too_slow"), "timeout")
    );
}

#[test]
fn fr_brain_10_what_was_added_back_travels_only_as_the_app_writes_it() {
    use serde_json::json;
    let sound = [("context_ms", json!(120)), ("context_count", json!(2))];
    let import = |name: &str, change: &[(&str, serde_json::Value)]| {
        let (_from, file) = export_with_decision(name, change);
        let into = app(&format!("{name}-b"));
        let result = into.store.import_archive(&file, ImportMode::Merge, &[]);
        result.ok()?;
        let made = into.store.newest_brain_decision().unwrap().unwrap();
        Some(made.context)
    };
    let context = |reason: Option<&str>, took_ms, count| BrainContext {
        reason: reason.map(String::from),
        took_ms: Some(took_ms),
        count,
    };
    let came = import("brain-context", &sound);
    assert_eq!(came, Some(context(None, 120, Some(2))));
    for reason in ["paused", "switched_off", "over_budget"] {
        let trouble = [("context_ms", json!(7)), ("context_reason", json!(reason))];
        let came = import(&format!("brain-context-{reason}"), &trouble);
        assert_eq!(came, Some(context(Some(reason), 7, None)));
    }
    for (at, (column, wrong)) in [
        ("context_ms", json!(null)),
        ("context_ms", json!(-1)),
        ("context_count", json!(4)),
        ("context_reason", json!("timeout")),
        ("context_reason", json!("whatever")),
    ]
    .into_iter()
    .enumerate()
    {
        let mut change = sound.to_vec();
        change.push((column, wrong.clone()));
        let name = format!("brain-context-bad{at}");
        assert_eq!(import(&name, &change), None, "{column} {wrong}");
    }
}

#[test]
fn fr_brain_13_an_answer_of_its_own_travels_only_with_what_it_rests_on() {
    use serde_json::json;
    let sound = [
        ("intent", json!("question")),
        ("answered_by_brain", json!(1)),
        ("route_ms", json!(12)),
        ("route_confidence", json!(0.96)),
        ("route_min", json!(0.95)),
        ("route_tokens", json!(64)),
    ];
    let import = |name: &str, change: &[(&str, serde_json::Value)]| {
        let (_from, file) = export_with_decision(name, change);
        let into = app(&format!("{name}-b"));
        let result = into.store.import_archive(&file, ImportMode::Merge, &[]);
        result.is_ok()
    };
    assert!(import("brain-route", &sound));
    for (at, (column, wrong)) in [
        ("route_ms", json!(null)),
        ("route_confidence", json!(null)),
        ("route_confidence", json!(7)),
        ("route_confidence", json!(0.5)),
        ("route_min", json!(null)),
        ("route_reason", json!("timeout")),
        ("intent", json!("code_edit")),
        ("answered_by_brain", json!(2)),
    ]
    .into_iter()
    .enumerate()
    {
        let mut change = sound.to_vec();
        change.push((column, wrong.clone()));
        let name = format!("brain-route-bad{at}");
        assert!(!import(&name, &change), "{column} {wrong}");
    }
}

#[test]
fn fr_brain_15_a_saving_travels_only_with_an_answer_of_its_own() {
    use serde_json::json;
    let import = |name: &str, is_answered: i64, saved: i64| {
        let change = [
            ("intent", json!("question")),
            ("answered_by_brain", json!(is_answered)),
            ("route_ms", json!(12)),
            ("route_confidence", json!(0.96)),
            ("route_min", json!(0.95)),
            ("est_saved_micros", json!(saved)),
        ];
        let (_from, file) = export_with_decision(name, &change);
        let into = app(&format!("{name}-b"));
        let result = into.store.import_archive(&file, ImportMode::Merge, &[]);
        result.is_ok()
    };

    assert!(import("brain-saved", 1, 3195));
    assert!(!import("brain-saved-none", 0, 3195));
    assert!(!import("brain-saved-below", 1, -1));
    assert!(!import("brain-saved-huge", 1, i64::MAX));
}

#[test]
fn fr_brain_05_the_words_the_user_took_travel_and_the_standing_yes_does_not() {
    let (a, _) = export_with_decision("brain-rewrite", &[]);
    a.store
        .conn
        .execute_batch(
            "UPDATE conversations SET rewrite_auto = 1;
             UPDATE brain_decisions SET rewritten_text = 'q, and more', edited_text = 'q, better',
               rewrite_result = 'edited', rewrite_ms = 12",
        )
        .unwrap();
    let file = a.dir.0.join("again.jsonl");
    a.store.export_archive(&file).unwrap();
    let b = app("brain-rewrite-b");

    b.store
        .import_archive(&file, ImportMode::Merge, &[])
        .unwrap();

    let sql = "SELECT edited_text FROM brain_decisions WHERE rewrite_result = 'edited'";
    let edited: String = b.store.conn.query_row(sql, [], |r| r.get(0)).unwrap();
    assert_eq!(edited, "q, better");
    let sql = "SELECT sum(rewrite_auto) FROM conversations";
    let standing: i64 = b.store.conn.query_row(sql, [], |r| r.get(0)).unwrap();
    assert_eq!(standing, 0);
}

#[test]
fn fr_brain_10_no_decision_is_added_to_a_turn_that_was_already_here() {
    let (a, file) = export_with_decision("brain-here", &[]);
    a.store
        .conn()
        .execute("DELETE FROM brain_decisions", [])
        .unwrap();

    a.store
        .import_archive(&file, ImportMode::Merge, &[])
        .unwrap();

    assert!(dump(&a.store, "brain_decisions").is_empty());
}

#[test]
fn nfr_sec_01_a_connection_brought_by_a_file_is_noted() {
    let a = app("brain-conn-from");
    seed(&a.store);
    let file = a.dir.0.join("all.jsonl");
    a.store.export_archive(&file).unwrap();
    let into = app("brain-conn-into");
    let found = a.store.archive_connections(&file).unwrap();

    into.store
        .import_archive(&file, ImportMode::Merge, &found)
        .unwrap();

    let noted = into.store.setting("connections.imported").unwrap();
    assert_eq!(
        noted,
        Some(serde_json::json!(["0198a000-0000-7000-8000-000000000001"]))
    );
}

const CHOSEN: &str = "0198a000-0000-7000-8000-000000000001";

fn choose_for_brain(store: &Store) {
    let choice = [
        ("brain.connectionId", serde_json::json!(CHOSEN)),
        ("brain.model", serde_json::json!("m")),
    ];
    store.save_settings(&choice).unwrap();
}

fn brain_choice(store: &Store) -> [Option<serde_json::Value>; 2] {
    ["brain.connectionId", "brain.model"].map(|key| store.setting(key).unwrap())
}

#[test]
fn nfr_sec_01_removing_the_connection_mini_brain_uses_clears_the_choice() {
    let a = app("brain-choice-removed");
    seed(&a.store);
    choose_for_brain(&a.store);
    let chosen = brain_choice(&a.store);

    a.store.delete_connection("another").unwrap();
    assert_eq!(brain_choice(&a.store), chosen);

    a.store.delete_connection(CHOSEN).unwrap();
    assert_eq!(brain_choice(&a.store), ["", ""].map(|v| Some(v.into())));
}

#[test]
fn nfr_sec_01_a_connection_from_a_file_does_not_take_over_the_choice() {
    let from = app("brain-choice-from");
    seed(&from.store);
    let file = from.dir.0.join("all.jsonl");
    from.store.export_archive(&file).unwrap();
    let brought = from.store.archive_connections(&file).unwrap();
    for (name, mode, is_here) in [
        ("brain-choice-merge", ImportMode::Merge, false),
        ("brain-choice-replace", ImportMode::Replace, false),
        ("brain-choice-same", ImportMode::Replace, true),
    ] {
        let into = app(name);
        if is_here {
            seed(&into.store);
        }
        choose_for_brain(&into.store);

        into.store.import_archive(&file, mode, &brought).unwrap();

        assert_eq!(
            brain_choice(&into.store),
            ["", ""].map(|v| Some(v.into())),
            "{name}"
        );
    }
}

#[test]
fn nfr_sec_01_a_replace_that_drops_the_chosen_connection_clears_the_choice() {
    let from = app("brain-choice-empty");
    let file = from.dir.0.join("all.jsonl");
    from.store.export_archive(&file).unwrap();
    let into = app("brain-choice-dropped");
    seed(&into.store);
    choose_for_brain(&into.store);

    into.store
        .import_archive(&file, ImportMode::Replace, &[])
        .unwrap();

    assert_eq!(brain_choice(&into.store), ["", ""].map(|v| Some(v.into())));
}

#[test]
fn fr_data_02_every_column_type_of_the_schema_can_be_carried() {
    let a = app("types");
    for table in ARCHIVE_TABLES {
        let mut stmt = a
            .store
            .conn()
            .prepare("SELECT type FROM pragma_table_info(?1)")
            .unwrap();
        let types = stmt.query_map([table], |r| r.get::<_, String>(0)).unwrap();
        for kind in types {
            let kind = kind.unwrap();
            assert!(
                ["TEXT", "INTEGER", "REAL"].contains(&kind.as_str()),
                "{table} {kind}"
            );
        }
    }
}

/// An export of one finished connection whose model `m` has a price.
fn export_with_price(name: &str) -> (App, PathBuf) {
    let a = app(name);
    a.store
        .insert_connection(&connection(MINE, "mine"))
        .unwrap();
    a.store.confirm_connection(MINE, "ready").unwrap();
    a.store.set_model_price(MINE, "m", Some(&PRICE)).unwrap();
    let file = a.dir.0.join("all.jsonl");
    a.store.export_archive(&file).unwrap();
    (a, file)
}

#[test]
fn fr_mdl_03_a_price_follows_its_connection_to_a_new_id() {
    let (_from, file) = export_with_price("price-renewed");
    let to = app("price-renewed-to").store;
    let mut found = to.archive_connections(&file).unwrap();
    let renewed = "0198a000-0000-7000-8000-000000000009";
    found[0].row.id = renewed.into();

    to.import_archive(&file, ImportMode::Merge, &found).unwrap();

    assert_eq!(to.model_prices(renewed).unwrap()[0].price, PRICE);
    assert!(to.model_prices(MINE).unwrap().is_empty());
}

#[test]
fn fr_mdl_03_a_price_of_a_connection_the_user_refused_stays_out() {
    let (_from, file) = export_with_price("price-refused");
    let to = app("price-refused-to").store;

    let (report, _) = to.import_archive(&file, ImportMode::Merge, &[]).unwrap();

    assert_eq!((report.imported, report.skipped), (0, 1));
    assert!(to.model_prices(MINE).unwrap().is_empty());
}

#[test]
fn fr_mdl_03_a_file_sets_no_price_on_a_connection_that_is_already_here() {
    let (_from, file) = export_with_price("price-here");
    let to = app("price-here-to").store;
    to.insert_connection(&connection(MINE, "mine")).unwrap();
    to.confirm_connection(MINE, "ready").unwrap();

    import(&to, &file, ImportMode::Merge).unwrap();
    assert!(to.model_prices(MINE).unwrap().is_empty());

    import(&to, &file, ImportMode::Replace).unwrap();
    assert_eq!(to.model_prices(MINE).unwrap()[0].price, PRICE);
}

#[test]
fn fr_mdl_03_a_malformed_price_in_a_file_is_refused() {
    let (from, file) = export_with_price("price-hostile");
    let text = std::fs::read_to_string(&file).unwrap();
    let to = app("price-hostile-to").store;
    for bad in ["-1", "10000000001", "1.5", "null"] {
        let edited = text.replace(
            "\"price_in_micros\":1500000",
            &format!("\"price_in_micros\":{bad}"),
        );
        assert_ne!(edited, text);

        let error = refused(&to, &from.dir.0, &edited);

        assert_eq!(error, StoreError::InvalidArchive, "{bad}");
    }
    assert!(to.connections().unwrap().is_empty());
}

#[test]
fn fr_mdl_03_a_name_that_hides_its_length_in_a_file_is_refused() {
    let (from, file) = export_with_price("price-name");
    let text = std::fs::read_to_string(&file).unwrap();
    let to = app("price-name-to").store;
    let hidden = format!("\"upstream_model_id\":\"m\\u0000{}\"", "x".repeat(1024));
    let edited = text.replace("\"upstream_model_id\":\"m\"", &hidden);
    assert_ne!(edited, text);

    let error = refused(&to, &from.dir.0, &edited);

    assert_eq!(error, StoreError::InvalidArchive);
}

#[test]
fn fr_mdl_03_a_price_of_an_unfinished_add_does_not_spoil_the_export() {
    let a = app("price-unfinished");
    a.store
        .insert_connection(&connection(MINE, "mine"))
        .unwrap();
    a.store.set_model_price(MINE, "m", Some(&PRICE)).unwrap();
    let file = a.dir.0.join("all.jsonl");
    a.store.export_archive(&file).unwrap();

    let text = std::fs::read_to_string(&file).unwrap();

    assert!(!text.contains("model_prices"), "{text}");
}

fn eval_answer(score: f64) -> EvalAnswer {
    EvalAnswer {
        score: Some(score),
        error_code: None,
        tokens_in: 1,
        tokens_out: 1,
        cost_usd_micros: None,
        total_ms: 1,
        is_brain_used: true,
    }
}

fn eval_run(case_count: i64) -> NewEvalRun {
    NewEvalRun {
        suite: "context".into(),
        dataset_version: "D-CTX v1".into(),
        case_count,
        route_label: "r".into(),
        model_label: "m".into(),
    }
}

/// One run of an evaluation set with one case.
fn add_eval(store: &Store) {
    let case = EvalCase {
        case_id: "ctx-01".into(),
        base: eval_answer(1.0),
        tested: eval_answer(0.5),
    };
    let id = store.begin_eval(&eval_run(30)).unwrap();
    store.save_eval_case(&id, &case).unwrap();
}

fn export_with_eval(name: &str) -> (App, PathBuf) {
    let a = app(name);
    add_eval(&a.store);
    let file = a.dir.0.join("all.jsonl");
    a.store.export_archive(&file).unwrap();
    (a, file)
}

#[test]
fn fr_brain_14_a_run_of_an_evaluation_set_travels_with_its_cases() {
    let (from, file) = export_with_eval("eval-out");
    let to = app("eval-in").store;

    to.import_archive(&file, ImportMode::Merge, &[]).unwrap();

    let run = to.latest_eval("context").unwrap();
    assert!(run.is_some());
    assert_eq!(run, from.store.latest_eval("context").unwrap());
}

#[test]
fn fr_brain_14_a_score_no_run_could_give_refuses_the_file() {
    let (_from, file) = export_with_eval("eval-bad");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("\"score\":0.5", "\"score\":7.5")).unwrap();
    let to = app("eval-bad-in").store;

    assert!(to.import_archive(&file, ImportMode::Merge, &[]).is_err());

    assert_eq!(to.latest_eval("context").unwrap(), None);
}

/// Whether a file is taken whose run was changed by `sql` before it was written.
fn takes_eval(name: &str, sql: &str) -> bool {
    let from = app(name);
    add_eval(&from.store);
    from.store.conn().execute_batch(sql).unwrap();
    let file = from.dir.0.join("all.jsonl");
    from.store.export_archive(&file).unwrap();
    let to = app(&format!("{name}-in")).store;
    let taken = to.import_archive(&file, ImportMode::Merge, &[]).is_ok();
    assert_eq!(to.latest_eval("context").unwrap().is_some(), taken);
    taken
}

/// Started and finished, of the run of a file whose `sql` was written by a clock that was wrong.
fn times_taken(name: &str, sql: &str) -> (Store, i64, Option<i64>) {
    let from = app(name);
    add_eval(&from.store);
    from.store.conn().execute_batch(sql).unwrap();
    let file = from.dir.0.join("all.jsonl");
    from.store.export_archive(&file).unwrap();
    let to = app(&format!("{name}-in")).store;
    to.import_archive(&file, ImportMode::Merge, &[]).unwrap();
    let run = to.latest_eval("context").unwrap().unwrap();
    (to, run.started_at, run.finished_at)
}

#[test]
fn fr_brain_14_a_run_from_a_clock_that_was_ahead_is_taken_and_a_later_one_here_wins() {
    let (to, started, finished) = times_taken(
        "eval-late",
        "UPDATE eval_runs SET case_count = 1, started_at = started_at + 86400000, \
         finished_at = started_at + 86400900",
    );

    assert!(started <= now_ms());
    assert!((started..=now_ms()).contains(&finished.unwrap()));
    add_eval(&to);
    let latest = to.latest_eval("context").unwrap().unwrap();
    assert_eq!(latest.finished_at, None);
}

#[test]
fn fr_brain_14_a_clock_put_right_during_a_run_leaves_its_end_after_its_start() {
    let (_to, started, finished) = times_taken(
        "eval-clock",
        "UPDATE eval_runs SET case_count = 1, finished_at = started_at, \
         started_at = started_at + 86400000",
    );

    assert!(started <= now_ms());
    assert!((started..=now_ms()).contains(&finished.unwrap()));
}

#[test]
fn fr_brain_14_no_state_of_a_run_keeps_its_own_file_from_being_taken() {
    let case = |id: &str| EvalCase {
        case_id: id.into(),
        base: eval_answer(1.0),
        tested: eval_answer(0.5),
    };
    let from = app("eval-states");
    // Only begun, cut, whole but not ended, and finished.
    for (count, is_ended) in [(0, true), (1, true), (2, false), (2, true)] {
        let id = from.store.begin_eval(&eval_run(2)).unwrap();
        for id_of_case in &["ctx-01", "ctx-02"][..count] {
            from.store.save_eval_case(&id, &case(id_of_case)).unwrap();
        }
        if is_ended {
            from.store.finish_eval(&id).unwrap();
        }
    }
    let file = from.dir.0.join("all.jsonl");
    from.store.export_archive(&file).unwrap();
    let to = app("eval-states-in").store;

    to.import_archive(&file, ImportMode::Merge, &[]).unwrap();
    // The same file once more, over what is there.
    to.import_archive(&file, ImportMode::Replace, &[]).unwrap();

    for table in ["eval_runs", "eval_answers"] {
        assert_eq!(dump(&to, table), dump(&from.store, table));
    }
}

#[test]
fn fr_brain_14_a_run_with_more_cases_than_it_has_refuses_the_file() {
    let more =
        "INSERT INTO eval_answers SELECT run_id, 'ctx-02', side, score, error_code, tokens_in, \
                tokens_out, cost_usd_micros, total_ms, is_brain_used FROM eval_answers;";
    let sql = format!("{more} UPDATE eval_runs SET case_count = 1");
    assert!(!takes_eval("eval-more", &sql));
}

#[test]
fn fr_brain_14_a_run_said_to_be_finished_must_have_every_case() {
    let finished = "UPDATE eval_runs SET finished_at = started_at";
    assert!(!takes_eval("eval-unfinished", finished));
    assert!(takes_eval(
        "eval-finished",
        &format!("{finished}, case_count = 1")
    ));
}

#[test]
fn fr_brain_14_a_case_with_one_side_refuses_the_file() {
    let sql = "INSERT INTO eval_answers SELECT run_id, 'ctx-02', side, score, error_code, tokens_in, \
               tokens_out, cost_usd_micros, total_ms, is_brain_used FROM eval_answers WHERE side = 'base'";
    assert!(!takes_eval("eval-side", sql));
}
