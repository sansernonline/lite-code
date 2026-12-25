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
