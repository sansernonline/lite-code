use super::*;

const TURNS: usize = 40;

fn open(dir: &TempDir) -> Store {
    Store::open(&dir.db(), &MemoryStore::default()).unwrap()
}

/// FNV-1a over every raw-log row, so any changed byte changes the result.
fn checksum(store: &Store, conv: &str) -> u64 {
    store
        .raw_log(conv)
        .unwrap()
        .iter()
        .flat_map(|m| format!("{m:?}").into_bytes())
        .fold(0xcbf2_9ce4_8422_2325, |h, b| {
            (h ^ b as u64).wrapping_mul(0x100_0000_01b3)
        })
}

fn user_turn_count(store: &Store, conv: &str) -> usize {
    store
        .raw_log(conv)
        .unwrap()
        .iter()
        .filter(|m| m.role == "user")
        .count()
}

fn latest_turn(store: &Store, conv: &str) -> String {
    store
        .conn
        .query_row(
            "SELECT id FROM turns WHERE conversation_id = ?1 ORDER BY started_at DESC, rowid DESC LIMIT 1",
            [conv],
            |r| r.get(0),
        )
        .unwrap()
}

fn item(ref_id: &str, included: bool) -> ContextItem {
    ContextItem {
        item_type: "message".into(),
        ref_id: Some(ref_id.into()),
        category: "history".into(),
        tokens: 12,
        included,
        exclusion_reason: (!included).then(|| "compacted".into()),
    }
}

/// Stands in for a compaction pass: keeps the last `keep` messages and a summary, drops the rest.
fn compact(store: &Store, conv: &str, keep: usize) -> Vec<ContextItem> {
    let log = store.raw_log(conv).unwrap();
    let cut = log.len().saturating_sub(keep);
    let mut items: Vec<ContextItem> = log
        .iter()
        .enumerate()
        .map(|(i, m)| item(&m.id, i >= cut))
        .collect();
    items.push(ContextItem {
        item_type: "turn_summary".into(),
        ref_id: None,
        category: "history".into(),
        tokens: 40,
        included: true,
        exclusion_reason: None,
    });
    store
        .save_working_context(&latest_turn(store, conv), &items)
        .unwrap();
    items.into_iter().filter(|i| i.included).collect()
}

#[test]
fn fr_ctx_15_tc_ctx_017_raw_log_keeps_all_40_turns_while_working_context_is_smaller() {
    let dir = TempDir::new("ctx017");
    let store = open(&dir);
    let conv = seed_turns(&store, TURNS);

    compact(&store, &conv, 6);

    assert_eq!(user_turn_count(&store, &conv), TURNS);
    assert_eq!(store.working_context(&conv).unwrap().len(), 7);
}

#[test]
fn fr_ctx_15_tc_ctx_046_working_context_is_exactly_what_was_assembled_and_raw_log_has_41_turns() {
    let dir = TempDir::new("ctx046");
    let store = open(&dir);
    let conv = seed_turns(&store, TURNS);
    let ask = text_json("turn 41");
    let user = store.append_message(&user_says(&conv, &ask)).unwrap();
    store.begin_turn(&conv, &user).unwrap();

    let sent = compact(&store, &conv, 4);

    assert_eq!(store.working_context(&conv).unwrap(), sent);
    assert_eq!(user_turn_count(&store, &conv), TURNS + 1);
}

#[test]
fn fr_ctx_20_tc_ctx_022_repeated_compaction_leaves_the_raw_log_checksum_unchanged() {
    let dir = TempDir::new("ctx022");
    let store = open(&dir);
    let conv = seed_turns(&store, TURNS);
    let before = checksum(&store, &conv);

    for keep in [20, 10, 4] {
        compact(&store, &conv, keep);
    }

    assert_eq!(checksum(&store, &conv), before);
}

#[test]
fn fr_ctx_20_tc_ctx_022_sql_cannot_update_or_delete_a_final_message() {
    let dir = TempDir::new("appendonly");
    let store = open(&dir);
    let conv = seed_turns(&store, 1);
    let id = store.raw_log(&conv).unwrap()[0].id.clone();

    let update = store.conn.execute(
        "UPDATE messages SET content_json = '[]' WHERE id = ?1",
        [&id],
    );
    let delete = store
        .conn
        .execute("DELETE FROM messages WHERE id = ?1", [&id]);

    assert_eq!(
        update.map_err(StoreError::from),
        Err(StoreError::AppendOnly)
    );
    assert_eq!(
        delete.map_err(StoreError::from),
        Err(StoreError::AppendOnly)
    );
}

#[test]
fn fr_ctx_20_tc_ctx_051_raw_log_returns_every_turn_verbatim_after_compaction() {
    let dir = TempDir::new("ctx051");
    let store = open(&dir);
    let conv = seed_turns(&store, TURNS);
    compact(&store, &conv, 4);

    let log = store.raw_log(&conv).unwrap();

    assert_eq!(log.len(), TURNS * 2);
    assert!((1..=TURNS).all(|i| {
        log[(i - 1) * 2].content_json == text_json(&format!("คำถามที่ {i} — question {i} ✓"))
            && log[(i - 1) * 2 + 1].content_json == text_json(&format!("คำตอบที่ {i} — answer {i}"))
    }));
}

#[test]
fn fr_data_01_owner_deleting_a_conversation_removes_its_raw_log() {
    let dir = TempDir::new("ownerdelete");
    let store = open(&dir);
    let conv = seed_turns(&store, 3);

    store
        .conn
        .execute("DELETE FROM conversations WHERE id = ?1", [&conv])
        .unwrap();

    assert!(store.raw_log(&conv).unwrap().is_empty());
}

#[test]
fn fr_ctx_15_message_outside_the_canonical_enums_is_rejected() {
    let dir = TempDir::new("enum");
    let store = open(&dir);
    let conv = new_conversation(&store, "t");
    let body = text_json("x");
    let bad = NewMessage {
        role: "admin",
        ..user_says(&conv, &body)
    };

    assert_eq!(store.append_message(&bad), Err(StoreError::InvalidRecord));
}

fn forge(store: &Store, sql: &str, m: &Message) -> std::result::Result<usize, StoreError> {
    store
        .conn
        .execute(
            sql,
            rusqlite::params![m.id, m.conversation_id, m.created_at],
        )
        .map_err(StoreError::from)
}

const FORGED: &str = "(id, conversation_id, role, origin, content_json, created_at) \
                      VALUES (?1, ?2, 'assistant', 'model', '[\"FORGED\"]', ?3)";

#[test]
fn fr_ctx_20_insert_or_replace_replace_and_upsert_cannot_overwrite_a_final_message() {
    let dir = TempDir::new("replace");
    let store = open(&dir);
    let conv = seed_turns(&store, 1);
    let m = store.raw_log(&conv).unwrap()[1].clone();

    let results = [
        forge(&store, &format!("INSERT OR REPLACE INTO messages {FORGED}"), &m),
        forge(&store, &format!("REPLACE INTO messages {FORGED}"), &m),
        forge(&store, &format!("INSERT OR IGNORE INTO messages {FORGED}"), &m),
        forge(
            &store,
            &format!(
                "INSERT INTO messages {FORGED} ON CONFLICT (id) DO UPDATE SET content_json = excluded.content_json"
            ),
            &m,
        ),
    ];

    assert_eq!(results, [Err(StoreError::AppendOnly); 4]);
    assert_eq!(store.raw_log(&conv).unwrap()[1], m);
}

#[test]
fn fr_ctx_20_streaming_message_may_change_only_its_content_and_status() {
    let dir = TempDir::new("streamcols");
    let store = open(&dir);
    let conv = seed_turns(&store, 1);
    let other = new_conversation(&store, "other");
    let parent = store.raw_log(&conv).unwrap()[0].id.clone();
    store
        .conn
        .execute(
            "INSERT INTO messages (id, conversation_id, role, origin, content_json, status, created_at) \
             VALUES ('m1', ?1, 'assistant', 'model', '[]', 'streaming', 5)",
            [&conv],
        )
        .unwrap();
    let set = |column: &str, value: rusqlite::types::Value| {
        store
            .conn
            .execute(
                &format!("UPDATE messages SET {column} = ?1 WHERE id = 'm1'"),
                [value],
            )
            .map_err(StoreError::from)
    };

    let identity: Vec<_> = [
        ("id", "m9".to_string().into()),
        ("conversation_id", other.into()),
        ("parent_id", parent.into()),
        ("role", "user".to_string().into()),
        ("origin", "user".to_string().into()),
        ("created_at", 999_i64.into()),
    ]
    .into_iter()
    .map(|(column, value)| set(column, value))
    .collect();
    let content = set("content_json", text_json("partial answer").into());
    let finished = set("status", "complete".to_string().into());
    let reopened = set("status", "streaming".to_string().into());

    assert_eq!(identity, vec![Err(StoreError::AppendOnly); 6]);
    assert_eq!((content, finished), (Ok(1), Ok(1)));
    assert_eq!(reopened, Err(StoreError::AppendOnly));
}

#[test]
fn fr_ctx_20_a_dropped_append_only_trigger_is_refused_at_open() {
    let dir = TempDir::new("droptrigger");
    let secrets = MemoryStore::default();
    let store = Store::open(&dir.db(), &secrets).unwrap();
    store
        .conn
        .execute_batch("DROP TRIGGER messages_append_only_update;")
        .unwrap();
    drop(store);

    let reopened = Store::open(&dir.db(), &secrets);

    assert_eq!(reopened.err(), Some(StoreError::MigrationTampered));
}
