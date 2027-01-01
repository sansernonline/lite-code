//! Each function has a switch of its own (FR-BRAIN-03).
use super::*;
use crate::brain::risk::{advise, Advice, Concern, Question};
use crate::policy::{facts_of, Action, ActorType, Caller, PolicyConfig, Request, Tool, TurnTaint};
use crate::store::{Category, NewMemory, Tier};

const GO_ON: &str = "ทำต่อ";
const ASKS: &str = "โปรเจกต์นี้ใช้ฐานข้อมูลอะไร";
const FACT: &str = "โปรเจกต์นี้ใช้ PostgreSQL 16";
const ALL: [&str; 5] = ["intent", "memory", "rewrite", "risk", "route"];

/// Which function a request to the model is of.
fn function_of(request: &str) -> &'static str {
    let marks = [
        ("brain_rewrite", "rewrite"),
        ("brain_route", "route"),
        ("memory_notes", "memory"),
        ("brain_risk", "risk"),
    ];
    let found = marks.into_iter().find(|(mark, _)| request.contains(mark));
    found.map_or("intent", |(_, name)| name)
}

/// A runtime that answers every function.
fn runtime() -> Server {
    Server::route(|request, stream| {
        let content = match function_of(request) {
            "rewrite" => r#"{"status":"unclear","refs":[],"missing":["topic"]}"#,
            "route" => r#"{"covered":false,"refs":[],"sure":0.1}"#,
            "memory" => r#"{"items":[]}"#,
            "risk" => r#"{"concern":"deletes_data"}"#,
            _ if request.contains(ASKS) => r#"{"intent":"question"}"#,
            _ => GOOD,
        };
        let fake = Fake {
            content: content.into(),
            ..Fake::default()
        };
        let (status, body) = fake.reply(request);
        answer(status, "", &body)(stream);
    })
}

fn rig(name: &str) -> (Server, Rig) {
    let server = runtime();
    let rig = Rig::new(name, &server.url);
    let fact = NewMemory {
        tier: Tier::Session,
        category: Category::Goal,
        text: FACT.into(),
    };
    let store = locked(&rig.store);
    store.add_memory(Some(&rig.conversation), &fact).unwrap();
    drop(store);
    (server, rig)
}

fn switch(rig: &Rig, name: &str, is_on: bool) -> Settings {
    rig.choose(json!({ "functions": { name: is_on } })).unwrap()
}

fn advice(rig: &Rig) -> Advice {
    let caller = Caller::new(ActorType::Agent, "t", &[Tool::Shell]).unwrap();
    let action = Action::Shell("npm test".into());
    let request = Request::from_caller(caller, action, TurnTaint::after(vec![]));
    let facts = facts_of(&request, &PolicyConfig::default()).unwrap();
    let question = Question {
        stop_id: "r:c",
        conversation_id: &rig.conversation,
        command: "npm test",
        facts: &facts,
        is_after_outside: false,
    };
    let asked = advise(&rig.store, &rig.secrets, &rig.brain, &question);
    tauri::async_runtime::block_on(asked).0
}

/// A message with every call the app makes about it, whatever the switches say.
fn message(rig: &Rig, text: &str) -> (Outcome, Option<Proposal>, Noted) {
    let turn = rig.turn(text);
    let (outcome, _) = rig.run_all(&turn, false);
    let large = LargeModel {
        tokens_in: 10,
        price_in_micros: None,
        price_out_micros: None,
    };
    let (store, secrets, brain) = (&rig.store, &rig.secrets, &rig.brain);
    tauri::async_runtime::block_on(async {
        let proposal = propose(store, secrets, brain, &turn).await.unwrap().0;
        let here = answer_here(store, secrets, brain, &turn, &large).await;
        assert_eq!(here.unwrap().0, None);
        let reply = json!([{ "type": "text", "text": "ครับ" }]).to_string();
        locked(store)
            .save_answer(&turn, &reply, "complete", "m")
            .unwrap();
        let noted = take_notes(store, secrets, brain, &turn).await.unwrap();
        (outcome, proposal, noted)
    })
}

/// The functions that reached the model, of a message to work on, a question and a command.
fn reached(server: &Server, rig: &Rig) -> Vec<&'static str> {
    let before = server.requests().len();
    message(rig, GO_ON);
    message(rig, ASKS);
    advice(rig);
    let requests = server.requests();
    let chats = requests[before..].iter().filter(|r| r.starts_with(CHAT));
    let mut names: Vec<&str> = chats.map(|request| function_of(request)).collect();
    names.sort_unstable();
    names.dedup();
    names
}

#[test]
fn fr_brain_03_tc_brain_004_an_off_function_is_not_called_and_the_others_are() {
    let (server, rig) = rig("fn-each");
    assert_eq!(reached(&server, &rig), ALL);
    let cases = [
        // The two that need what it finds stop with it.
        ("intent", vec!["memory", "risk"]),
        ("rewrite", vec!["intent", "memory", "risk", "route"]),
        ("route", vec!["intent", "memory", "rewrite", "risk"]),
        ("memory", vec!["intent", "rewrite", "risk", "route"]),
        ("risk", vec!["intent", "memory", "rewrite", "route"]),
    ];
    for (off, expected) in cases {
        switch(&rig, off, false);

        assert_eq!(reached(&server, &rig), expected, "{off} off");

        switch(&rig, off, true);
    }
    assert_eq!(reached(&server, &rig), ALL);
}

#[test]
fn fr_brain_03_tc_brain_004_the_trace_names_only_the_functions_that_are_on() {
    let (_server, rig) = rig("fn-trace");
    let versions = |rig: &Rig| {
        let (outcome, ..) = message(rig, GO_ON);
        let stored = view(&rig.store, &decision(&outcome).turn_id);
        stored.unwrap().unwrap().prompt_versions
    };
    let all = versions(&rig);
    switch(&rig, "rewrite", false);
    switch(&rig, "risk", false);

    let some = versions(&rig);

    // `null`: on, and there was no need for it.
    assert_eq!(all["rewrite"], "PR-BRAIN-REWRITE-001 v1");
    assert_eq!([all.get("route"), all.get("risk")], [Some(&Value::Null); 2]);
    assert_eq!(some["intent"], "PR-BRAIN-INTENT-001 v2");
    assert_eq!(some.get("route"), Some(&Value::Null));
    assert_eq!([some.get("rewrite"), some.get("risk")], [None, None]);
}

#[test]
fn fr_brain_03_tc_brain_025_with_all_off_the_message_goes_as_typed_and_nothing_is_shown() {
    let (server, rig) = rig("fn-none");
    for name in ALL {
        switch(&rig, name, false);
    }
    let before = server.requests().len();

    let (outcome, proposal, noted) = message(&rig, GO_ON);

    assert_eq!(outcome.state, State::Off);
    assert!(outcome.decision.is_none() && !outcome.is_notice_due);
    assert!(proposal.is_none());
    assert_eq!(noted.reason, Some("off"));
    assert_eq!(advice(&rig), Advice::Off);
    assert_eq!(server.requests().len(), before);
    assert_eq!(rig.brain_usage(), []);
    let shown = status(&rig.store, &rig.secrets, &rig.brain).unwrap();
    assert!(shown.last.is_none() && shown.paused.is_none());
    assert_eq!((shown.sample_count, shown.p95_ms), (0, None));
}

#[test]
fn fr_brain_03_every_function_is_on_until_it_is_switched_off_but_the_one_not_measured() {
    let (_server, rig) = rig("fn-default");
    let shown = |rig: &Rig| serde_json::to_value(settings(&rig.store).unwrap()).unwrap();
    let mut on = json!({
        "intent": true, "rewrite": true, "route": true, "memory": true, "risk": true, "context": false,
    });
    assert_eq!(shown(&rig)["functions"], on);

    switch(&rig, "route", false);

    on["route"] = json!(false);
    assert_eq!(shown(&rig)["functions"], on);
    let store = locked(&rig.store);
    store
        .save_setting("brain.functions.route", &json!("no"))
        .unwrap();
    drop(store);
    on["route"] = json!(true);
    assert_eq!(shown(&rig)["functions"], on);
}

#[test]
fn fr_brain_03_a_function_without_a_switch_is_refused() {
    let change = json!({ "functions": { "skill": false } });

    assert!(serde_json::from_value::<Change>(change).is_err());
}

#[test]
fn fr_brain_03_tc_brain_004_the_switch_of_all_and_of_the_chat_win() {
    let (server, rig) = rig("fn-win");
    switch(&rig, "route", true);
    rig.choose(json!({ "enabled": false })).unwrap();
    let all_off = reached(&server, &rig);
    rig.choose(json!({ "enabled": true })).unwrap();
    let store = locked(&rig.store);
    store
        .save_chat_brain_enabled(&rig.conversation, Some(false))
        .unwrap();
    drop(store);

    let chat_off = reached(&server, &rig);

    assert!(all_off.is_empty() && chat_off.is_empty());
}

#[test]
fn fr_brain_03_16_risk_advice_does_not_need_the_intent() {
    let (_server, rig) = rig("fn-risk");
    switch(&rig, "intent", false);

    let concern = Concern::DeletesData;
    assert_eq!(advice(&rig), Advice::Raised { concern });
}

#[test]
fn fr_brain_03_switching_the_notes_off_stops_those_being_taken() {
    let (_server, rig) = rig("fn-notes");
    let taking = rig.brain.begin_notes();
    switch(&rig, "risk", false);
    let kept = taking.is_cancelled();

    switch(&rig, "memory", false);

    assert_eq!([kept, taking.is_cancelled()], [false, true]);
}

/// The switch is pressed while the model is being asked.
#[test]
fn fr_brain_03_switched_off_during_the_call_nothing_is_kept_loaded_or_told() {
    let offs = [
        json!({ "functions": { "intent": false } }),
        json!({ "enabled": false }),
    ];
    for (at, off) in offs.into_iter().enumerate() {
        let fake = Fake {
            chat_delay: Duration::from_millis(1200),
            ..Fake::ollama()
        };
        let server = fake.serve();
        let rig = Rig::bare(&format!("fn-during{at}"));
        rig.connect(&format!("{}/v1", server.url), "on_device", "ollama");
        rig.set(json!({ "connectionId": ID, "model": MODEL, "timeoutMs": 5000 }))
            .unwrap();
        let turn = rig.turn("hi");

        let (_, after) = std::thread::scope(|scope| {
            let running = scope.spawn(|| rig.run_all(&turn, false));
            while asked(&server, CHAT) == 0 {
                std::thread::sleep(Duration::from_millis(10));
            }
            rig.choose(off).unwrap();
            running.join().unwrap()
        });

        assert!(after.hold.is_none(), "case {at}");
    }
}

/// Also when the switch is pressed after the answer: it is looked at once, just before the call.
#[test]
fn fr_brain_03_a_function_switched_off_meanwhile_keeps_no_model_loaded() {
    let content = r#"{"status":"unclear","refs":[],"missing":["topic"]}"#;
    let offs = [
        Some(json!({ "functions": { "rewrite": false } })),
        Some(json!({ "functions": { "intent": false } })),
        Some(json!({ "enabled": false })),
        // The chat's own switch.
        None,
    ];
    let holds = |server: &Server| asked(server, "POST /api/generate ");
    for (at, off) in offs.into_iter().enumerate() {
        let shared = Arc::new(Mutex::new(Fake::ollama()));
        let server = serve_shared(shared.clone());
        let rig = Rig::bare(&format!("fn-hold{at}"));
        rig.connect(&format!("{}/v1", server.url), "on_device", "ollama");
        rig.set(json!({ "connectionId": ID, "model": MODEL, "timeoutMs": 5000 }))
            .unwrap();
        let turn = rig.turn(GO_ON);
        rig.run_all(&turn, false);
        shared.lock().unwrap().content = content.into();
        let asking = propose(&rig.store, &rig.secrets, &rig.brain, &turn);
        let (proposal, hold) = tauri::async_runtime::block_on(asking).unwrap();
        assert!(proposal.is_some());
        let before = holds(&server);

        match off {
            Some(off) => _ = rig.set(off).unwrap(),
            None => locked(&rig.store)
                .save_chat_brain_enabled(&rig.conversation, Some(false))
                .unwrap(),
        }
        let sent = hold.unwrap();
        let sent = sent.send(&rig.store, &rig.secrets, &rig.brain);
        tauri::async_runtime::block_on(sent);

        assert_eq!(holds(&server), before, "case {at}");
    }
}

#[test]
fn fr_brain_03_the_trace_names_the_older_turns_only_when_that_is_on() {
    let (_server, rig) = rig("fn-context");
    let versions = |rig: &Rig| {
        let turn = rig.turn(GO_ON);
        rig.run_all(&turn, false);
        let stored = view(&rig.store, &turn).unwrap().unwrap();
        stored.prompt_versions
    };
    assert_eq!(versions(&rig).get("context"), None);

    switch(&rig, "context", true);

    assert_eq!(versions(&rig).get("context"), Some(&Value::Null));
}

#[test]
fn fr_brain_03_trouble_of_a_call_switched_off_meanwhile_is_told_only_after_on() {
    let fake = Fake {
        status: "500 Internal Server Error",
        chat_delay: Duration::from_millis(1200),
        ..Fake::default()
    };
    let server = fake.serve();
    let rig = Rig::new("fn-during-trouble", &server.url);
    let turn = rig.turn("hi");

    let (outcome, _) = std::thread::scope(|scope| {
        let running = scope.spawn(|| rig.run_all(&turn, false));
        while asked(&server, CHAT) == 0 {
            std::thread::sleep(Duration::from_millis(10));
        }
        switch(&rig, "intent", false);
        running.join().unwrap()
    });
    switch(&rig, "intent", true);

    assert!(!outcome.is_notice_due);
    assert!(rig.ask("hi").is_notice_due);
}
