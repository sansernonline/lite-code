use super::super::tests::{asked, sent_user, Fake, Rig, CHAT};
use super::*;
use crate::providers::tests::{answer, Server};
use crate::store::{Category, NewMemory, Tier};
use std::time::Duration;

const UNSURE: &str = r#"{"intent":"unsure"}"#;
const TOPIC: &str = r#"{"status":"unclear","refs":[],"missing":["topic"]}"#;
const FIRST: &str = r#"{"status":"unclear","refs":[1],"missing":["topic"]}"#;
const READY: &str = r#"{"status":"ready","refs":[],"missing":[]}"#;

/// A runtime that says `intent` to the first prompt and `rewrite` to the second.
fn runtime(intent: &'static str, rewrite: &'static str, delay: Duration) -> Server {
    Server::route(move |request, stream| {
        let is_rewrite = request.contains("brain_rewrite");
        if is_rewrite {
            std::thread::sleep(delay);
        }
        let fake = Fake {
            content: if is_rewrite { rewrite } else { intent }.into(),
            ..Fake::default()
        };
        let (status, body) = fake.reply(request);
        answer(status, "", &body)(stream);
    })
}

fn rig(name: &str, intent: &'static str, rewrite: &'static str) -> (Server, Rig) {
    let server = runtime(intent, rewrite, Duration::ZERO);
    let rig = Rig::new(name, &server.url);
    (server, rig)
}

/// Both steps of a new turn.
fn offer(rig: &Rig, text: &str) -> (String, Option<Proposal>) {
    let turn = rig.turn(text);
    let steps = async {
        super::super::run(&rig.store, &rig.secrets, &rig.brain, &turn, false)
            .await
            .unwrap();
        propose(&rig.store, &rig.secrets, &rig.brain, &turn)
            .await
            .unwrap()
            .0
    };
    let offered = tauri::async_runtime::block_on(steps);
    (turn, offered)
}

fn stored(rig: &Rig, turn: &str) -> BrainDecision {
    locked(&rig.store).brain_decision(turn).unwrap().unwrap()
}

fn finish(store: &Store, turn: &str) {
    let content = json!([{ "type": "text", "text": "ครับ" }]).to_string();
    store.save_answer(turn, &content, "complete", "m").unwrap();
}

fn sent_text(rig: &Rig) -> Option<String> {
    let rows = locked(&rig.store).chat_messages(&rig.conversation).unwrap();
    rows.into_iter()
        .rfind(|m| m.role == "user")
        .unwrap()
        .sent_text
}

#[test]
fn fr_brain_05_tc_brain_006_a_short_message_is_offered_with_what_is_missing() {
    let (_server, rig) = rig("rewrite-short", UNSURE, TOPIC);

    let (turn, offered) = offer(&rig, "ทำต่อ");

    let offered = offered.unwrap();
    assert_eq!(offered.original, "ทำต่อ");
    assert_eq!(
        offered.rewritten,
        "ทำต่อ\nยังไม่ได้บอกว่าหมายถึงเรื่องไหน — ถ้าดูจากที่คุยกันแล้วยังไม่ชัด ให้ถามก่อนเริ่ม"
    );
    assert!(!offered.is_auto);
    let made = stored(&rig, &turn);
    assert_eq!(made.original_text, "ทำต่อ");
    assert_eq!(
        made.rewritten_text.as_deref(),
        Some(offered.rewritten.as_str())
    );
    assert_eq!(made.rewrite_result, "none");
    assert!(made.prompt_versions_json.contains(PROMPT_ID));
    // Until the user says so, the model gets the message as typed.
    assert_eq!(sent_text(&rig), None);
}

#[test]
fn fr_brain_06_what_is_meant_is_quoted_from_what_the_user_said() {
    let (server, rig) = rig("rewrite-context", UNSURE, FIRST);
    let note = NewMemory {
        tier: Tier::Session,
        category: Category::PendingTask,
        text: "หน้าจองคิวยังทำไม่เสร็จ".into(),
    };
    locked(&rig.store)
        .add_memory(Some(&rig.conversation), &note)
        .unwrap();

    let (_, offered) = offer(&rig, "ทำต่อ");

    assert_eq!(
        offered.unwrap().rewritten,
        "ทำต่อ\nหมายถึงที่บอกไว้ก่อนหน้านี้: “หน้าจองคิวยังทำไม่เสร็จ”"
    );
    let requests = server.requests();
    let asked = requests.iter().rfind(|r| r.starts_with(CHAT)).unwrap();
    assert_eq!(
        sent_user(asked)["known_context"],
        json!([{ "ref": 1, "text": "หน้าจองคิวยังทำไม่เสร็จ" }])
    );
}

#[test]
fn fr_brain_06_the_questions_before_are_known_and_this_one_is_not() {
    let (_server, rig) = rig("rewrite-before", UNSURE, FIRST);
    let first = rig.turn("Build a chess game");
    finish(&locked(&rig.store), &first);

    let (turn, offered) = offer(&rig, "continue it");

    let said = locked(&rig.store).said_before(&turn).unwrap();
    assert_eq!(said, ["Build a chess game"]);
    assert_eq!(
        offered.unwrap().rewritten,
        "continue it\nThis refers to what I said earlier: “Build a chess game”"
    );
}

#[test]
fn fr_brain_06_the_go_ahead_and_the_comments_of_a_plan_are_not_the_users_words() {
    let (_server, rig) = rig("rewrite-plan", UNSURE, TOPIC);
    let content = |text: &str| json!([{ "type": "text", "text": text }]).to_string();
    let store = locked(&rig.store);
    let chat = rig.conversation.as_str();
    let first = store.start_plan(chat, &content("ขอแผนทำเว็บ")).unwrap();
    let answer = |turn: &str| {
        let body = content("# แผน");
        store.save_answer(turn, &body, "complete", "m").unwrap();
        let plan = store.plans(chat).unwrap().last().unwrap().id.clone();
        store.save_plan(&plan).unwrap();
        plan
    };
    let plan = answer(&first.turn_id);
    let comment = store.add_plan_comment(&plan, "แผน", "สั้นลง").unwrap();
    let revised = store
        .revise_plan(chat, &plan, &[comment.id], &content("แก้ตามความเห็น"))
        .unwrap();
    let plan = answer(&revised.turn_id);
    let run = store
        .approve_plan(chat, &plan, &content("ดำเนินการต่อตามแผน"))
        .unwrap();
    finish(&store, &run.turn_id);
    drop(store);

    let turn = rig.turn("ทำต่อ");

    let said = locked(&rig.store).said_before(&turn).unwrap();
    assert_eq!(said, ["ขอแผนทำเว็บ"]);
}

#[test]
fn fr_brain_05_tc_brain_007_only_what_the_user_took_replaces_the_message() {
    let (_server, rig) = rig("rewrite-choice", UNSURE, TOPIC);
    let cases = [
        (RewriteChoice::Reject, None, "rejected", None),
        (RewriteChoice::Accept, None, "accepted", Some("ให้ถามก่อนเริ่ม")),
        (
            RewriteChoice::Edit,
            Some(" ทำหน้าจองคิวต่อ "),
            "edited",
            Some("ทำหน้าจองคิวต่อ"),
        ),
    ];
    for (choice, edited, result, expected) in cases {
        let (turn, _) = offer(&rig, "ทำต่อ");

        decide(&rig.store, &turn, choice, edited).unwrap();

        assert_eq!(stored(&rig, &turn).rewrite_result, result);
        match (sent_text(&rig), expected) {
            (None, None) => {}
            (Some(sent), Some(end)) => assert!(sent.ends_with(end), "{sent}"),
            (sent, _) => panic!("{result}: {sent:?}"),
        }
        // Once.
        assert!(decide(&rig.store, &turn, RewriteChoice::Accept, None).is_err());
        finish(&locked(&rig.store), &turn);
    }
}

#[test]
fn fr_brain_05_a_choice_without_its_words_is_refused() {
    let (_server, rig) = rig("rewrite-bad-choice", UNSURE, TOPIC);
    let (turn, _) = offer(&rig, "ทำต่อ");

    for (choice, edited) in [
        (RewriteChoice::Edit, None),
        (RewriteChoice::Edit, Some("  ")),
        (RewriteChoice::Accept, Some("other")),
        (RewriteChoice::Reject, Some("other")),
    ] {
        assert!(decide(&rig.store, &turn, choice, edited).is_err());
    }
    assert_eq!(stored(&rig, &turn).rewrite_result, "none");
}

#[test]
fn fr_brain_04_tc_brain_027_an_answer_off_the_schema_changes_nothing() {
    let answers = [
        "ทำต่อหน้าจองคิว",
        "[]",
        r#"{"status":"unclear","refs":[],"missing":["topic"],"rewritten":"x"}"#,
        r#"{"status":"unclear","refs":[1],"missing":[]}"#,
        r#"{"status":"unclear","refs":[0],"missing":[]}"#,
        r#"{"status":"unclear","refs":[],"missing":["erp/quotation.ts"]}"#,
        r#"{"status":"unclear","refs":[],"missing":["topic","file","result"]}"#,
        r#"{"status":"unclear","refs":[-1],"missing":[]}"#,
    ];
    for (at, content) in answers.into_iter().enumerate() {
        let (_server, rig) = rig(&format!("rewrite-off{at}"), UNSURE, content);

        let (turn, offered) = offer(&rig, "ทำต่อ");

        assert_eq!(offered, None, "{content}");
        let made = stored(&rig, &turn);
        assert_eq!(made.rewrite_reason.as_deref(), Some("off_schema"));
        assert_eq!(made.rewritten_text, None);
        assert_eq!(sent_text(&rig), None);
    }
}

#[test]
fn fr_brain_06_tc_brain_028_a_message_that_pins_something_down_is_not_touched() {
    let (server, rig) = rig("rewrite-pinned", r#"{"intent":"code_edit"}"#, TOPIC);

    let text = "แก้ไฟล์ erp/quotation.ts ให้ปัดเศษทศนิยม 2 ตำแหน่ง";
    let (turn, offered) = offer(&rig, text);

    assert_eq!(offered, None);
    // Only the intent step asked.
    assert_eq!(asked(&server, CHAT), 1);
    assert!(!stored(&rig, &turn).is_rewrite_asked());
    for pinned in [
        "แก้ main.rs",
        "ปัดเศษ ๒ ตำแหน่ง",
        "เปลี่ยนเป็น “ตกลง”",
        "",
        "a\nb",
        "จำไว้ว่าใช้แท็บ",
    ] {
        assert!(!is_worth_asking(pinned), "{pinned}");
    }
    assert!(!is_worth_asking(&"ก".repeat(81)));
    assert!(!is_worth_asking("a b c d e f g h i j k l m"));
    assert!(is_worth_asking("ทำต่อ"));
}

#[test]
fn fr_brain_06_tc_brain_008_nothing_but_fixed_words_and_the_users_own_is_added() {
    let context = ["หน้าจองคิวยังทำไม่เสร็จ".to_owned(), "use SQLite".to_owned()];
    let kinds = ["topic", "file", "symptom", "result", "format", "audience"];
    for text in ["ทำต่อ", "fix it"] {
        for first in kinds {
            for second in kinds {
                for refs in [json!([]), json!([1]), json!([2, 1])] {
                    let content =
                        json!({ "status": "unclear", "refs": refs, "missing": [first, second] });

                    let made = rewritten(&content.to_string(), text, &context).unwrap();

                    let Some(made) = made else {
                        continue;
                    };
                    assert!(made.starts_with(text));
                    let mut added = made[text.len()..].to_owned();
                    for line in &context {
                        added = added.replace(line, "");
                    }
                    assert!(!added.chars().any(char::is_numeric), "{added}");
                    assert!(paths_in(&added).is_empty(), "{added}");
                }
            }
        }
    }
}

#[test]
fn fr_brain_05_a_question_and_small_talk_are_not_asked_about() {
    for intent in [r#"{"intent":"question"}"#, r#"{"intent":"chit_chat"}"#] {
        let (server, rig) = rig("rewrite-question", intent, TOPIC);

        let (_, offered) = offer(&rig, "ฝนตกเพราะอะไร");

        assert_eq!(offered, None);
        assert_eq!(asked(&server, CHAT), 1);
    }
}

#[test]
fn fr_brain_05_a_message_that_is_clear_goes_as_typed() {
    let (_server, rig) = rig("rewrite-ready", UNSURE, READY);

    let (turn, offered) = offer(&rig, "เขียนนิทานกระต่าย");

    assert_eq!(offered, None);
    let made = stored(&rig, &turn);
    assert!(made.is_rewrite_asked());
    assert_eq!(made.rewrite_reason, None);
}

#[test]
fn fr_brain_08_two_slow_answers_in_a_row_end_the_waiting() {
    let server = runtime(UNSURE, TOPIC, Duration::from_millis(900));
    let rig = Rig::new("rewrite-slow", &server.url);
    rig.set(json!({ "timeoutMs": 500 })).unwrap();

    for _ in 0..3 {
        let (turn, offered) = offer(&rig, "ทำต่อ");
        assert_eq!(offered, None);
        finish(&locked(&rig.store), &turn);
    }

    let requests = server.requests();
    let count = requests.iter().filter(|r| r.contains("brain_rewrite"));
    assert_eq!(count.count(), 2);
    // The intent step's own figures know nothing of it.
    assert_eq!(locked(&rig.store).brain_times(10).unwrap().len(), 3);

    rig.choose(json!({ "timeoutMs": 5000 })).unwrap();
    let (_, offered) = offer(&rig, "ทำต่อ");
    assert!(offered.is_some(), "a new limit is a new chance");
}

#[test]
fn fr_brain_05_the_switches_of_the_app_and_the_chat_hold() {
    let (server, rig) = rig("rewrite-off-switch", UNSURE, TOPIC);
    let turn = rig.turn("ทำต่อ");
    let run = super::super::run(&rig.store, &rig.secrets, &rig.brain, &turn, false);
    tauri::async_runtime::block_on(run).unwrap();
    locked(&rig.store)
        .save_chat_brain_enabled(&rig.conversation, Some(false))
        .unwrap();

    let offered = propose(&rig.store, &rig.secrets, &rig.brain, &turn);

    assert_eq!(tauri::async_runtime::block_on(offered).unwrap().0, None);
    assert_eq!(asked(&server, CHAT), 1);
}

#[test]
fn fr_brain_05_a_chat_can_take_every_adjusted_message() {
    let (_server, rig) = rig("rewrite-auto", UNSURE, TOPIC);
    locked(&rig.store)
        .save_rewrite_auto(&rig.conversation, true)
        .unwrap();

    let (_, offered) = offer(&rig, "ทำต่อ");

    assert!(offered.unwrap().is_auto);
    let other = locked(&rig.store).new_conversation("other").unwrap();
    assert!(!locked(&rig.store).is_rewrite_auto(&other).unwrap());
}

#[test]
fn fr_brain_05_a_stop_while_it_is_asked_offers_nothing() {
    let (_server, rig) = rig("rewrite-stop", UNSURE, TOPIC);
    let turn = rig.turn("ทำต่อ");
    let run = super::super::run(&rig.store, &rig.secrets, &rig.brain, &turn, false);
    tauri::async_runtime::block_on(run).unwrap();
    rig.brain.cancel(&turn);

    let offered = propose(&rig.store, &rig.secrets, &rig.brain, &turn);

    assert_eq!(tauri::async_runtime::block_on(offered).unwrap().0, None);
    assert_eq!(
        stored(&rig, &turn).rewrite_reason.as_deref(),
        Some("cancelled")
    );
}

#[test]
fn fr_ctx_13_an_answer_made_again_keeps_the_words_that_were_sent() {
    let (_server, rig) = rig("rewrite-again", UNSURE, TOPIC);
    let (turn, offered) = offer(&rig, "ทำต่อ");
    decide(&rig.store, &turn, RewriteChoice::Accept, None).unwrap();
    let store = locked(&rig.store);
    finish(&store, &turn);
    let question = store.chat_messages(&rig.conversation).unwrap()[0]
        .id
        .clone();

    store.regenerate(&rig.conversation, &question).unwrap();
    drop(store);

    assert_eq!(sent_text(&rig), Some(offered.unwrap().rewritten));
}

/// `cases.json` through both steps with the real prompts; prints every result for a person to read.
#[test]
#[ignore = "needs a running Ollama"]
fn fr_brain_06_tc_brain_008_the_eval_set_with_a_real_model() {
    let url = std::env::var("LITE_CODE_OLLAMA_URL").expect("set LITE_CODE_OLLAMA_URL");
    let model = std::env::var("LITE_CODE_BRAIN_MODEL").expect("set LITE_CODE_BRAIN_MODEL");
    let kind = std::env::var("LITE_CODE_EVAL").unwrap_or("ambiguous".into());
    let cases: Value = serde_json::from_str(include_str!(
        "../../../../tests/eval/brain/rewrite/cases.json"
    ))
    .unwrap();
    let rig = Rig::bare("rewrite-eval");
    let base = format!("{}/v1", url.trim_end_matches('/'));
    rig.connect(&base, "on_device", "ollama");
    rig.set(json!({ "connectionId": super::super::tests::ID, "model": model }))
        .unwrap();
    let config = settings::load(&locked(&rig.store)).unwrap();
    let cancel = tokio_util::sync::CancellationToken::new();
    let ask = |body: &(dyn Fn(&str) -> Value + Sync)| {
        let call = Call {
            providers: &rig.brain.providers,
            deadline: Instant::now() + Duration::from_secs(60),
            cancel: &cancel,
        };
        let mut asked = Asked::default();
        let answer = ask_model(
            &rig.brain,
            &rig.store,
            &rig.secrets,
            &config,
            body,
            &call,
            &mut asked,
        );
        tauri::async_runtime::block_on(answer).unwrap()
    };
    let (mut changed, mut count) = (0, 0);
    for case in cases[&kind].as_array().unwrap() {
        let text = case.as_str().or(case["text"].as_str()).unwrap();
        let said = case["context"].as_array().into_iter().flatten();
        let said = said.map(|line| line.as_str().unwrap().to_owned()).collect();
        let context = usable(said, text);
        count += 1;
        if !is_worth_asking(text) {
            println!("- {text} => not asked (the words)");
            continue;
        }
        let intent = super::super::intent::parse(&ask(&|m| super::super::intent::request(m, text)));
        if matches!(intent, Ok("question" | "chit_chat")) {
            println!("- {text} => not asked ({intent:?})");
            continue;
        }
        let answer = ask(&|m| request(m, text, &context));
        let made = rewritten(&answer, text, &context);
        println!("- {text} => {made:?}");
        changed += usize::from(matches!(made, Ok(Some(_))));
    }
    println!("{kind}: {changed} of {count} changed");
    if kind == "clear" {
        // EVALUATION-POLICY 2.2: at most 10%.
        assert!(changed * 10 <= count, "{changed} of {count}");
    }
}

#[test]
fn fr_brain_03_05_a_rewrite_that_comes_after_switching_off_is_not_offered() {
    for (at, off) in [Some(json!({ "functions": { "rewrite": false } })), None]
        .into_iter()
        .enumerate()
    {
        let server = runtime(UNSURE, TOPIC, Duration::from_millis(600));
        let rig = Rig::new(&format!("rw-meanwhile{at}"), &server.url);
        rig.set(json!({ "timeoutMs": 5000 })).unwrap();

        let (turn, offered) = std::thread::scope(|scope| {
            let offering = scope.spawn(|| offer(&rig, "ทำต่อ"));
            rig.off_during(&server, 2, off);
            offering.join().unwrap()
        });

        assert!(offered.is_none(), "case {at}");
        let made = stored(&rig, &turn);
        assert_eq!((made.rewritten_text, made.rewrite_ms), (None, None));
        // The call was made all the same.
        assert_eq!(rig.brain_usage().len(), 2);
    }
}
