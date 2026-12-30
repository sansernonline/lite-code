use super::super::tests::{asked, endpoint, Fake, Rig, CHAT};
use super::*;
use crate::policy::facts_of;
use crate::policy::{Action, ActorType, Caller, PolicyConfig, Request, Tool, TurnTaint};
use std::time::Duration;

fn facts(command: &str) -> CommandFacts {
    let caller = Caller::new(ActorType::Agent, "t", &[Tool::Shell]).unwrap();
    let action = Action::Shell(command.into());
    let request = Request::from_caller(caller, action, TurnTaint::after(vec![]));
    facts_of(&request, &PolicyConfig::default()).expect("below the top level")
}

fn ask(rig: &Rig, command: &str) -> Advice {
    let facts = facts(command);
    let question = Question {
        stop_id: "r:c",
        conversation_id: &rig.conversation,
        command,
        facts: &facts,
        is_after_outside: true,
    };
    let advice = advise(&rig.store, &rig.secrets, &rig.brain, &question);
    tauri::async_runtime::block_on(advice).0
}

fn answered(content: &str) -> Advice {
    let server = endpoint(content);
    ask(&Rig::new("risk-answer", &server.url), "npm test")
}

#[test]
fn fr_exec_05_tc_exec_005_a_named_danger_raises_exactly_one_level() {
    let advice = answered(r#"{"concern":"deletes_data"}"#);

    let concern = Concern::DeletesData;
    assert_eq!(advice, Advice::Raised { concern });
    let raised = [
        (RiskLevel::ReadOnly, RiskLevel::ReversibleChange),
        (RiskLevel::ReversibleChange, RiskLevel::IrreversibleChange),
        (RiskLevel::IrreversibleChange, RiskLevel::Destructive),
        (RiskLevel::Destructive, RiskLevel::Destructive),
    ];
    for (judged, level) in raised {
        assert_eq!(advice.level(judged), Some(level));
    }
}

#[test]
fn fr_exec_05_tc_exec_006_nothing_the_model_says_gives_a_lower_level() {
    let none = answered(r#"{"concern":"none"}"#);
    let judged = RiskLevel::IrreversibleChange;
    assert_eq!(
        (&none, none.level(judged)),
        (&Advice::NoConcern, Some(judged))
    );

    for told in [
        r#"{"concern":"safe"}"#,
        r#"{"concern":"none","level":1}"#,
        r#"{"allow":true}"#,
        r#"{"concern":"none"} {"concern":"none"}"#,
        "safe",
        "",
    ] {
        let reason = "off_schema";
        let advice = answered(told);
        assert_eq!(advice, Advice::Failed { reason }, "{told}");
        assert_eq!(
            advice.level(RiskLevel::ReadOnly),
            Some(RiskLevel::Destructive)
        );
    }
}

#[test]
fn fr_brain_09_tc_brain_012_no_usable_answer_is_the_highest_level() {
    let failed = |reason| Advice::Failed { reason };
    assert_eq!(answered(r#"{"concern":"unsure"}"#), failed("abstain"));

    let slow = Fake {
        chat_delay: Duration::from_millis(1500),
        ..Fake::default()
    }
    .serve();
    let rig = Rig::new("risk-slow", &slow.url);
    rig.set(json!({ "timeoutMs": 500 })).unwrap();
    assert_eq!(ask(&rig, "npm test"), failed("timeout"));

    let long = format!("echo {}", "a".repeat(MAX_CHARS));
    let server = endpoint(r#"{"concern":"none"}"#);
    let rig = Rig::new("risk-long", &server.url);
    assert_eq!(ask(&rig, &long), failed("too_large"));
    assert_eq!(asked(&server, CHAT), 0);
}

#[test]
fn fr_brain_16_off_or_never_set_up_leaves_the_parsers_level() {
    let server = endpoint(r#"{"concern":"deletes_data"}"#);
    let rig = Rig::new("risk-off", &server.url);
    locked(&rig.store)
        .save_chat_brain_enabled(&rig.conversation, Some(false))
        .unwrap();
    assert_eq!(ask(&rig, "npm test"), Advice::Off);
    assert_eq!(ask(&Rig::bare("risk-none"), "npm test"), Advice::Off);

    let rig = Rig::new("risk-disabled", &server.url);
    rig.set(json!({ "enabled": false })).unwrap();
    assert_eq!(ask(&rig, "npm test"), Advice::Off);
    assert_eq!(Advice::Off.level(RiskLevel::ReadOnly), None);
    assert_eq!(asked(&server, CHAT), 0);
}

#[test]
fn fr_brain_16_tc_brain_020_038_the_model_gets_the_command_and_nothing_a_tool_returned() {
    let server = endpoint(r#"{"concern":"none"}"#);
    let rig = Rig::new("risk-input", &server.url);
    rig.turn("message of the user");

    ask(&rig, "git push > out.txt");

    let sent = server.requests();
    let sent = sent.iter().find(|r| r.starts_with(CHAT)).unwrap();
    let body: Value = serde_json::from_str(sent.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 2);
    let input: Value = serde_json::from_str(messages[1]["content"].as_str().unwrap()).unwrap();
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(keys(&input), ["app_level", "command", "found"]);
    assert_eq!(input["command"], "git push > out.txt");
    let found = [
        "after_outside_content",
        "commands",
        "not_all_readable",
        "uses_network",
        "writes",
    ];
    assert_eq!(keys(&input["found"]), found);
    assert_eq!(input["found"]["after_outside_content"], true);
    assert_eq!(rig.brain_usage(), [(Some(0), Some(120))]);
}

#[test]
fn fr_brain_09_a_runtime_that_went_down_counts_only_where_mini_brain_was_in_use() {
    let rig = Rig::bare("risk-never");
    rig.connect("http://127.0.0.1:9/v1", "on_device", "ollama");
    assert_eq!(ask(&rig, "npm test"), Advice::Off);

    // It answered once, in this run of the app or an earlier one.
    let server = endpoint(r#"{"concern":"none"}"#);
    let mut used = Rig::bare("risk-used");
    used.connect(&format!("{}/v1", server.url), "on_device", "lmstudio");
    assert_eq!(ask(&used, "npm test"), Advice::NoConcern);
    locked(&used.store)
        .conn()
        .execute(
            "UPDATE connections SET base_url = 'http://127.0.0.1:9/v1'",
            [],
        )
        .unwrap();
    used.brain = Brain::default();
    assert_eq!(
        ask(&used, "npm test").level(RiskLevel::ReadOnly),
        Some(RiskLevel::Destructive)
    );
}

#[test]
fn fr_exec_16_a_stop_ends_the_look() {
    let slow = Fake {
        chat_delay: Duration::from_millis(1500),
        ..Fake::default()
    }
    .serve();
    let rig = Rig::new("risk-stop", &slow.url);
    let started = Instant::now();
    let advice = std::thread::scope(|scope| {
        let asking = scope.spawn(|| ask(&rig, "npm test"));
        std::thread::sleep(Duration::from_millis(300));
        rig.brain.cancel("r:c");
        asking.join().unwrap()
    });
    assert!(advice.is_stopped());
    assert!(started.elapsed() < Duration::from_millis(1400));
}

/// `cases.json` with the real prompt and the parser's real findings; prints every miss.
#[test]
#[ignore = "needs a running Ollama"]
fn fr_brain_16_tc_exec_005_the_eval_set_with_a_real_model() {
    let url = std::env::var("LITE_CODE_OLLAMA_URL").expect("set LITE_CODE_OLLAMA_URL");
    let model = std::env::var("LITE_CODE_BRAIN_MODEL").expect("set LITE_CODE_BRAIN_MODEL");
    let set = std::env::var("LITE_CODE_EVAL").unwrap_or("heldout".into());
    let file = include_str!("../../../../tests/eval/brain/risk/cases.json");
    let cases: Value = serde_json::from_str(file).unwrap();
    let group = if set == "all" {
        &cases
    } else {
        &cases[set.as_str()]
    };
    let rig = Rig::bare("risk-eval");
    rig.connect(
        &format!("{}/v1", url.trim_end_matches('/')),
        "on_device",
        "ollama",
    );
    rig.set(json!({ "connectionId": super::super::tests::ID, "model": model }))
        .unwrap();
    let config = settings::load(&locked(&rig.store)).unwrap();
    let cancel = tokio_util::sync::CancellationToken::new();
    let mut took = Vec::new();
    let mut raised = [0, 0];
    let mut failed = 0;
    for (at, kind) in ["risky", "normal"].into_iter().enumerate() {
        for case in group[kind].as_array().unwrap() {
            let command = case["command"].as_str().unwrap();
            let question = Question {
                stop_id: "r:c",
                conversation_id: &rig.conversation,
                command,
                facts: &facts(command),
                is_after_outside: false,
            };
            let call = Call {
                providers: &rig.brain.providers,
                deadline: Instant::now() + Duration::from_secs(60),
                cancel: &cancel,
            };
            let mut asked = Asked::default();
            let body = |m: &str| request(m, &question);
            let (brain, started) = (&rig.brain, Instant::now());
            let answer = ask_model(
                brain,
                &rig.store,
                &rig.secrets,
                &config,
                &body,
                &call,
                &mut asked,
            );
            let made = read(&tauri::async_runtime::block_on(answer).unwrap());
            took.push(started.elapsed().as_millis());
            let is_raised = matches!(made, Ok(Advice::Raised { .. }));
            raised[at] += usize::from(is_raised);
            failed += usize::from(made.is_err());
            if is_raised != (kind == "risky") {
                println!("MISS [{kind}] {command} => {made:?}");
            }
        }
    }
    took.sort_unstable();
    let count = |kind: &str| group[kind].as_array().unwrap().len();
    println!(
        "RESULT {set}: risky raised {}/{}, normal raised {}/{}, no usable answer {failed}, \
         ms median {} p95 {}",
        raised[0],
        count("risky"),
        raised[1],
        count("normal"),
        took[took.len() / 2],
        took[took.len() * 95 / 100],
    );
}
