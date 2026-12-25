//! What a request shows and what happens once it is taken.
use super::allowance::break_table;
use super::*;
use crate::tools::engine::Call;
use crate::tools::events;
use crate::tools::exec::{Raw, MAX_RESULT_CHARS};
use crate::tools::messages;

#[test]
fn fr_tool_10_s9_the_request_shows_the_folder_the_parsed_url_and_hidden_characters() {
    let rig = Rig::new("s9");

    rig.call("r", Func::Shell, shell("echo \u{202e}abc"));
    rig.call(
        "r",
        Func::Web,
        json!({ "url": "HTTP://Exämple.invalid/a b" }),
    );

    let titles: Vec<String> = rig
        .tools
        .pending(None)
        .into_iter()
        .map(|p| p.title)
        .collect();
    let folder = rig.ws.0.canonicalize().unwrap().display().to_string();
    let folder = folder.trim_start_matches(r"\\?\");
    let (run, web) = (&titles[0], &titles[1]);
    assert!(
        run.contains(r"\u{202E}") && !run.contains('\u{202e}'),
        "{run}"
    );
    assert!(run.contains(folder), "{run}");
    assert!(web.contains("http://xn--exmple-cua.invalid/a%20b"), "{web}");
}

#[test]
fn fr_tool_11_a_switch_for_an_unknown_chat_says_so() {
    let rig = Rig::new("unknownchat");

    let set = rig
        .tools
        .set_thread_tool(rig.host(), "nope", "builtin:web", false);
    let called = rig.call_in("nope", "r", Func::Shell, shell("echo a"));

    assert_eq!(set.unwrap_err(), messages::UNKNOWN_CHAT);
    assert_eq!(refusal(called), messages::UNKNOWN_CHAT);
}

#[test]
fn fr_tool_10_once_a_request_is_taken_a_failure_is_an_outcome_that_says_nothing_ran() {
    let rig = Rig::new("aftertake");
    let id = pending_id(rig.call("r", Func::Shell, shell("echo x>>count.txt")));
    break_table(&rig, "audit_events");

    let outcome = rig.decide(&id, Answer::Approve, Scope::ThisCall).unwrap();

    let told = messages::not_run(messages::STORE_FAILED);
    assert_eq!(refusal(outcome), told);
    assert!(!rig.ws.0.join("count.txt").exists());
}

#[test]
fn fr_stat_08_the_pending_events_carry_what_the_spec_names() {
    let rig = Rig::new("events");
    let path = rig.ws.0.join("out.txt");
    rig.call("r", Func::Write, write(&path, "x"));
    let open = rig.tools.pending(None);

    let asked = events::created(&open[0]);
    let told = events::resolved(&open[0].pending_id, Answer::Reject);

    assert_eq!(asked["kind"], "write_approval");
    assert_eq!(asked["workItemId"], rig.chat.as_str());
    assert!(asked["risk"].is_u64(), "{asked}");
    assert_eq!(told["resolution"], "rejected");
}

#[test]
fn fr_stat_08_the_pending_list_one_and_summary_show_the_waiting_requests() {
    let rig = Rig::new("pendingread");
    let other = new_conversation(&rig.store.lock().unwrap(), "two");
    let first = pending_id(rig.call("r", Func::Shell, shell("echo a")));
    let second = pending_id(rig.call_in(&other, "r", Func::Shell, shell("echo b")));

    let listed: Vec<String> = rig
        .tools
        .pending(None)
        .into_iter()
        .map(|p| p.pending_id)
        .collect();
    let one = rig.tools.pending_one(&second).unwrap();
    let all = rig.tools.summary(None);
    let of_other = rig.tools.summary(Some(&other));
    let none = rig.tools.summary(Some("nobody"));

    assert_eq!(listed, [first.clone(), second.clone()]);
    assert_eq!(one.pending_id, second);
    assert_eq!(
        rig.tools.pending_one("nope").unwrap_err(),
        messages::PENDING_NOT_FOUND
    );
    assert_eq!(all.count, 2);
    assert_eq!(all.first.unwrap().pending_id, first);
    assert!(all.oldest_waiting_since.is_some());
    assert_eq!(of_other.count, 1);
    assert_eq!((none.count, none.oldest_waiting_since), (0, None));
}

#[test]
fn fr_tool_01_the_notes_about_a_run_survive_the_cut() {
    let rig = Rig::new("notes");
    let call = Call {
        conversation_id: rig.chat.clone(),
        run_id: "r".into(),
        call_id: "c".into(),
        name: "shell".into(),
        args: shell("echo a"),
    };
    let note = "\nsandbox: Network example.invalid";
    let raw = Raw {
        notes: note.into(),
        ..Raw::tool(Func::Shell, "a".repeat(MAX_RESULT_CHARS + 10))
    };

    let result = done(rig.tools.finish(rig.host(), &call, raw));

    assert!(result.truncated);
    assert!(result.content.ends_with(note), "the note was cut off");
    assert_eq!(result.content.chars().count(), MAX_RESULT_CHARS);
}

#[test]
fn fr_tool_01_a_result_shorter_than_the_limit_keeps_its_notes_after_the_output() {
    let rig = Rig::new("shortnotes");
    let call = Call {
        conversation_id: rig.chat.clone(),
        run_id: "r".into(),
        call_id: "c".into(),
        name: "shell".into(),
        args: shell("echo a"),
    };
    let raw = Raw {
        notes: "\nnote".into(),
        ..Raw::tool(Func::Shell, "out".into())
    };

    let result = done(rig.tools.finish(rig.host(), &call, raw));

    assert_eq!(
        (result.content.as_str(), result.truncated),
        ("out\nnote", false)
    );
}
