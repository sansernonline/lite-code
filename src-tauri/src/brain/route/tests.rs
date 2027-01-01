use super::super::tests::{asked, sent_user, Fake, Rig, CHAT};
use super::*;
use crate::providers::tests::{answer, Server};
use crate::store::{BrainStats, Category, NewMemory, NewUsage, Tier};
use std::time::Duration;

const QUESTION: &str = r#"{"intent":"question"}"#;
const SURE: &str = r#"{"covered":true,"refs":[1],"sure":0.94}"#;
const ASKS: &str = "โปรเจกต์นี้ใช้ฐานข้อมูลอะไร";
const FACT: &str = "โปรเจกต์นี้ใช้ PostgreSQL 16";

/// A runtime that says `intent` to the first prompt and `route` to the second.
fn rig_with(
    name: &str,
    intent: &'static str,
    route: &'static str,
    wait: Duration,
) -> (Server, Rig) {
    let server = Server::route(move |request, stream| {
        let is_route = request.contains("brain_route");
        if is_route {
            std::thread::sleep(wait);
        }
        let fake = Fake {
            content: if is_route { route } else { intent }.into(),
            ..Fake::default()
        };
        let (status, body) = fake.reply(request);
        answer(status, "", &body)(stream);
    });
    let rig = Rig::new(name, &server.url);
    remember(&rig, FACT);
    rig.set(json!({ "answerMin": 0.8 })).unwrap();
    (server, rig)
}

fn rig(name: &str, route: &'static str) -> (Server, Rig) {
    rig_with(name, QUESTION, route, Duration::ZERO)
}

fn remember(rig: &Rig, text: &str) {
    let note = NewMemory {
        tier: Tier::Session,
        category: Category::Goal,
        text: text.into(),
    };
    let store = locked(&rig.store);
    store.add_memory(Some(&rig.conversation), &note).unwrap();
}

const ANSWER: &str = r#"[{"type":"text","text":"เสร็จแล้ว"}]"#;
const UNPRICED: LargeModel = priced(1000, None);

/// Output costs five times as much as input.
const fn priced(tokens_in: i64, price: Option<i64>) -> LargeModel {
    LargeModel {
        tokens_in,
        price_in_micros: price,
        price_out_micros: match price {
            Some(price) => Some(price * 5),
            None => None,
        },
    }
}

fn step(rig: &Rig, turn: &str) -> Option<LocalAnswer> {
    step_for(rig, turn, &UNPRICED)
}

fn step_for(rig: &Rig, turn: &str, large: &LargeModel) -> Option<LocalAnswer> {
    let answer = answer_here(&rig.store, &rig.secrets, &rig.brain, turn, large);
    tauri::async_runtime::block_on(answer).unwrap().0
}

fn classify(rig: &Rig, turn: &str) {
    let run = super::super::run(&rig.store, &rig.secrets, &rig.brain, turn, false);
    tauri::async_runtime::block_on(run).unwrap();
}

/// Both steps of a new turn.
fn ask(rig: &Rig, text: &str) -> (String, Option<LocalAnswer>) {
    let turn = rig.turn(text);
    classify(rig, &turn);
    let answer = step(rig, &turn);
    (turn, answer)
}

fn stored(rig: &Rig, turn: &str) -> BrainRoute {
    let made = locked(&rig.store).brain_decision(turn).unwrap().unwrap();
    made.route
}

#[test]
fn fr_brain_13_tc_brain_016_a_fact_from_memory_answers_and_is_labelled() {
    let (server, rig) = rig("route-sure", SURE);

    let (turn, answer) = ask(&rig, ASKS);

    let answer = answer.unwrap();
    assert!(answer.text.contains(FACT), "{}", answer.text);
    assert_eq!((answer.confidence, answer.min), (0.94, 0.8));
    let rows = locked(&rig.store).chat_messages(&rig.conversation).unwrap();
    let [_, reply] = &rows[..] else {
        panic!("{rows:?}")
    };
    assert_eq!(reply.model_label.as_deref(), Some("Mini Brain"));
    assert_eq!(reply.status, "complete");
    assert_eq!(reply.turn_status.as_deref(), Some("done"));
    let shown = reply.brain_answer.as_ref().unwrap();
    assert_eq!(shown.confidence, 0.94);
    assert!(rows[0].brain_answer.is_none());
    assert!(stored(&rig, &turn).is_answered);
    let requests = server.requests();
    let sent = requests.iter().rfind(|r| r.starts_with(CHAT)).unwrap();
    assert_eq!(
        sent_user(sent)["known_facts"],
        json!([{ "ref": 1, "text": FACT }])
    );
    // Free, and counted once for each step.
    let usage = rig.brain_usage();
    assert_eq!(usage.len(), 2);
    assert!(usage.iter().all(|(cost, _)| *cost == Some(0)));
    // A turn that is over is not looked at again.
    assert_eq!(step(&rig, &turn), None);
}

#[test]
fn fr_brain_13_the_answer_takes_the_place_the_app_kept_for_it() {
    let (_server, rig) = rig("route-place", SURE);
    let turn = rig.turn(ASKS);
    let place = |status| locked(&rig.store).save_answer(&turn, "[]", status, "large");
    place("streaming").unwrap();
    classify(&rig, &turn);

    let answer = step(&rig, &turn).unwrap();

    let rows = locked(&rig.store).chat_messages(&rig.conversation).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows[1].content_json.contains(FACT));
    assert_eq!(rows[1].model_label.as_deref(), Some("Mini Brain"));
    assert_eq!(rows[1].turn_status.as_deref(), Some("done"));
    assert!(answer.text.contains(FACT));
    // Nothing writes over it.
    assert!(place("complete").is_err());
}

#[test]
fn fr_brain_13_tc_brain_017_below_the_threshold_the_large_model_is_asked() {
    let (_server, rig) = rig("route-unsure", SURE);
    rig.set(json!({ "answerMin": 0.95 })).unwrap();

    let (turn, answer) = ask(&rig, ASKS);

    assert_eq!(answer, None);
    let made = stored(&rig, &turn);
    assert!(!made.is_answered);
    assert_eq!((made.confidence, made.min), (Some(0.94), Some(0.95)));
    let store = locked(&rig.store);
    assert_eq!(store.chat_messages(&rig.conversation).unwrap().len(), 1);
    assert!(store.brain_turn(&turn).unwrap().is_running);
}

#[test]
fn fr_brain_13_tc_brain_017_what_is_not_one_known_fact_goes_on() {
    for (at, route) in [
        r#"{"covered":false,"refs":[],"sure":0.99}"#,
        r#"{"covered":true,"refs":[],"sure":0.99}"#,
        r#"{"covered":true,"refs":[1,2],"sure":0.99}"#,
    ]
    .into_iter()
    .enumerate()
    {
        let (_server, rig) = rig(&format!("route-no{at}"), route);
        remember(&rig, "งบ 50,000 บาท");

        let (turn, answer) = ask(&rig, ASKS);

        assert_eq!(answer, None, "{route}");
        assert_eq!(stored(&rig, &turn).reason, None, "{route}");
    }
}

#[test]
fn fr_brain_04_tc_brain_027_an_answer_off_the_schema_sends_the_question_on() {
    for (at, route) in [
        "PostgreSQL",
        r#"{"covered":true,"refs":[2],"sure":0.99}"#,
        r#"{"covered":true,"refs":[0],"sure":0.99}"#,
        r#"{"covered":true,"refs":[1],"sure":7}"#,
        r#"{"covered":true,"refs":[1],"sure":0.99,"answer":"MySQL"}"#,
        r#"{"covered":true,"refs":[1]}"#,
    ]
    .into_iter()
    .enumerate()
    {
        let (_server, rig) = rig(&format!("route-off{at}"), route);

        let (turn, answer) = ask(&rig, ASKS);

        assert_eq!(answer, None, "{route}");
        let made = stored(&rig, &turn);
        assert_eq!(made.reason.as_deref(), Some("off_schema"), "{route}");
        assert!(locked(&rig.store).brain_turn(&turn).unwrap().is_running);
    }
}

#[test]
fn fr_brain_13_what_no_stored_line_can_answer_is_not_asked() {
    let (server, rig) = rig("route-words", SURE);
    for text in [
        "ทำไมถึงเลือก PostgreSQL",
        "เหลือเวลาอีกกี่วันก่อนส่งงาน",
        "ใช้งบไปแล้วเท่าไร",
        "How do I change the API port?",
        "Is 10 pages too long?",
        "How many tests fail right now?",
        "รหัสผ่านฐานข้อมูลคืออะไร",
        "",
    ] {
        assert!(!is_worth_asking(text), "{text}");
    }
    for text in [
        ASKS,
        "How long can the report be?",
        "Where are the files kept?",
    ] {
        assert!(is_worth_asking(text), "{text}");
    }

    let (turn, answer) = ask(&rig, "ทำไมถึงเลือก PostgreSQL");

    assert_eq!(answer, None);
    assert_eq!(asked(&server, CHAT), 1);
    assert_eq!(stored(&rig, &turn).took_ms, None);
}

#[test]
fn fr_brain_13_only_a_question_with_something_remembered_is_looked_at() {
    let (server, rig) = rig_with(
        "route-edit",
        r#"{"intent":"code_edit"}"#,
        SURE,
        Duration::ZERO,
    );
    assert_eq!(ask(&rig, ASKS).1, None);
    assert_eq!(asked(&server, CHAT), 1);

    let (server, rig) = self::rig("route-empty", SURE);
    let other = locked(&rig.store).new_conversation("other").unwrap();
    let content = json!([{ "type": "text", "text": ASKS }]).to_string();
    let turn = locked(&rig.store).start_turn(&other, &content).unwrap();
    classify(&rig, &turn.turn_id);
    // The fact belongs to the first chat.
    assert_eq!(step(&rig, &turn.turn_id), None);
    assert_eq!(asked(&server, CHAT), 1);
}

#[test]
fn fr_brain_13_words_chosen_instead_of_the_typed_ones_are_not_answered_here() {
    let (server, rig) = self::rig("route-chosen", SURE);
    let turn = rig.turn(ASKS);
    classify(&rig, &turn);
    let sql = "UPDATE brain_decisions SET rewritten_text = 'other', rewrite_result = 'accepted'";
    locked(&rig.store).conn().execute(sql, []).unwrap();

    assert_eq!(step(&rig, &turn), None);
    assert_eq!(asked(&server, CHAT), 1);
}

#[test]
fn fr_brain_13_what_is_switched_off_answers_nothing() {
    let (server, rig) = rig("route-off-item", SURE);
    {
        let store = locked(&rig.store);
        let sql = "UPDATE memory_items SET enabled = 0";
        store.conn().execute(sql, []).unwrap();
    }
    assert_eq!(ask(&rig, ASKS).1, None);
    assert_eq!(asked(&server, CHAT), 1);

    let (server, rig) = self::rig("route-off-chat", SURE);
    let turn = rig.turn(ASKS);
    classify(&rig, &turn);
    locked(&rig.store)
        .save_chat_brain_enabled(&rig.conversation, Some(false))
        .unwrap();
    assert_eq!(step(&rig, &turn), None);
    assert_eq!(asked(&server, CHAT), 1);
}

#[test]
fn fr_brain_13_what_came_from_a_file_answers_nothing() {
    let (server, rig) = rig("route-file", SURE);
    {
        let store = locked(&rig.store);
        let sql = "UPDATE memory_items SET is_from_file = 1";
        store.conn().execute(sql, []).unwrap();
    }

    assert_eq!(ask(&rig, ASKS).1, None);
    assert_eq!(asked(&server, CHAT), 1);
}

#[test]
fn fr_brain_08_two_slow_answers_in_a_row_end_the_waiting() {
    let (server, rig) = rig_with("route-slow", QUESTION, SURE, Duration::from_millis(900));
    rig.set(json!({ "timeoutMs": 500 })).unwrap();

    for _ in 0..3 {
        let (turn, answer) = ask(&rig, ASKS);
        assert_eq!(answer, None);
        let content = json!([{ "type": "text", "text": "ครับ" }]).to_string();
        let store = locked(&rig.store);
        store.save_answer(&turn, &content, "complete", "m").unwrap();
    }

    let requests = server.requests();
    let count = requests.iter().filter(|r| r.contains("brain_route"));
    assert_eq!(count.count(), 2);
}

#[test]
fn fr_brain_13_a_stop_while_it_is_asked_answers_nothing() {
    let (_server, rig) = rig("route-stop", SURE);
    let turn = rig.turn(ASKS);
    classify(&rig, &turn);
    rig.brain.cancel(&turn);

    assert_eq!(step(&rig, &turn), None);
    let made = stored(&rig, &turn);
    assert_eq!(made.reason.as_deref(), Some("cancelled"));
}

#[test]
fn fr_brain_13_a_threshold_outside_the_slider_is_refused() {
    let (_server, rig) = rig("route-range", SURE);

    for wrong in [0.49, 1.0, -1.0] {
        let refused = rig.set(json!({ "answerMin": wrong }));
        assert_eq!(refused.err().as_deref(), Some("brain_answer_range"));
    }
    let kept = settings::load(&locked(&rig.store)).unwrap();
    assert_eq!(kept.answer_min, 0.8);
}

#[test]
fn fr_ctx_13_the_large_model_can_be_asked_after_and_both_answers_stay() {
    let (_server, rig) = rig("route-again", SURE);
    let (_, answer) = ask(&rig, ASKS);
    assert!(answer.is_some());
    let store = locked(&rig.store);
    let question = store.chat_messages(&rig.conversation).unwrap()[0]
        .id
        .clone();

    let again = store.regenerate(&rig.conversation, &question).unwrap();
    let content = json!([{ "type": "text", "text": "PostgreSQL 16" }]).to_string();
    store
        .save_answer(&again.turn_id, &content, "complete", "large")
        .unwrap();

    let rows = store.chat_messages(&rig.conversation).unwrap();
    assert_eq!(rows[1].model_label.as_deref(), Some("large"));
    assert_eq!(rows[1].brain_answer, None);
    let branch = rows[0].branch.as_ref().unwrap();
    assert_eq!(serde_json::to_value(branch).unwrap()["count"], 2);
}

#[test]
fn fr_brain_13_tc_brain_016_a_fact_about_something_close_is_not_the_answer() {
    let same = [
        ("คลินิกเปิดกี่โมง", "คลินิกเปิด 9 โมงถึง 2 ทุ่ม"),
        ("ปุ่มยืนยันสีอะไร", "สีปุ่มยืนยันคือน้ำเงิน"),
        ("โปรเจกต์นี้ใช้ฐานข้อมูลอะไร", "ใช้ PostgreSQL 16 เป็นฐานข้อมูล"),
        (
            "What colour are receipts printed in?",
            "Receipts are printed in black",
        ),
    ];
    for (question, fact) in same {
        assert!(is_about(question, fact), "{question} | {fact}");
    }
    let close = [
        ("วันอาทิตย์คลินิกเปิดกี่โมง", "คลินิกเปิด 9 โมงถึง 2 ทุ่ม"),
        ("ค่ายาครั้งละเท่าไร", "ค่าตรวจครั้งละ 500 บาท"),
        ("ปุ่มยกเลิกสีอะไร", "สีปุ่มยืนยันคือน้ำเงิน"),
        (
            "What is the admin page written in?",
            "The booking page is written in Vue",
        ),
        (
            "Which Flutter version do we use?",
            "The app is built with Dart",
        ),
        ("MySQL ใช้พอร์ตอะไร", "PostgreSQL ใช้พอร์ต 5432"),
        ("Where is the report?", "The repo is on GitHub"),
        ("Where is the server?", "The service desk is on floor 3"),
        (
            "What port does the database use?",
            "The API listens on port 8420",
        ),
        ("What is the database port?", "The API listens on port 8420"),
        (
            "Where is the database server?",
            "The web server is in Singapore",
        ),
        ("ฐานข้อมูลอยู่ที่ไหน", "เซิร์ฟเวอร์อยู่ที่สำนักงานใหญ่"),
        ("ร้านกาแฟปิดกี่โมง", "ร้านกาแฟเปิด 7 โมงเช้า"),
        ("อาคาร ข เปิดกี่โมง", "อาคาร ก เปิด 9 โมง"),
        ("อาคาร๒ เปิดกี่โมง", "อาคาร๑ เปิด 9 โมง"),
        // Cannot be compared word for word.
        ("办公室在哪里", "The office is in Chiang Mai"),
        ("หน้าจองเขียนด้วยอะไร", "The booking page is written in Vue"),
    ];
    for (question, fact) in close {
        assert!(!is_about(question, fact), "{question} | {fact}");
    }
}

/// A question that Mini Brain answers in place of `large`.
fn spare(rig: &Rig, large: &LargeModel) -> String {
    let turn = rig.turn(ASKS);
    classify(rig, &turn);
    step_for(rig, &turn, large).unwrap();
    turn
}

/// A question that ends as `status` with the large model.
fn ask_large(rig: &Rig, status: &str) {
    let turn = rig.turn("แก้โค้ดให้หน่อย");
    let store = locked(&rig.store);
    store.save_answer(&turn, ANSWER, status, "large").unwrap();
}

fn question_of(rig: &Rig, turn: &str) -> String {
    let sql = "SELECT user_message_id FROM turns WHERE id = ?1";
    let store = locked(&rig.store);
    store.conn().query_row(sql, [turn], |r| r.get(0)).unwrap()
}

/// "ถามโมเดลใหญ่" of an answered question.
fn ask_again(rig: &Rig, turn: &str, status: &str) -> String {
    let question = question_of(rig, turn);
    let store = locked(&rig.store);
    let again = store.regenerate(&rig.conversation, &question).unwrap();
    let content = if status == "error" { "[]" } else { ANSWER };
    store
        .save_answer(&again.turn_id, content, status, "large")
        .unwrap();
    again.turn_id
}

fn record(rig: &Rig, turn: &str, kind: &str, tokens_in: Option<i64>) {
    let usage = NewUsage {
        kind: kind.into(),
        conversation_id: Some(rig.conversation.clone()),
        turn_id: Some(turn.into()),
        message_id: None,
        route_id: None,
        route_label: "cloud".into(),
        model_label: "large".into(),
        tokens_in,
        tokens_out: Some(0),
        estimated: true,
        price_in_micros: None,
        price_out_micros: None,
        ttft_ms: None,
        total_ms: None,
        status: "error".into(),
        error_code: None,
    };
    locked(&rig.store).add_usage(&usage).unwrap();
}

fn stats(rig: &Rig) -> BrainStats {
    locked(&rig.store).brain_stats().unwrap()
}

fn number(rig: &Rig, sql: &str) -> i64 {
    let store = locked(&rig.store);
    store.conn().query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn fr_brain_15_tc_brain_019_share_and_saving_of_50_turns_match_the_records() {
    let (_server, rig) = rig("stats-50", SURE);
    for more in 0..12 {
        spare(&rig, &priced(1000 + more, Some(3_000_000)));
    }
    for _ in 0..3 {
        spare(&rig, &UNPRICED);
    }
    // A large model on this computer: known to cost nothing.
    spare(&rig, &priced(1000, Some(0)));
    for _ in 0..34 {
        ask_large(&rig, "complete");
    }
    // Neither has an answer.
    ask_large(&rig, "error");
    rig.turn(ASKS);

    let shown = stats(&rig);

    let expected = BrainStats {
        answered_count: 50,
        self_answered_count: 16,
        // 12 x (1000 x 3 + 13 x 15) micros, and 3 more for each further token.
        saved_usd_micros: 38_538,
        unknown_saving_count: 3,
    };
    assert_eq!(shown, expected);
    let done = "SELECT count(*) FROM turns WHERE status = 'done'";
    assert_eq!(shown.answered_count, number(&rig, done));
    let own = "SELECT count(*) FROM messages WHERE model_label = 'Mini Brain'";
    assert_eq!(shown.self_answered_count, number(&rig, own));
    let saved = "SELECT sum(est_saved_micros) FROM brain_decisions WHERE answered_by_brain = 1";
    assert_eq!(shown.saved_usd_micros, number(&rig, saved));
}

#[test]
fn fr_brain_15_tc_brain_037_an_empty_database_shows_zero() {
    let rig = Rig::bare("stats-empty");

    let expected = BrainStats {
        answered_count: 0,
        self_answered_count: 0,
        saved_usd_micros: 0,
        unknown_saving_count: 0,
    };
    assert_eq!(stats(&rig), expected);
}

#[test]
fn fr_brain_15_a_question_taken_to_the_large_model_after_all_saved_nothing() {
    let (_server, rig) = rig("stats-again", SURE);
    let turn = spare(&rig, &priced(1000, Some(3_000_000)));
    spare(&rig, &priced(1000, Some(3_000_000)));

    ask_again(&rig, &turn, "complete");

    let shown = stats(&rig);
    assert_eq!((shown.answered_count, shown.self_answered_count), (2, 1));
    assert_eq!(shown.saved_usd_micros, 3195);
}

#[test]
fn fr_brain_15_a_large_model_that_gave_no_answer_takes_nothing_over() {
    let (_server, rig) = rig("stats-again-failed", SURE);
    let turn = spare(&rig, &priced(1000, Some(3_000_000)));

    ask_again(&rig, &turn, "error");

    let shown = stats(&rig);
    assert_eq!((shown.answered_count, shown.self_answered_count), (1, 1));
    assert_eq!(shown.saved_usd_micros, 3195);
}

#[test]
fn fr_brain_15_an_answer_cut_short_was_paid_for_and_takes_the_question_over() {
    let (_server, rig) = rig("stats-again-cut", SURE);
    for tokens_in in [Some(1000), None] {
        let turn = spare(&rig, &priced(1000, Some(3_000_000)));
        let cut = ask_again(&rig, &turn, "partial");
        record(&rig, &cut, "chat", tokens_in);
    }

    let shown = stats(&rig);

    assert_eq!((shown.answered_count, shown.self_answered_count), (2, 0));
    assert_eq!((shown.saved_usd_micros, shown.unknown_saving_count), (0, 0));
}

#[test]
fn fr_brain_15_a_history_shortened_for_the_large_model_was_paid_for_and_takes_the_question_over() {
    let (_server, rig) = rig("stats-again-shortened", SURE);
    let turn = spare(&rig, &priced(1000, Some(3_000_000)));
    let stopped = ask_again(&rig, &turn, "error");
    record(&rig, &stopped, "summary", Some(1000));

    let shown = stats(&rig);

    assert_eq!((shown.answered_count, shown.self_answered_count), (1, 0));
    assert_eq!((shown.saved_usd_micros, shown.unknown_saving_count), (0, 0));
}

#[test]
fn fr_brain_15_a_request_that_never_left_or_was_mini_brains_takes_nothing_over() {
    let (_server, rig) = rig("stats-again-unsent", SURE);
    for (kind, tokens_in) in [("chat", 0), ("brain", 1000)] {
        let turn = spare(&rig, &priced(1000, Some(3_000_000)));
        let failed = ask_again(&rig, &turn, "error");
        record(&rig, &failed, kind, Some(tokens_in));
    }
    // Sent, and without any answer: not an answered question.
    let unanswered = rig.turn(ASKS);
    record(&rig, &unanswered, "chat", Some(1000));

    let shown = stats(&rig);

    assert_eq!((shown.answered_count, shown.self_answered_count), (2, 2));
    assert_eq!(shown.saved_usd_micros, 6390);
}

#[test]
fn fr_brain_15_a_branch_from_a_file_joins_only_questions_of_one_place() {
    let (_server, rig) = rig("stats-foreign", SURE);
    let own = question_of(&rig, &spare(&rig, &priced(1000, Some(3_000_000))));
    let next = rig.turn(ASKS);
    let store = locked(&rig.store);
    store
        .save_answer(&next, ANSWER, "complete", "large")
        .unwrap();
    let other_chat = store.new_conversation("other").unwrap();
    let other = store.start_turn(&other_chat, ANSWER).unwrap();
    store
        .save_answer(&other.turn_id, ANSWER, "complete", "large")
        .unwrap();
    drop(store);
    let join =
        "INSERT INTO message_branches (message_id, branch_of, chosen_seq) VALUES (?1, ?2, 1)";
    for question in [question_of(&rig, &next), other.message_id] {
        let store = locked(&rig.store);
        store.conn().execute(join, [&question, &own]).unwrap();
    }

    let shown = stats(&rig);

    assert_eq!((shown.answered_count, shown.self_answered_count), (3, 1));
    assert_eq!(shown.saved_usd_micros, 3195);
}

#[test]
fn fr_brain_15_a_saving_no_screen_can_show_is_unknown() {
    let (_server, rig) = rig("stats-huge", SURE);
    // Above 2^53, and above what 64 bits hold.
    spare(&rig, &priced(1 << 40, Some(1 << 40)));
    spare(&rig, &priced(1 << 53, Some(1 << 50)));

    let shown = stats(&rig);

    assert_eq!(shown.self_answered_count, 2);
    assert_eq!((shown.saved_usd_micros, shown.unknown_saving_count), (0, 2));
}

#[test]
fn fr_brain_15_a_wrong_figure_is_refused_before_the_small_model_is_asked() {
    let (server, rig) = rig("stats-wrong", SURE);
    let turn = rig.turn(ASKS);
    classify(&rig, &turn);
    let count = || {
        server
            .requests()
            .iter()
            .filter(|r| r.starts_with(CHAT))
            .count()
    };
    let asked = count();
    for wrong in [
        priced(-1, None),
        priced(1000, Some(-1)),
        priced((1 << 53) + 1, None),
        priced(1000, Some(1 << 53)),
    ] {
        let answer = answer_here(&rig.store, &rig.secrets, &rig.brain, &turn, &wrong);
        let refused = tauri::async_runtime::block_on(answer).err();
        assert_eq!(refused.as_deref(), Some("invalid_record"));
    }
    assert_eq!(count(), asked);

    assert!(step(&rig, &turn).is_some());
}

/// `cases.json` with the real prompt, words first as the app does; prints every result.
#[test]
#[ignore = "needs a running Ollama"]
fn fr_brain_13_tc_brain_016_the_eval_set_with_a_real_model() {
    let url = std::env::var("LITE_CODE_OLLAMA_URL").expect("set LITE_CODE_OLLAMA_URL");
    let model = std::env::var("LITE_CODE_BRAIN_MODEL").expect("set LITE_CODE_BRAIN_MODEL");
    let set = std::env::var("LITE_CODE_EVAL").unwrap_or("heldout".into());
    let cases: Value = serde_json::from_str(include_str!(
        "../../../../tests/eval/brain/route/cases.json"
    ))
    .unwrap();
    let rig = Rig::bare("route-eval");
    let base = format!("{}/v1", url.trim_end_matches('/'));
    rig.connect(&base, "on_device", "ollama");
    rig.set(json!({ "connectionId": super::super::tests::ID, "model": model }))
        .unwrap();
    let config = settings::load(&locked(&rig.store)).unwrap();
    let cancel = tokio_util::sync::CancellationToken::new();
    let group = if set != "all" {
        &cases[set.as_str()]
    } else {
        &cases
    };
    let (mut right, mut wrong, mut false_local) = (0, 0, 0);
    for kind in ["local", "big"] {
        for case in group[kind].as_array().unwrap() {
            let text = case["text"].as_str().unwrap();
            let facts = &cases["projects"][case["project"].as_str().unwrap()];
            let facts: Vec<String> = serde_json::from_value(facts.clone()).unwrap();
            if !is_worth_asking(text) {
                println!("- [{kind}] {text} => not asked (the words)");
                continue;
            }
            let call = Call {
                providers: &rig.brain.providers,
                deadline: Instant::now() + Duration::from_secs(60),
                cancel: &cancel,
            };
            let mut asked = Asked::default();
            let body = |m: &str| request(m, text, &facts);
            let answer = ask_model(
                &rig.brain,
                &rig.store,
                &rig.secrets,
                &config,
                &body,
                &call,
                &mut asked,
            );
            let answer = tauri::async_runtime::block_on(answer).unwrap();
            let made = found(&answer, &facts)
                .map(|(fact, sure)| (fact.filter(|fact| is_about(text, fact)), sure));
            println!("- [{kind}] {text} => {made:?}");
            let Ok((Some(fact), confidence)) = made else {
                continue;
            };
            if confidence < config.answer_min {
                continue;
            }
            let expected = case["refs"][0].as_u64().map(|at| &facts[at as usize - 1]);
            match expected {
                Some(expected) if expected == fact => right += 1,
                Some(_) => wrong += 1,
                None => false_local += 1,
            }
        }
    }
    let count = |kind: &str| group[kind].as_array().unwrap().len();
    println!(
        "{set}: right {right}/{}, wrong fact {wrong}, falsely local {false_local}/{}",
        count("local"),
        count("big")
    );
    // EVALUATION-POLICY: at most 2% wrong and 3% falsely local.
    assert_eq!((wrong, false_local), (0, 0));
}

#[test]
fn fr_brain_03_13_an_answer_that_comes_after_switching_off_is_not_given() {
    for (at, off) in [Some(json!({ "functions": { "route": false } })), None]
        .into_iter()
        .enumerate()
    {
        let wait = Duration::from_millis(600);
        let (server, rig) = rig_with(&format!("rt-meanwhile{at}"), QUESTION, SURE, wait);
        rig.set(json!({ "timeoutMs": 5000 })).unwrap();

        let (turn, given) = std::thread::scope(|scope| {
            let asking = scope.spawn(|| ask(&rig, ASKS));
            rig.off_during(&server, 2, off);
            asking.join().unwrap()
        });

        assert!(given.is_none(), "case {at}");
        let made = stored(&rig, &turn);
        assert!(!made.is_answered && made.took_ms.is_none());
        // The call was made all the same.
        assert_eq!(rig.brain_usage().len(), 2);
    }
}
