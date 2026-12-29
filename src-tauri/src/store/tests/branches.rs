use super::super::{ChatMessage, ImportMode};
use super::*;
use serde_json::json;

fn open(name: &str) -> (TempDir, Store) {
    let dir = TempDir::new(name);
    let store = Store::open(&dir.db(), &MemoryStore::default()).unwrap();
    (dir, store)
}

fn text(value: &str) -> String {
    json!([{ "type": "text", "text": value }]).to_string()
}

fn answer(store: &Store, turn: &TurnStarted, words: &str, model: &str) {
    store
        .save_answer(&turn.turn_id, &text(words), "complete", model)
        .unwrap();
}

fn ask(store: &Store, chat: &str, question: &str, words: &str) -> TurnStarted {
    let turn = store.start_turn(chat, &text(question)).unwrap();
    answer(store, &turn, words, "A");
    turn
}

fn words(message: &ChatMessage) -> String {
    let blocks: serde_json::Value = serde_json::from_str(&message.content_json).unwrap();
    blocks[0]["text"].as_str().unwrap_or("").to_string()
}

fn shown(store: &Store, chat: &str) -> Vec<String> {
    store
        .chat_messages(chat)
        .unwrap()
        .iter()
        .map(words)
        .collect()
}

/// `[index, count]` of a question's branch.
fn place(store: &Store, chat: &str, question: &str) -> Option<[i64; 2]> {
    let messages = store.chat_messages(chat).unwrap();
    let message = messages.into_iter().find(|m| m.id == question).unwrap();
    message.branch.map(|b| [b.index, b.count])
}

#[test]
fn fr_ctx_13_tc_ctx_014_a_second_answer_is_a_sibling_and_either_can_be_gone_on_from() {
    let (_dir, store) = open("branch");
    let chat = store.new_conversation("งาน").unwrap();
    let first = ask(&store, &chat, "ถาม", "ตอบ A");
    ask(&store, &chat, "ต่อ", "ตอบต่อ A");

    let again = store.regenerate(&chat, &first.message_id).unwrap();
    answer(&store, &again, "ตอบ B", "B");

    assert_eq!(shown(&store, &chat), ["ถาม", "ตอบ B"]);
    assert_eq!(place(&store, &chat, &again.message_id), Some([2, 2]));
    let messages = store.chat_messages(&chat).unwrap();
    assert_eq!(messages[1].model_label.as_deref(), Some("B"));
    let branch = messages[0].branch.clone().unwrap();
    assert_eq!(branch.previous_id.as_ref(), Some(&first.message_id));
    assert_eq!(branch.next_id, None);

    ask(&store, &chat, "ต่อ B", "ตอบต่อ B");
    store.switch_branch(&chat, &first.message_id).unwrap();
    assert_eq!(shown(&store, &chat), ["ถาม", "ตอบ A", "ต่อ", "ตอบต่อ A"]);
    ask(&store, &chat, "สาม", "ตอบสาม");
    store.switch_branch(&chat, &again.message_id).unwrap();
    assert_eq!(shown(&store, &chat), ["ถาม", "ตอบ B", "ต่อ B", "ตอบต่อ B"]);
    store.switch_branch(&chat, &first.message_id).unwrap();
    assert_eq!(shown(&store, &chat).last().unwrap(), "ตอบสาม");
    // Nothing left the raw log.
    assert_eq!(store.raw_log(&chat).unwrap().len(), 10);
}

#[test]
fn fr_ctx_13_tc_ctx_044_an_answer_that_failed_makes_no_branch_and_leaves_the_chat_as_it_was() {
    let (_dir, store) = open("branch-failed");
    let chat = store.new_conversation("งาน").unwrap();
    let first = ask(&store, &chat, "ถาม", "ตอบ A");
    ask(&store, &chat, "ต่อ", "ตอบต่อ");

    let again = store.regenerate(&chat, &first.message_id).unwrap();
    // While it is being made the chat is where it will be.
    assert_eq!(shown(&store, &chat), ["ถาม"]);
    store
        .save_answer(&again.turn_id, "[]", "error", "B")
        .unwrap();

    assert_eq!(shown(&store, &chat), ["ถาม", "ตอบ A", "ต่อ", "ตอบต่อ"]);
    assert_eq!(place(&store, &chat, &first.message_id), None);
    assert!(store.switch_branch(&chat, &again.message_id).is_err());

    // One that was cut after some words is an answer.
    let third = store.regenerate(&chat, &first.message_id).unwrap();
    store
        .save_answer(&third.turn_id, &text("ครึ่ง"), "partial", "B")
        .unwrap();
    assert_eq!(place(&store, &chat, &third.message_id), Some([2, 2]));
}

#[test]
fn fr_ctx_13_tc_ctx_044_failures_after_a_switch_leave_the_chosen_answer_shown() {
    let (_dir, store) = open("branch-switch-failed");
    let chat = store.new_conversation("งาน").unwrap();
    let first = ask(&store, &chat, "ถาม", "1");
    let second = store.regenerate(&chat, &first.message_id).unwrap();
    answer(&store, &second, "2", "B");
    for words in ["3", "4"] {
        let next = store
            .regenerate(&chat, &first.message_id)
            .unwrap_or_else(|_| {
                store.switch_branch(&chat, &first.message_id).unwrap();
                store.regenerate(&chat, &first.message_id).unwrap()
            });
        answer(&store, &next, words, "C");
    }
    store.switch_branch(&chat, &second.message_id).unwrap();

    for _ in 0..4 {
        let failed = store.regenerate(&chat, &second.message_id).unwrap();
        store
            .save_answer(&failed.turn_id, "[]", "error", "B")
            .unwrap();
        assert_eq!(shown(&store, &chat), ["ถาม", "2"]);
    }
}

#[test]
fn fr_ctx_13_a_branch_of_a_branch_stays_in_one_group_and_nested_ones_go_with_their_parent() {
    let (_dir, store) = open("branch-nested");
    let chat = store.new_conversation("งาน").unwrap();
    let first = ask(&store, &chat, "ถาม", "1");
    let second = store.regenerate(&chat, &first.message_id).unwrap();
    answer(&store, &second, "2", "B");
    let third = store.regenerate(&chat, &second.message_id).unwrap();
    answer(&store, &third, "3", "C");
    assert_eq!(place(&store, &chat, &third.message_id), Some([3, 3]));

    let below = ask(&store, &chat, "ล่าง", "ล่าง 1");
    let below_again = store.regenerate(&chat, &below.message_id).unwrap();
    answer(&store, &below_again, "ล่าง 2", "B");
    store.switch_branch(&chat, &second.message_id).unwrap();
    assert_eq!(shown(&store, &chat), ["ถาม", "2"]);
    store.switch_branch(&chat, &third.message_id).unwrap();
    assert_eq!(shown(&store, &chat), ["ถาม", "3", "ล่าง", "ล่าง 2"]);
}

#[test]
fn fr_ctx_13_only_a_settled_question_of_this_chat_can_be_answered_again() {
    let (_dir, store) = open("branch-refused");
    let chat = store.new_conversation("งาน").unwrap();
    let other = store.new_conversation("อื่น").unwrap();
    let first = ask(&store, &chat, "ถาม", "ตอบ");
    let answer_id = store.chat_messages(&chat).unwrap()[1].id.clone();

    assert!(store.regenerate(&other, &first.message_id).is_err());
    assert!(store.switch_branch(&other, &first.message_id).is_err());
    assert!(store.regenerate(&chat, &answer_id).is_err());

    let plan = store.start_plan(&chat, &text("ขอแผน")).unwrap();
    assert!(store.regenerate(&chat, &first.message_id).is_err());
    answer(&store, &plan, "# แผน\n## เป้าหมาย\nทดสอบ", "A");
    assert!(store.regenerate(&chat, &plan.message_id).is_err());

    // The plan was made on the branch that is no longer shown.
    let again = store.regenerate(&chat, &first.message_id).unwrap();
    answer(&store, &again, "ใหม่", "B");
    assert!(store.plans(&chat).unwrap().is_empty());
}

#[test]
fn fr_ctx_13_a_regeneration_the_app_closed_on_is_not_shown_after_a_reopen() {
    let dir = TempDir::new("branch-reopen");
    let secrets = MemoryStore::default();
    let chat = {
        let store = Store::open(&dir.db(), &secrets).unwrap();
        let chat = store.new_conversation("งาน").unwrap();
        let first = ask(&store, &chat, "ถาม", "ตอบ A");
        store.regenerate(&chat, &first.message_id).unwrap();
        chat
    };
    let store = Store::open(&dir.db(), &secrets).unwrap();
    store.recover_interrupted().unwrap();
    assert_eq!(shown(&store, &chat), ["ถาม", "ตอบ A"]);
}

#[test]
fn fr_ctx_13_fr_data_02_branches_come_back_from_a_file_and_hide_nothing_they_do_not_stand_beside() {
    let (dir, store) = open("branch-export");
    let chat = store.new_conversation("งาน").unwrap();
    let first = ask(&store, &chat, "ถาม", "A");
    let again = store.regenerate(&chat, &first.message_id).unwrap();
    answer(&store, &again, "B", "B");
    let later = ask(&store, &chat, "ต่อ", "ตอบต่อ");
    // As a changed file would have it: another place in the chat, and a number at the very top.
    let sql = "INSERT INTO message_branches VALUES (?1, ?2, 9223372036854775807)";
    let place_of = [&later.message_id, &first.message_id];
    store.conn().execute(sql, place_of).unwrap();
    let sql = "UPDATE message_branches SET chosen_seq = 9223372036854775807 WHERE message_id = ?1";
    store.conn().execute(sql, [&again.message_id]).unwrap();
    let file = dir.db().with_extension("jsonl");
    store.export_archive(&file).unwrap();

    let (_into, copy) = open("branch-import");
    copy.import_archive(&file, ImportMode::Merge, &[]).unwrap();
    assert_eq!(shown(&copy, &chat), ["ถาม", "B", "ต่อ", "ตอบต่อ"]);
    copy.switch_branch(&chat, &first.message_id).unwrap();
    assert_eq!(shown(&copy, &chat), ["ถาม", "A"]);

    // A row for a message that is here already is left out.
    let (_dir, here) = open("branch-merge");
    here.import_archive(&file, ImportMode::Merge, &[]).unwrap();
    here.conn()
        .execute("DELETE FROM message_branches", [])
        .unwrap();
    here.import_archive(&file, ImportMode::Merge, &[]).unwrap();
    let sql = "SELECT count(*) FROM message_branches";
    let count: i64 = here.conn().query_row(sql, [], |r| r.get(0)).unwrap();
    assert_eq!(count, 0);
}
