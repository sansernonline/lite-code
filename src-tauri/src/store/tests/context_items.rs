use super::super::{ContextItem, NewCompaction, TraceInput};
use super::*;
use serde_json::json;

const REASON: &str = "ไม่มีเนื้อหาตรงกับคำถาม";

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

fn item(ref_id: &str, tokens: i64, reason: Option<&str>) -> ContextItem {
    ContextItem {
        item_type: "message".into(),
        ref_id: Some(ref_id.into()),
        category: "history".into(),
        tokens,
        included: reason.is_none(),
        exclusion_reason: reason.map(Into::into),
    }
}

struct Sent {
    dir: TempDir,
    keys: MemoryStore,
    store: Store,
    chat: String,
    first: TurnStarted,
    last: TurnStarted,
}

/// Two questions, and a third under way that is sent without the first one.
fn sent(name: &str) -> Sent {
    let dir = TempDir::new(name);
    let keys = MemoryStore::default();
    let store = Store::open(&dir.db(), &keys).unwrap();
    let chat = store.new_conversation("งาน").unwrap();
    let first = ask(&store, &chat, "ฐานข้อมูลใช้ password=placeholder นะ");
    let second = ask(&store, &chat, "สอง");
    let last = store.start_turn(&chat, &text("สาม")).unwrap();
    let items = vec![
        item(&second.message_id, 200, None),
        item(&last.message_id, 10, None),
        item(&first.message_id, 5_000, Some(REASON)),
    ];
    store.save_context_items(&last.turn_id, items).unwrap();
    Sent {
        dir,
        keys,
        store,
        chat,
        first,
        last,
    }
}

#[test]
fn fr_ctx_17_tc_ctx_019_what_was_sent_and_left_out_is_kept_with_its_reason_and_no_secret() {
    let s = sent("items-kept");

    let lists = s.store.context_lists(&s.last.turn_id).unwrap();

    let names: Vec<_> = lists.sent.iter().map(|i| (&*i.name, i.tokens)).collect();
    assert_eq!(names, [("สอง", 200), ("สาม", 10)]);
    assert_eq!(lists.dropped.len(), 1);
    let dropped = &lists.dropped[0];
    assert_eq!(dropped.item_ref.as_ref(), Some(&s.first.message_id));
    assert_eq!(dropped.tokens, 5_000);
    assert_eq!(dropped.reason.as_deref(), Some(REASON));
    assert!(dropped.name.starts_with("ฐานข้อมูลใช้"));
    assert!(!dropped.name.contains("placeholder"));
}

#[test]
fn fr_ctx_18_tc_ctx_020_an_item_brought_back_stays_so_after_the_app_is_opened_again() {
    let s = sent("items-restored");

    let back = s.store.restore_context_item(&s.chat, &s.first.message_id);

    let ledger = back.unwrap().ledger;
    assert_eq!((ledger[0].tokens, ledger[0].item_count), (5_210, 3));
    drop(s.store);
    let store = Store::open(&s.dir.db(), &s.keys).unwrap();
    let messages = store.chat_messages(&s.chat).unwrap();
    let restored: Vec<_> = messages.iter().filter(|m| m.is_restored).collect();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].id, s.first.message_id);
    let lists = store.context_lists(&s.last.turn_id).unwrap();
    assert!(lists.dropped[0].is_restored);
}

#[test]
fn fr_ctx_18_only_what_was_left_out_of_that_chat_can_be_brought_back() {
    let s = sent("items-refused");
    let other = s.store.new_conversation("อื่น").unwrap();

    let from_another = s.store.restore_context_item(&other, &s.first.message_id);
    let never_left_out = s.store.restore_context_item(&s.chat, &s.last.message_id);

    assert!(from_another.is_err());
    assert!(never_left_out.is_err());
    assert!(!s.store.chat_messages(&s.chat).unwrap()[0].is_restored);
}

#[test]
fn fr_ctx_18_items_are_of_the_chat_of_a_turn_under_way() {
    let s = sent("items-foreign");
    let other = s.store.new_conversation("อื่น").unwrap();
    let over = ask(&s.store, &other, "อื่น");
    let foreign = || vec![item(&over.message_id, 1, None)];

    assert!(s
        .store
        .save_context_items(&s.last.turn_id, foreign())
        .is_err());
    assert!(s
        .store
        .save_context_items(&over.turn_id, foreign())
        .is_err());
    let lists = s.store.context_lists(&s.last.turn_id).unwrap();
    assert_eq!(lists.sent.len(), 2);
}

#[test]
fn fr_ctx_18_a_summary_says_which_turns_it_was_made_without() {
    let s = sent("items-summary");
    let summary = NewCompaction {
        through_message_id: s.store.chat_messages(&s.chat).unwrap()[3].id.clone(),
        summary: "สรุป".into(),
        tokens_before: 9_000,
        tokens_after: 900,
        without: vec![s.first.message_id.clone()],
    };
    s.store.save_compaction(&s.last.turn_id, &summary).unwrap();
    let by_user = NewCompaction {
        without: vec![],
        ..summary
    };
    s.store.save_user_compaction(&s.chat, &by_user).unwrap();

    let kept = s.store.compactions(&s.chat).unwrap();

    assert_eq!(kept[0].without, [s.first.message_id]);
    assert!(kept[1].without.is_empty());
}

#[test]
fn fr_ctx_18_a_summary_knows_what_it_was_made_without_before_the_items_are_kept() {
    let s = sent("items-crash");
    end(&s.store, &s.last);
    let turn = s.store.start_turn(&s.chat, &text("สี่")).unwrap();
    let other = s.store.new_conversation("อื่น").unwrap();
    let foreign = ask(&s.store, &other, "อื่น").message_id;
    let summary = |without: &str| NewCompaction {
        through_message_id: s.store.chat_messages(&s.chat).unwrap()[3].id.clone(),
        summary: "สรุป".into(),
        tokens_before: 9_000,
        tokens_after: 900,
        without: vec![without.into()],
    };

    let refused = s.store.save_compaction(&turn.turn_id, &summary(&foreign));
    s.store
        .save_compaction(&turn.turn_id, &summary(&s.first.message_id))
        .unwrap();

    assert!(refused.is_err());
    let kept = s.store.compactions(&s.chat).unwrap();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].without, [s.first.message_id]);
}

#[test]
fn fr_ctx_18_a_turn_that_never_left_takes_no_list_from_the_one_that_went() {
    let s = sent("items-refused-send");
    let trace = |destinations: Vec<String>, status: &str| TraceInput {
        routing_rule: "r".into(),
        destinations,
        context: vec![],
        masking: vec![],
        status: status.into(),
        error_code: None,
    };
    end(&s.store, &s.last);
    let went = trace(vec!["host".into()], "done");
    s.store.save_turn_trace(&s.last.turn_id, &went).unwrap();
    let refused = ask_leaving_the_rest(&s.store, &s.chat);
    s.store
        .save_turn_trace(&refused.turn_id, &trace(vec![], "error"))
        .unwrap();

    let next = ask_leaving_the_rest(&s.store, &s.chat);
    s.store
        .save_turn_trace(&next.turn_id, &trace(vec![], "cancelled"))
        .unwrap();

    let lists = s.store.context_lists(&s.last.turn_id).unwrap();
    assert_eq!((lists.sent.len(), lists.dropped.len()), (2, 1));
}

fn rows(store: &Store) -> i64 {
    store
        .conn()
        .query_row("SELECT count(*) FROM context_items", [], |r| r.get(0))
        .unwrap()
}

/// Asks once more and leaves out everything but the newest turn.
fn ask_leaving_the_rest(store: &Store, chat: &str) -> TurnStarted {
    let messages = store.chat_messages(chat).unwrap();
    let older: Vec<_> = messages.iter().filter(|m| m.role == "user").collect();
    let turn = store.start_turn(chat, &text("ถาม")).unwrap();
    let mut items: Vec<_> = older
        .iter()
        .map(|m| item(&m.id, 100, Some(REASON)))
        .collect();
    items.push(item(&turn.message_id, 10, None));
    store.save_context_items(&turn.turn_id, items).unwrap();
    turn
}

fn end(store: &Store, turn: &TurnStarted) {
    store
        .save_answer(&turn.turn_id, &text("ตอบ"), "complete", "A")
        .unwrap();
}

#[test]
fn fr_ctx_18_rows_grow_with_the_turns_and_not_with_their_square() {
    let s = sent("items-many");
    end(&s.store, &s.last);

    for _ in 0..60 {
        let turn = ask_leaving_the_rest(&s.store, &s.chat);
        end(&s.store, &turn);
    }

    // The latest turn's 63 and at most one of each before it; without thinning out there are 2,000.
    assert!(rows(&s.store) <= 126, "{} rows", rows(&s.store));
    let lists = s.store.context_lists(&s.last.turn_id).unwrap();
    assert!(lists.sent.is_empty());
    let messages = s.store.chat_messages(&s.chat).unwrap();
    let with_cuts = messages.iter().filter(|m| m.has_cut).count();
    assert_eq!(with_cuts, 61);
}

#[test]
fn fr_ctx_18_a_later_turn_takes_away_no_restore_and_nothing_a_summary_needs() {
    let s = sent("items-needed");
    let through = s.store.chat_messages(&s.chat).unwrap()[3].id.clone();
    let summary = NewCompaction {
        through_message_id: through,
        summary: "สรุป".into(),
        tokens_before: 9_000,
        tokens_after: 900,
        without: vec![s.first.message_id.clone()],
    };
    s.store.save_compaction(&s.last.turn_id, &summary).unwrap();
    end(&s.store, &s.last);
    let next = ask_leaving_the_rest(&s.store, &s.chat);
    let second = s.store.chat_messages(&s.chat).unwrap()[2].id.clone();
    s.store.restore_context_item(&s.chat, &second).unwrap();
    end(&s.store, &next);
    let other = s.store.new_conversation("อื่น").unwrap();
    let elsewhere = ask_leaving_the_rest(&s.store, &other);

    end(&s.store, &ask_leaving_the_rest(&s.store, &s.chat));

    let kept = s.store.compactions(&s.chat).unwrap();
    assert_eq!(kept[0].without, [s.first.message_id]);
    let messages = s.store.chat_messages(&s.chat).unwrap();
    assert!(messages.iter().any(|m| m.id == second && m.is_restored));
    let lists = s.store.context_lists(&elsewhere.turn_id).unwrap();
    assert_eq!(lists.sent.len(), 1);
}
