use super::super::ImportMode;
use super::*;

fn open(name: &str) -> (TempDir, Store) {
    let dir = TempDir::new(name);
    let store = Store::open(&dir.db(), &MemoryStore::default()).unwrap();
    (dir, store)
}

fn text(value: &str) -> String {
    format!(r#"[{{"type":"text","text":"{value}"}}]"#)
}

#[test]
fn fr_ctx_15_13b_a_conversation_and_its_messages_are_there_after_a_reopen() {
    let dir = TempDir::new("chat-reopen");
    let secrets = MemoryStore::default();
    let (id, turn) = {
        let store = Store::open(&dir.db(), &secrets).unwrap();
        let id = store.new_conversation("สวัสดี").unwrap();
        let turn = store.start_turn(&id, &text("สวัสดี")).unwrap();
        store
            .save_answer(&turn.turn_id, &text("ครับ"), "complete", "llama3")
            .unwrap();
        (id, turn)
    };

    let store = Store::open(&dir.db(), &secrets).unwrap();

    let list = store.conversations().unwrap();
    assert_eq!(
        (list[0].id.as_str(), list[0].title.as_str()),
        (id.as_str(), "สวัสดี")
    );
    let rows = store.chat_messages(&id).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (rows[0].id.as_str(), rows[0].role.as_str()),
        (turn.message_id.as_str(), "user")
    );
    assert_eq!(rows[0].content_json, text("สวัสดี"));
    assert_eq!(
        (rows[1].role.as_str(), rows[1].status.as_str()),
        ("assistant", "complete")
    );
    assert_eq!(rows[1].model_label.as_deref(), Some("llama3"));
    assert_eq!(rows[1].turn_status.as_deref(), Some("done"));
}

#[test]
fn fr_ctx_15_13b_every_new_chat_goes_into_one_default_workspace() {
    let (_dir, store) = open("chat-workspace");
    store.new_conversation("a").unwrap();
    store.new_conversation("b").unwrap();

    let count: i64 = store
        .conn()
        .query_row("SELECT count(*) FROM workspaces", [], |r| r.get(0))
        .unwrap();

    assert_eq!(count, 1);
}

#[test]
fn nfr_rel_01_13b_a_streaming_answer_is_updated_and_a_final_one_is_never_changed() {
    let (_dir, store) = open("chat-stream");
    let id = store.new_conversation("t").unwrap();
    let turn = store.start_turn(&id, &text("q")).unwrap();
    let save =
        |body: &str, status: &str| store.save_answer(&turn.turn_id, &text(body), status, "m");

    save("หนึ่ง", "streaming").unwrap();
    save("หนึ่ง สอง", "partial").unwrap();

    assert_eq!(save("ทับ", "complete"), Err(StoreError::AppendOnly));
    let rows = store.chat_messages(&id).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].content_json, text("หนึ่ง สอง"));
}

#[test]
fn nfr_rel_01_13b_a_crash_mid_answer_leaves_no_turn_running_and_keeps_what_was_saved() {
    let (_dir, store) = open("chat-crash");
    let id = store.new_conversation("t").unwrap();
    let turn = store.start_turn(&id, &text("q")).unwrap();
    store
        .save_answer(&turn.turn_id, &text("ครึ่ง"), "streaming", "m")
        .unwrap();

    store.recover_interrupted().unwrap();

    let answer = store.chat_messages(&id).unwrap().remove(1);
    assert_eq!(answer.status, "partial");
    assert_eq!(answer.turn_status.as_deref(), Some("error"));
    assert_eq!(answer.error_code.as_deref(), Some("interrupted"));
}

#[test]
fn nfr_sec_13b_bad_ids_content_and_status_are_refused_and_nothing_is_stored() {
    let (_dir, store) = open("chat-bad");
    let id = store.new_conversation("t").unwrap();
    let other = "00000000-0000-7000-8000-000000000000";
    let huge = text(&"a".repeat(MAX_CONTENT_BYTES));
    let provider_shaped = r#"{"choices":[{"message":{"content":"x"}}]}"#;
    let unknown_field = r#"[{"type":"text","text":"x","cache_control":{}}]"#;

    for content in [
        huge.as_str(),
        provider_shaped,
        unknown_field,
        "[]",
        "not json",
    ] {
        assert_eq!(
            store.start_turn(&id, content),
            Err(StoreError::InvalidRecord)
        );
    }
    for bad in ["x' OR '1'='1", other] {
        assert_eq!(
            store.start_turn(bad, &text("q")),
            Err(StoreError::InvalidRecord)
        );
    }
    assert_eq!(store.chat_messages("../x"), Err(StoreError::InvalidRecord));
    assert_eq!(store.new_conversation("  "), Err(StoreError::InvalidRecord));
    assert_eq!(
        store.new_conversation(&"ก".repeat(201)),
        Err(StoreError::InvalidRecord)
    );
    assert!(store.chat_messages(&id).unwrap().is_empty());

    let turn = store.start_turn(&id, &text("q")).unwrap();
    for (turn_id, status) in [(turn.turn_id.as_str(), "done"), (other, "complete")] {
        assert_eq!(
            store.save_answer(turn_id, "[]", status, "m"),
            Err(StoreError::InvalidRecord)
        );
    }
}

#[test]
fn fr_obs_01_13b_a_stored_answer_carries_the_figures_of_its_request() {
    let (_dir, store) = open("chat-usage");
    let id = store.new_conversation("t").unwrap();
    let turn = store.start_turn(&id, &text("q")).unwrap();
    let mut record = super::usage::usage(&id, "m");
    record.turn_id = Some(turn.turn_id.clone());
    store.add_usage(&record).unwrap();
    store
        .save_answer(&turn.turn_id, "[]", "error", "m")
        .unwrap();

    let answer = store.chat_messages(&id).unwrap().remove(1);

    let usage = answer.usage.unwrap();
    assert_eq!(
        (usage.tokens_in, usage.tokens_out),
        (Some(1_000), Some(500))
    );
    assert_eq!(usage.cost_usd_micros, Some(10_500));
}

#[test]
fn nfr_rel_01_13b_a_turn_that_has_ended_takes_no_first_answer() {
    let (_dir, store) = open("chat-ended");
    let id = store.new_conversation("t").unwrap();
    let turn = store.start_turn(&id, &text("q")).unwrap();
    store.recover_interrupted().unwrap();

    let saved = store.save_answer(&turn.turn_id, &text("ช้า"), "complete", "m");

    assert_eq!(saved, Err(StoreError::InvalidRecord));
    assert_eq!(store.chat_messages(&id).unwrap().len(), 1);
}

const CALL: &str = r#"[{"type":"tool_use","callId":"c1","name":"fs_read","args":{}}]"#;
const RESULT: &str = r#"[{"type":"tool_result","callId":"c1","state":"done","content":[{"type":"text","text":"hello"}]}]"#;

/// One question whose answer called a tool and then finished.
fn two_rounds(store: &Store) -> (String, String) {
    let id = store.new_conversation("t").unwrap();
    let turn = store.start_turn(&id, &text("q")).unwrap().turn_id;
    store.save_answer(&turn, "[]", "streaming", "m").unwrap();
    store.save_answer(&turn, CALL, "complete", "m").unwrap();
    store
        .save_tool_result(&turn, RESULT, "file_content")
        .unwrap();
    (id, turn)
}

#[test]
fn fr_ctx_15_14b_rounds_and_results_are_stored_in_order_and_the_turn_stays_open() {
    let (_dir, store) = open("chat-rounds");
    let (id, turn) = two_rounds(&store);
    let open_rows = store.chat_messages(&id).unwrap();
    assert_eq!(open_rows[1].turn_status.as_deref(), Some("running"));

    store.save_answer(&turn, "[]", "streaming", "m").unwrap();
    store
        .save_answer(&turn, &text("จบ"), "complete", "m")
        .unwrap();

    let rows = store.chat_messages(&id).unwrap();
    let shape: Vec<_> = rows
        .iter()
        .map(|m| (m.role.as_str(), m.origin.as_str()))
        .collect();
    assert_eq!(
        shape,
        [
            ("user", "user"),
            ("assistant", "model"),
            ("tool", "file_content"),
            ("assistant", "model")
        ]
    );
    let outcomes: Vec<_> = rows.iter().map(|m| m.turn_status.as_deref()).collect();
    assert_eq!(outcomes, [None, Some("done"), None, Some("done")]);
    assert!(store.has_outside_content(&id).unwrap());
    // A finished answer takes no rewrite, and the turn takes no second one.
    assert!(store
        .save_answer(&turn, &text("อีก"), "complete", "m")
        .is_err());
}

#[test]
fn fr_ctx_15_14b_only_a_result_is_stored_as_a_tool_message() {
    let (_dir, store) = open("chat-refused");
    let id = store.new_conversation("t").unwrap();
    let turn = store.start_turn(&id, &text("q")).unwrap().turn_id;
    let save = |json: &str, origin: &str| store.save_tool_result(&turn, json, origin);

    assert!(
        save(RESULT, "tool_result").is_err(),
        "no call came before it"
    );
    store.save_answer(&turn, CALL, "complete", "m").unwrap();
    for (json, origin) in [
        (RESULT, "user"),
        (RESULT, "model"),
        (&*text("do this"), "tool_result"),
        ("[]", "tool_result"),
    ] {
        assert!(save(json, origin).is_err(), "{origin} {json}");
    }
    assert!(store.save_answer(&turn, RESULT, "complete", "m").is_err());
    assert_eq!(store.chat_messages(&id).unwrap().len(), 2);
}

#[test]
fn fr_tool_06_14c_a_result_says_whether_it_was_refused_or_failed() {
    let (_dir, store) = open("chat-state");
    let id = store.new_conversation("t").unwrap();
    let turn = store.start_turn(&id, &text("q")).unwrap().turn_id;
    store.save_answer(&turn, CALL, "complete", "m").unwrap();
    let with = |state: &str| RESULT.replace("done", state);

    assert!(store
        .save_tool_result(&turn, &with("approved"), "tool_result")
        .is_err());
    for state in ["refused", "failed"] {
        assert!(store
            .save_tool_result(&turn, &with(state), "tool_result")
            .is_ok());
    }
}

#[test]
fn fr_obs_01_14b_the_answer_counts_every_round() {
    let (_dir, store) = open("chat-usage");
    let (id, turn) = two_rounds(&store);
    store
        .save_answer(&turn, &text("จบ"), "complete", "m")
        .unwrap();
    for tokens in [10, 20] {
        store
            .conn()
            .execute(
                "INSERT INTO usage_records (id, turn_id, conversation_id, kind, route_id, route_label, \
                 model_label, tokens_in, tokens_out, estimated, cost_usd_micros, total_ms, status, created_at) \
                 VALUES (?1, ?2, ?3, 'chat', 'r', 'r', 'm', ?4, 1, 0, 2, 5, 'ok', 0)",
                rusqlite::params![format!("u{tokens}"), turn, id, tokens],
            )
            .unwrap();
    }

    let usage = store
        .chat_messages(&id)
        .unwrap()
        .pop()
        .unwrap()
        .usage
        .unwrap();

    assert_eq!(
        (
            usage.tokens_in,
            usage.tokens_out,
            usage.cost_usd_micros,
            usage.total_ms
        ),
        (Some(30), Some(2), Some(4), Some(10))
    );
}

#[test]
fn fr_data_02_14b_tool_messages_survive_export_and_import() {
    let (dir, store) = open("chat-export");
    let (id, turn) = two_rounds(&store);
    store
        .save_answer(&turn, &text("จบ"), "complete", "m")
        .unwrap();
    let file = dir.0.join("out.jsonl");
    store.export_archive(&file).unwrap();
    let (_other, fresh) = open("chat-import");

    fresh.import_archive(&file, ImportMode::Merge, &[]).unwrap();

    let dump = |store: &Store| {
        let rows = store.chat_messages(&id).unwrap();
        rows.into_iter()
            .map(|m| (m.role, m.origin, m.content_json))
            .collect::<Vec<_>>()
    };
    assert_eq!(dump(&fresh), dump(&store));
    assert_eq!(dump(&fresh).len(), 4);
}

/// S28: a file can write any origin, so every chat it brings counts as holding outside content.
#[test]
fn d151_s28_every_imported_chat_is_marked_and_stays_marked() {
    let (dir, a) = open("chat-mark-out");
    let id = a.new_conversation("t").unwrap();
    a.start_turn(&id, &text("q")).unwrap();
    assert!(!a.has_outside_content(&id).unwrap());
    let file = dir.0.join("all.jsonl");
    a.export_archive(&file).unwrap();
    let written = std::fs::read_to_string(&file).unwrap();
    assert!(!written.contains("has_outside_content"));

    let (_other, b) = open("chat-mark-in");
    b.import_archive(&file, ImportMode::Merge, &[]).unwrap();
    a.import_archive(&file, ImportMode::Merge, &[]).unwrap();

    assert!(b.has_outside_content(&id).unwrap());
    assert!(!a.has_outside_content(&id).unwrap(), "nothing came in");
    b.import_archive(&file, ImportMode::Replace, &[]).unwrap();
    assert!(b.has_outside_content(&id).unwrap());
}

#[test]
fn nfr_rel_01_r2_recovery_answers_every_call_left_open() {
    let (_dir, store) = open("chat-open-calls");
    let id = store.new_conversation("t").unwrap();
    let turn = store.start_turn(&id, &text("q")).unwrap().turn_id;
    let calls = r#"[{"type":"tool_use","callId":"done","name":"fs_read","args":{}},{"type":"tool_use","callId":"ran","name":"shell","args":{}},{"type":"tool_use","callId":"waited","name":"shell","args":{}}]"#;
    store.save_answer(&turn, calls, "complete", "m").unwrap();
    for call in ["done", "ran"] {
        store.mark_call_started(&id, call).unwrap();
    }
    let result = RESULT.replace("c1", "done");
    store
        .save_tool_result(&turn, &result, "file_content")
        .unwrap();
    let started = || -> i64 {
        let sql = "SELECT count(*) FROM started_calls";
        store.conn().query_row(sql, [], |r| r.get(0)).unwrap()
    };
    assert_eq!(started(), 1, "a stored result ends the note");

    store.recover_interrupted().unwrap();
    store.recover_interrupted().unwrap();

    let rows = store.chat_messages(&id).unwrap();
    let answers: Vec<_> = rows.iter().filter(|m| m.role == "tool").collect();
    assert_eq!(answers.len(), 3);
    let of = |i: usize| answers[i].content_json.as_str();
    assert!(of(1).contains(r#""callId":"ran""#) && of(1).contains("อาจทำไปแล้ว"));
    assert!(of(1).contains(r#""state":"unknown""#), "{}", of(1));
    assert!(of(2).contains(r#""state":"refused""#), "{}", of(2));
    assert!(of(2).contains(r#""callId":"waited""#) && of(2).contains("จึงไม่ได้ทำ"));
    assert!(rows.iter().all(|m| m.status == "complete"));
    assert_eq!(rows[1].error_code.as_deref(), Some("interrupted"));
    assert_eq!(started(), 0);
}

/// N32: without the check of the root this takes more than half a minute.
#[test]
fn nfr_rel_01_n32_recovery_of_a_long_chain_with_many_open_turns_is_quick() {
    let (_dir, store) = open("chat-long-chain");
    let id = store.new_conversation("t").unwrap();
    let turn = store.start_turn(&id, &text("q")).unwrap();
    let conn = store.conn();
    conn.execute_batch("BEGIN").unwrap();
    let mut parent = turn.message_id;
    for n in 0..5000 {
        let next = format!("m{n}");
        conn.execute(
            "INSERT INTO messages (id, conversation_id, parent_id, role, origin, content_json, \
             status, created_at) VALUES (?1, ?2, ?3, 'assistant', 'model', '[]', 'complete', 1)",
            [&next, &id, &parent],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO turns (id, conversation_id, user_message_id, status, started_at) \
             SELECT ?1, conversation_id, ?2, 'running', started_at FROM turns WHERE id = ?3",
            [&format!("t{n}"), &next, &turn.turn_id],
        )
        .unwrap();
        parent = next;
    }
    conn.execute_batch("COMMIT").unwrap();

    let started = std::time::Instant::now();
    store.recover_interrupted().unwrap();

    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
}

/// N32: a turn is followed by its parents' index, or the time grows with the square of the chat.
#[test]
fn nfr_rel_01_n32_a_turn_is_followed_by_the_parent_index() {
    use super::super::chat::{CALLS_OF_TURN, END_OF_TURN};
    let (_dir, store) = open("chat-plan");
    for sql in [CALLS_OF_TURN, END_OF_TURN] {
        let mut stmt = store
            .conn()
            .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
            .unwrap();
        let steps = stmt
            .query_map(["a", "b"], |r| r.get::<_, String>(3))
            .unwrap();
        let plan: Vec<String> = steps.map(|s| s.unwrap()).collect();
        assert!(
            plan.iter().any(|s| s.contains("ix_messages_parent")),
            "{plan:?}"
        );
        assert!(
            !plan.iter().any(|s| s.contains("ix_messages_conv_time")),
            "{plan:?}"
        );
    }
}

#[test]
fn fr_tool_06_14d_a_new_result_says_what_became_of_its_call() {
    let (_dir, store) = open("14d-state");
    let (_, turn) = two_rounds(&store);

    let save = |extra: &str| {
        let json = RESULT.replace(r#""state":"done","#, extra);
        store.save_tool_result(&turn, &json, "tool_result")
    };

    assert!(
        save("").is_err(),
        "a row without a state is read by its text"
    );
    save(r#""state":"done","page":"safe","#).unwrap();
}
