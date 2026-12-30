//! Mini Brain's second opinion on a command, from the gate's side (FR-EXEC-05, FR-BRAIN-09, 16, 17).
use super::*;
use crate::brain::risk::{Advice, Concern};
use crate::policy::CautionLevel;
use std::sync::Arc;

const RAISED: Advice = Advice::Raised {
    concern: Concern::DeletesData,
};
const FAILED: Advice = Advice::Failed { reason: "timeout" };

/// The advice of each command in turn (the last one repeats), and the commands it was asked about.
fn advised(name: &str, advice: Vec<Advice>) -> (Rig, Arc<Mutex<Vec<String>>>) {
    let rig = Rig::new(name);
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    rig.tools.on_command(Arc::new(move |question| {
        let mut seen = seen.lock().unwrap();
        seen.push(question.command.to_string());
        advice[(seen.len() - 1).min(advice.len() - 1)].clone()
    }));
    (rig, asked)
}

fn run(rig: &Rig, command: &str) -> Outcome {
    rig.call("r", Func::Shell, json!({ "command": command }))
}

/// The user typed this command as one that need not ask.
fn allow_echo(rig: &Rig) {
    let rule = Rule::Command("echo a".into());
    rig.rule(rule, true).unwrap();
    rig.policy.lock().unwrap().caution = CautionLevel::AllowListed;
}

fn card(rig: &Rig) -> Value {
    serde_json::to_value(rig.tools.pending(None).last().unwrap()).unwrap()
}

#[test]
fn fr_exec_05_tc_exec_005_a_raise_is_one_level_and_holds_an_allowed_command() {
    let (rig, _) = advised("raise", vec![RAISED]);
    let plain = Rig::new("raise-plain");
    pending_id(run(&plain, "echo a"));
    let own = plain.tools.pending(None)[0].risk.unwrap();
    allow_echo(&plain);
    done(run(&plain, "echo a"));

    allow_echo(&rig);
    pending_id(run(&rig, "echo a"));

    let card = card(&rig);
    assert_eq!(card["risk"], own + 1);
    assert_eq!(
        card["advice"],
        json!({ "kind": "raised", "concern": "deletes_data" })
    );
    assert_eq!(card["asksEveryTime"], false);
}

#[test]
fn fr_brain_09_tc_brain_012_a_failed_look_is_the_highest_level_and_asks() {
    let (rig, _) = advised("failed", vec![FAILED]);
    allow_echo(&rig);

    pending_id(run(&rig, "echo a"));

    let card = card(&rig);
    assert_eq!(card["risk"], 3);
    assert_eq!(
        card["advice"],
        json!({ "kind": "failed", "reason": "timeout" })
    );
}

#[test]
fn nfr_sec_08_tc_nfr_066_tc_exec_006_no_concern_neither_allows_nor_lowers() {
    let (rig, _) = advised("safe", vec![Advice::NoConcern]);
    let plain = Rig::new("safe-plain");

    for rig in [&rig, &plain] {
        std::fs::create_dir(rig.ws.0.join("data")).unwrap();
        pending_id(run(rig, "rm -r data/"));
    }

    assert_eq!(
        rig.tools.pending(None)[0].risk,
        plain.tools.pending(None)[0].risk
    );
    assert_eq!(rig.tools.pending(None).len(), 1);
    assert!(rig.ws.0.join("data").exists());
}

#[test]
fn fr_exec_05_a_run_wide_yes_does_not_cover_a_raised_command() {
    let raised = [Advice::NoConcern, RAISED].map(|advice| {
        let (rig, _) = advised("runwide", vec![advice]);
        let func = Func::Shell;
        let (chat, folder) = (&rig.chat, &rig.tools.checkpoints);
        rig.tools
            .state()
            .run(chat, "r", folder)
            .allowed
            .insert(func);
        matches!(run(&rig, "echo a"), Outcome::AwaitingApproval { .. })
    });
    assert_eq!(raised, [false, true]);
}

/// After these answers, whether a command the user allowed still asks. The commands before it are not
/// allowed, so they only wait and put nothing from outside in the chat.
fn asks_after(name: &str, before: &[Advice]) -> (Rig, bool) {
    let mut advice = before.to_vec();
    advice.push(Advice::NoConcern);
    let (rig, _) = advised(name, advice);
    allow_echo(&rig);
    for _ in before {
        let id = pending_id(run(&rig, "echo b"));
        rig.decide(&id, Answer::Reject, Scope::ThisCall).unwrap();
    }
    let asks = matches!(run(&rig, "echo a"), Outcome::AwaitingApproval { .. });
    (rig, asks)
}

#[test]
fn fr_brain_17_tc_brain_021_039_three_in_a_row_make_the_chat_ask_every_time() {
    let clean = Advice::NoConcern;
    let (_, asks) = asks_after("brake2", &[RAISED, RAISED]);
    assert!(!asks, "two in a row change nothing");
    let (_, asks) = asks_after("brake-row", &[RAISED, RAISED, clean, RAISED, RAISED]);
    assert!(!asks, "a command without a concern starts the row again");
    let (_, asks) = asks_after("brake-fail", &[FAILED, FAILED, FAILED]);
    assert!(!asks, "no answer says nothing of the command");

    let (rig, asks) = asks_after("brake3", &[RAISED, FAILED, RAISED, RAISED]);

    assert!(asks);
    let card = card(&rig);
    assert_eq!(card["asksEveryTime"], true);
    assert_eq!(card["advice"], json!({ "kind": "no_concern" }));
    let notes = rig.file("a.txt", "a");
    pending_id(rig.call("r", Func::Read, json!({ "path": notes })));
    let other = new_conversation(&rig.store.lock().unwrap(), "two");
    done(rig.call_in(&other, "r", Func::Shell, json!({ "command": "echo a" })));
}

#[test]
fn fr_brain_17_twenty_in_all_make_the_chat_ask_every_time() {
    let some = |count| vec![[RAISED, Advice::NoConcern]; count].concat();

    assert!(!asks_after("brake19", &some(19)).1);
    assert!(asks_after("brake20", &some(20)).1);
}

#[test]
fn fr_brain_16_only_commands_below_the_top_level_are_asked_about_and_once() {
    let (rig, asked) = advised("which", vec![Advice::NoConcern]);
    rig.file("a.txt", "a");

    rig.call("r", Func::Read, json!({ "path": "a.txt" }));
    rig.call("r", Func::Write, json!({ "path": "b.txt", "content": "b" }));
    run(&rig, "rm -rf data");
    let id = pending_id(run(&rig, "echo a"));
    rig.decide(&id, Answer::Approve, Scope::ThisCall).unwrap();
    rig.call(
        "r",
        Func::Code,
        json!({ "language": "python", "code": "print(1)" }),
    );

    assert_eq!(*asked.lock().unwrap(), ["echo a"]);
}

#[test]
fn fr_brain_16_tc_brain_020_the_reason_is_on_record_and_the_level_not_lowered() {
    let (rig, _) = advised("record", vec![RAISED]);

    run(&rig, "echo a");

    let rows = rig.store.lock().unwrap().audit_events().unwrap();
    let details = rows.iter().map(|r| format!("{r:?}")).collect::<String>();
    assert!(details.contains("brainReason") && details.contains("deletes_data"));
}

#[test]
fn fr_exec_16_a_stop_during_the_look_runs_nothing_and_leaves_no_request() {
    let stopped = Advice::Failed {
        reason: "cancelled",
    };
    let (rig, _) = advised("stopped", vec![stopped]);
    allow_echo(&rig);

    let outcome = run(&rig, "echo a");

    assert!(matches!(outcome, Outcome::Denied { .. }), "{outcome:?}");
    assert!(rig.tools.pending(None).is_empty());
}

#[test]
fn fr_tool_11_a_tool_switched_off_during_the_look_does_not_run() {
    let rig = Arc::new(Rig::new("offmidway"));
    allow_echo(&rig);
    let weak = Arc::downgrade(&rig);
    rig.tools.on_command(Arc::new(move |question| {
        let rig = weak.upgrade().unwrap();
        let off =
            rig.tools
                .set_thread_tool(rig.host(), question.conversation_id, "builtin:shell", false);
        off.unwrap();
        Advice::NoConcern
    }));

    let outcome = run(&rig, "echo a");

    assert!(matches!(outcome, Outcome::Denied { .. }), "{outcome:?}");
}

#[test]
fn fr_brain_17_the_brake_holds_against_a_run_wide_yes_and_for_the_web() {
    let (rig, _) = advised("brakewide", vec![RAISED, RAISED, RAISED, Advice::NoConcern]);
    let allow = |func| {
        let (chat, folder) = (&rig.chat, &rig.tools.checkpoints);
        rig.tools
            .state()
            .run(chat, "r", folder)
            .allowed
            .insert(func);
    };
    allow(Func::Shell);
    allow(Func::Web);
    for _ in 0..3 {
        pending_id(run(&rig, "echo a"));
    }

    pending_id(run(&rig, "echo a"));
    let url = json!({ "url": "http://127.0.0.1:9/" });
    pending_id(rig.call("r", Func::Web, url));
}
