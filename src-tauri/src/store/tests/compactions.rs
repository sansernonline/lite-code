use super::super::{NewCompaction, TurnCompaction};
use super::*;
use serde_json::json;

fn text(value: &str) -> String {
    json!([{ "type": "text", "text": value }]).to_string()
}

fn ask(store: &Store, chat: &str, question: &str) -> TurnStarted {
    let turn = store.start_turn(chat, &text(question)).unwrap();
    store
        .save_answer(&turn.turn_id, &text("ตอบ"), "complete", "A")
        .unwrap();
    turn
}

fn summary_through(message_id: &str) -> NewCompaction {
    NewCompaction {
        through_message_id: message_id.into(),
        summary: "สรุป".into(),
        tokens_before: 150_000,
        tokens_after: 9_000,
    }
}

fn open(name: &str) -> (TempDir, Store, String) {
    let dir = TempDir::new(name);
    let store = Store::open(&dir.db(), &MemoryStore::default()).unwrap();
    let chat = store.new_conversation("งาน").unwrap();
    (dir, store, chat)
}

#[test]
fn fr_ctx_03_04_tc_ctx_003_032_a_summary_is_kept_beside_messages_that_stay_whole() {
    let (_dir, store, chat) = open("compaction");
    ask(&store, &chat, "หนึ่ง");
    ask(&store, &chat, "สอง");
    let before = store.chat_messages(&chat).unwrap();
    let through = before[1].id.clone();

    let turn = store.start_turn(&chat, &text("สาม")).unwrap();
    let id = store
        .save_compaction(&turn.turn_id, &summary_through(&through))
        .unwrap();

    let kept = store.compactions(&chat).unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!((&kept[0].id, kept[0].message_count), (&id, 2));
    assert_eq!(kept[0].through_message_id, through);
    let after = store.chat_messages(&chat).unwrap();
    assert_eq!(after[..4], before[..]);
    let expected = TurnCompaction {
        id: id.clone(),
        message_count: 2,
    };
    assert_eq!(after[4].compaction, Some(expected.clone()));

    store
        .save_answer(&turn.turn_id, &text("ตอบ"), "complete", "B")
        .unwrap();
    let next = store.start_turn(&chat, &text("สี่")).unwrap();
    store.use_compaction(&next.turn_id, &id).unwrap();
    let last = store.chat_messages(&chat).unwrap().pop().unwrap();
    assert_eq!(last.compaction, Some(expected));
}

#[test]
fn fr_ctx_03_a_summary_stands_only_for_earlier_messages_shown_in_its_own_chat() {
    let (_dir, store, chat) = open("compaction-refused");
    let first = ask(&store, &chat, "หนึ่ง");
    let hidden = store.chat_messages(&chat).unwrap()[1].id.clone();
    let other = store.new_conversation("อื่น").unwrap();
    let foreign = ask(&store, &other, "อื่น");
    let again = store.regenerate(&chat, &first.message_id).unwrap();
    store
        .save_answer(&again.turn_id, &text("ใหม่"), "complete", "B")
        .unwrap();

    // The turn is over.
    let through = summary_through(&again.message_id);
    assert!(store.save_compaction(&again.turn_id, &through).is_err());

    let turn = store.start_turn(&chat, &text("สอง")).unwrap();
    for id in [&hidden, &foreign.message_id, &turn.message_id] {
        assert!(store
            .save_compaction(&turn.turn_id, &summary_through(id))
            .is_err());
    }
    let mut empty = through.clone();
    empty.summary = " ".into();
    assert!(store.save_compaction(&turn.turn_id, &empty).is_err());
    let id = store.save_compaction(&turn.turn_id, &through).unwrap();

    let elsewhere = store.start_turn(&other, &text("สอง")).unwrap();
    assert!(store.use_compaction(&elsewhere.turn_id, &id).is_err());
}

#[test]
fn fr_ctx_03_a_turn_stopped_while_summing_up_does_not_look_sent() {
    let (_dir, store, chat) = open("compaction-stopped");
    let turn = store.start_turn(&chat, &text("หนึ่ง")).unwrap();
    let mut record = super::usage::usage(&chat, "A");
    record.kind = "summary".into();
    record.turn_id = Some(turn.turn_id.clone());
    store.add_usage(&record).unwrap();
    store
        .save_answer(&turn.turn_id, "[]", "partial", "B")
        .unwrap();

    let answer = store.chat_messages(&chat).unwrap().pop().unwrap();
    assert_eq!(answer.usage, None);
}
