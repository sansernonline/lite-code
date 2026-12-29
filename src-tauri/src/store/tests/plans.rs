use super::super::{ImportMode, PlanDoc};
use super::*;
use serde_json::{json, Value};
use std::path::Path;

const PLAN: &str = "# แผน\n## เป้าหมาย\nทดสอบ";

fn open(name: &str) -> (TempDir, Store) {
    let dir = TempDir::new(name);
    let store = Store::open(&dir.db(), &MemoryStore::default()).unwrap();
    (dir, store)
}

fn text(value: &str) -> String {
    json!([{ "type": "text", "text": value }]).to_string()
}

fn answer(store: &Store, turn: &TurnStarted, words: &str) {
    store
        .save_answer(&turn.turn_id, &text(words), "complete", "llama3")
        .unwrap();
}

fn latest(store: &Store, chat: &str) -> PlanDoc {
    let plans = store.plans(chat).unwrap();
    plans.into_iter().find(|p| p.is_latest).unwrap()
}

/// A chat whose model has written a plan.
fn planned(store: &Store) -> (String, PlanDoc) {
    let chat = store.new_conversation("งาน").unwrap();
    let turn = store.start_plan(&chat, &text("ขอแผน")).unwrap();
    answer(store, &turn, PLAN);
    store.save_plan(&store.plans(&chat).unwrap()[0].id).unwrap();
    let plan = latest(store, &chat);
    (chat, plan)
}

/// The next revision, from one comment.
fn revised(store: &Store, chat: &str, plan: &PlanDoc) -> PlanDoc {
    let comment = store.add_plan_comment(&plan.id, "ทดสอบ", "สั้นลง").unwrap();
    let turn = store
        .revise_plan(chat, &plan.id, &[comment.id], &text("ความเห็น"))
        .unwrap();
    answer(store, &turn, "# แผนใหม่");
    let newest = store.plans(chat).unwrap().pop().unwrap();
    store.save_plan(&newest.id).unwrap();
    latest(store, chat)
}

fn turn_count(store: &Store) -> i64 {
    let sql = "SELECT count(*) FROM turns";
    store.conn().query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn fr_ease_04_16e_a_planning_turn_is_known_from_the_database_after_a_reopen() {
    let dir = TempDir::new("plan-reopen");
    let secrets = MemoryStore::default();
    let (chat, turn) = {
        let store = Store::open(&dir.db(), &secrets).unwrap();
        let chat = store.new_conversation("งาน").unwrap();
        let turn = store.start_plan(&chat, &text("ขอแผน")).unwrap();
        (chat, turn)
    };

    let store = Store::open(&dir.db(), &secrets).unwrap();
    store.recover_interrupted().unwrap();

    let plans = store.plans(&chat).unwrap();
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].question_id, turn.message_id);
    assert_eq!((plans[0].body_md.as_str(), plans[0].is_latest), ("", false));
}

#[test]
fn fr_ease_04_16e_the_plan_is_the_text_of_the_turns_own_last_answer() {
    let (_dir, store) = open("plan-body");

    let (_, plan) = planned(&store);

    assert_eq!(plan.body_md, PLAN);
    assert_eq!((plan.rev, plan.status.as_str()), (1, "draft"));
}

#[test]
fn fr_ease_04_16e_an_unfinished_or_cut_answer_is_no_plan() {
    let (_dir, store) = open("plan-cut");
    for (status, code) in [("partial", None), ("complete", Some("max_tokens"))] {
        let chat = store.new_conversation("งาน").unwrap();
        let turn = store.start_plan(&chat, &text("ขอแผน")).unwrap();
        store
            .save_answer(&turn.turn_id, &text(PLAN), status, "llama3")
            .unwrap();
        let sql = "UPDATE turns SET error_code = ?2 WHERE id = ?1";
        store
            .conn()
            .execute(sql, rusqlite::params![turn.turn_id, code])
            .unwrap();

        let saved = store.save_plan(&store.plans(&chat).unwrap()[0].id);

        assert_eq!(saved, Err(StoreError::InvalidRecord), "{status}");
        assert_eq!(store.plans(&chat).unwrap()[0].body_md, "");
    }
}

#[test]
fn fr_ease_04_16e_a_plan_over_the_size_limit_is_refused() {
    let (_dir, store) = open("plan-size");
    let chat = store.new_conversation("งาน").unwrap();
    let turn = store.start_plan(&chat, &text("ขอแผน")).unwrap();
    answer(&store, &turn, &"ก".repeat(200_001));

    let saved = store.save_plan(&store.plans(&chat).unwrap()[0].id);

    assert_eq!(saved, Err(StoreError::InvalidRecord));
}

#[test]
fn fr_ease_04_16e_a_revision_is_a_new_row_and_marks_only_the_comments_it_carries() {
    let (_dir, store) = open("plan-revise");
    let (chat, first) = planned(&store);
    let sent = store.add_plan_comment(&first.id, "ก", "หนึ่ง").unwrap();
    let kept = store.add_plan_comment(&first.id, "ข", "สอง").unwrap();

    let turn = store
        .revise_plan(
            &chat,
            &first.id,
            std::slice::from_ref(&sent.id),
            &text("ความเห็น"),
        )
        .unwrap();

    // Not answered yet: the first plan and its comments are all still there.
    let before = latest(&store, &chat);
    assert_eq!(before.id, first.id);
    let marks: Vec<_> = before
        .comments
        .iter()
        .map(|c| c.sent_at.is_some())
        .collect();
    assert_eq!(marks, [true, false]);

    answer(&store, &turn, "# รุ่นสอง");
    let newest = store.plans(&chat).unwrap().pop().unwrap();
    store.save_plan(&newest.id).unwrap();

    let second = latest(&store, &chat);
    assert_ne!(second.id, first.id);
    assert_eq!(second.rev, 2);
    // A comment that was not sent goes on to the plan that can still take it.
    let left: Vec<_> = second.comments.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(left, [kept.id.as_str()]);
}

#[test]
fn fr_ease_04_16e_comments_survive_a_reopen_and_can_be_deleted() {
    let dir = TempDir::new("plan-comments");
    let secrets = MemoryStore::default();
    let chat = {
        let store = Store::open(&dir.db(), &secrets).unwrap();
        let (chat, plan) = planned(&store);
        store.add_plan_comment(&plan.id, "ทดสอบ", " สั้นลง ").unwrap();
        chat
    };

    let store = Store::open(&dir.db(), &secrets).unwrap();

    let comments = latest(&store, &chat).comments;
    assert_eq!(
        (comments[0].quote.as_str(), comments[0].text.as_str()),
        ("ทดสอบ", "สั้นลง")
    );
    store.delete_plan_comment(&comments[0].id).unwrap();
    assert!(latest(&store, &chat).comments.is_empty());
}

#[test]
fn fr_ease_04_16e_an_empty_or_endless_comment_is_refused() {
    let (_dir, store) = open("plan-comment-size");
    let (_, plan) = planned(&store);
    let (long_quote, long_text) = ("ก".repeat(2_001), "ก".repeat(4_001));

    for (quote, words) in [
        ("ก", "  "),
        ("", "ข"),
        (long_quote.as_str(), "ข"),
        ("ก", long_text.as_str()),
    ] {
        let added = store.add_plan_comment(&plan.id, quote, words);

        assert_eq!(added, Err(StoreError::InvalidRecord));
    }
}

#[test]
fn fr_ease_04_16e_a_plan_is_approved_once_and_its_turn_starts_with_it() {
    let (_dir, store) = open("plan-approve");
    let (chat, plan) = planned(&store);

    let turn = store
        .approve_plan(&chat, &plan.id, &text("ดำเนินการต่อ"))
        .unwrap();
    let again = store.approve_plan(&chat, &plan.id, &text("ดำเนินการต่อ"));

    assert_eq!(again, Err(StoreError::InvalidRecord));
    assert_eq!(turn_count(&store), 2);
    let approved = latest(&store, &chat);
    assert_eq!(approved.status, "approved");
    assert_eq!(approved.run_question_id, Some(turn.message_id));
    let comment = store.add_plan_comment(&plan.id, "ก", "ข");
    assert_eq!(comment, Err(StoreError::InvalidRecord));
}

#[test]
fn fr_ease_04_16e_an_old_revision_cannot_be_approved_or_revised() {
    let (_dir, store) = open("plan-old");
    let (chat, first) = planned(&store);
    let old = store.add_plan_comment(&first.id, "ก", "ข").unwrap();
    revised(&store, &chat, &first);
    let turns = turn_count(&store);

    let approved = store.approve_plan(&chat, &first.id, &text("ไป"));
    let again = store.revise_plan(&chat, &first.id, &[old.id], &text("ไป"));

    assert_eq!(approved, Err(StoreError::InvalidRecord));
    assert_eq!(again, Err(StoreError::InvalidRecord));
    assert_eq!(turn_count(&store), turns);
}

#[test]
fn fr_ease_04_16e_a_plan_of_another_chat_starts_nothing_here() {
    let (_dir, store) = open("plan-owner");
    let (chat, plan) = planned(&store);
    let (other, other_plan) = planned(&store);
    let comment = store.add_plan_comment(&other_plan.id, "ก", "ข").unwrap();
    let turns = turn_count(&store);

    let approved = store.approve_plan(&other, &plan.id, &text("ไป"));
    let revised = store.revise_plan(&chat, &plan.id, &[comment.id], &text("ไป"));

    assert_eq!(approved, Err(StoreError::InvalidRecord));
    assert_eq!(revised, Err(StoreError::InvalidRecord));
    assert_eq!(turn_count(&store), turns);
}

#[test]
fn fr_ease_04_16e_a_plan_with_comments_it_does_not_follow_is_not_approved() {
    let (_dir, store) = open("plan-unsettled");
    let (chat, plan) = planned(&store);
    let comment = store
        .add_plan_comment(&plan.id, "ก", "ห้ามแตะไฟล์ ข")
        .unwrap();
    let turns = turn_count(&store);

    let approved = store.approve_plan(&chat, &plan.id, &text("ไป"));

    assert_eq!(approved, Err(StoreError::InvalidRecord));
    assert_eq!(turn_count(&store), turns);
    store.delete_plan_comment(&comment.id).unwrap();
    store.approve_plan(&chat, &plan.id, &text("ไป")).unwrap();
}

#[test]
fn fr_ease_04_16e_a_comment_of_an_old_revision_stays_and_one_that_is_gone_is_no_error() {
    let (_dir, store) = open("plan-comment-old");
    let (chat, first) = planned(&store);
    revised(&store, &chat, &first);
    let old = store.plans(&chat).unwrap()[0].comments[0].id.clone();

    let deleted = store.delete_plan_comment(&old);

    assert_eq!(deleted, Err(StoreError::InvalidRecord));
    assert_eq!(store.plans(&chat).unwrap()[0].comments.len(), 1);
    store.delete_plan_comment("no-such-comment").unwrap();
}

#[test]
fn fr_ease_04_16e_the_newest_plan_is_the_latest_when_the_clock_went_back() {
    let (_dir, store) = open("plan-clock");
    let (chat, first) = planned(&store);
    let sql = "UPDATE plan_docs SET created_at = created_at + 86400000";
    store.conn().execute(sql, []).unwrap();

    let second = revised(&store, &chat, &first);

    assert_ne!(second.id, first.id);
    assert_eq!(second.rev, 2);
}

#[test]
fn fr_ease_04_16e_an_approval_whose_turn_never_began_is_a_draft_again() {
    let (_dir, store) = open("plan-not-begun");
    let (chat, plan) = planned(&store);
    let run = store.approve_plan(&chat, &plan.id, &text("ไป")).unwrap();
    store
        .save_answer(&run.turn_id, "[]", "error", "llama3")
        .unwrap();

    assert_eq!(latest(&store, &chat).status, "draft");
    let again = store.approve_plan(&chat, &plan.id, &text("ไป")).unwrap();

    // Words came this time, so it did begin, however it ends.
    store
        .save_answer(&again.turn_id, &text("เริ่ม"), "partial", "llama3")
        .unwrap();
    assert_eq!(latest(&store, &chat).status, "approved");
}

#[test]
fn fr_ease_04_16e_an_approval_the_app_closed_on_is_a_draft_after_the_reopen() {
    let (_dir, store) = open("plan-crash");
    let (chat, plan) = planned(&store);
    store.approve_plan(&chat, &plan.id, &text("ไป")).unwrap();

    store.recover_interrupted().unwrap();

    assert_eq!(latest(&store, &chat).status, "draft");
}

#[test]
fn fr_data_01_16e_plans_and_comments_go_with_their_chat() {
    let (_dir, store) = open("plan-delete");
    let (chat, first) = planned(&store);
    let plan = revised(&store, &chat, &first);
    store.approve_plan(&chat, &plan.id, &text("ไป")).unwrap();

    store
        .conn()
        .execute("DELETE FROM conversations WHERE id = ?1", [&chat])
        .unwrap();

    for table in ["plan_docs", "plan_comments"] {
        let sql = format!("SELECT count(*) FROM {table}");
        let left: i64 = store.conn().query_row(&sql, [], |r| r.get(0)).unwrap();
        assert_eq!(left, 0, "{table}");
    }
}

/// The lines of an export, each changed by `edit`; a line it drops is not counted.
fn edited(from: &Path, to: &Path, edit: impl Fn(&mut Value) -> bool) {
    let lines = std::fs::read_to_string(from).unwrap();
    let mut kept: Vec<Value> = lines
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    kept.retain_mut(|line| line["table"].is_null() || edit(line));
    let rows = kept.len() - 2;
    kept.last_mut().unwrap()["end"] = json!(rows);
    let text: String = kept.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(to, text).unwrap();
}

fn import(store: &Store, path: &Path, mode: ImportMode) -> Result<()> {
    store.import_archive(path, mode, &[]).map(|_| ())
}

#[test]
fn fr_data_02_16e_plans_come_back_and_a_file_from_before_them_still_imports() {
    let (dir, store) = open("plan-archive");
    let (chat, first) = planned(&store);
    let plan = revised(&store, &chat, &first);
    let run = store.approve_plan(&chat, &plan.id, &text("ไป")).unwrap();
    answer(&store, &run, "เสร็จ");
    let (file, old) = (dir.0.join("all.jsonl"), dir.0.join("old.jsonl"));
    store.export_archive(&file).unwrap();
    edited(&file, &old, |line| {
        !line["table"].as_str().unwrap().starts_with("plan_")
    });
    let (_dir_b, b) = open("plan-archive-b");
    let (_dir_c, c) = open("plan-archive-c");

    import(&b, &file, ImportMode::Merge).unwrap();
    import(&c, &old, ImportMode::Merge).unwrap();

    assert_eq!(b.plans(&chat).unwrap(), store.plans(&chat).unwrap());
    assert_eq!(latest(&b, &chat).status, "approved");
    assert_eq!(c.chat_messages(&chat).unwrap().len(), 6);
    assert!(c.plans(&chat).unwrap().is_empty());
}

#[test]
fn fr_data_02_16e_a_file_whose_plan_points_across_chats_is_refused() {
    let (dir, store) = open("plan-hostile");
    let (chat, _) = planned(&store);
    let (other, other_plan) = planned(&store);
    let run = store
        .approve_plan(&other, &other_plan.id, &text("ไป"))
        .unwrap();
    let (file, bad) = (dir.0.join("all.jsonl"), dir.0.join("bad.jsonl"));
    store.export_archive(&file).unwrap();

    for (column, value) in [
        ("conversation_id", other.as_str()),
        ("run_turn_id", run.turn_id.as_str()),
    ] {
        edited(&file, &bad, |line| {
            if line["table"] == "plan_docs" && line["row"]["conversation_id"] == chat.as_str() {
                line["row"][column] = json!(value);
                line["row"]["status"] = json!(if column == "run_turn_id" {
                    "approved"
                } else {
                    "draft"
                });
            }
            true
        });
        let (_dir_b, b) = open("plan-hostile-b");

        assert!(import(&b, &bad, ImportMode::Merge).is_err(), "{column}");
        assert_eq!(b.conversation_count().unwrap(), 0);
    }
}

#[test]
fn fr_data_02_16e_a_merge_adds_no_plan_or_comment_to_a_turn_that_is_already_here() {
    let (dir, store) = open("plan-merge");
    let (chat, plan) = planned(&store);
    store.add_plan_comment(&plan.id, "ก", "ข").unwrap();
    let file = dir.0.join("all.jsonl");
    store.export_archive(&file).unwrap();
    store
        .conn()
        .execute("DELETE FROM plan_comments", [])
        .unwrap();

    import(&store, &file, ImportMode::Merge).unwrap();
    assert!(latest(&store, &chat).comments.is_empty());

    store.conn().execute("DELETE FROM plan_docs", []).unwrap();
    import(&store, &file, ImportMode::Merge).unwrap();
    assert!(store.plans(&chat).unwrap().is_empty());
}
