use super::web::serve;
use super::*;
use crate::proc::messages::STOPPED_REQUEST;
use crate::sandbox::messages::{RUN_READ_ONLY, WRITE_READ_ONLY};
use crate::tools::messages;

#[test]
fn fr_tool_01_tc_tool_001_the_four_tools_each_run_and_answer_with_their_origin() {
    let rig = Rig::new("tool001");
    let notes = rig.file("notes.txt", "hello");
    let (url, address) = serve(vec!["200 OK\r\n\r\nthe test page".into()]);
    *rig.tools.web.allow.lock().unwrap() = Some(address);

    let read = done(rig.call("r", Func::Read, at(&notes)));
    let ran = rig.approve(rig.call("r", Func::Shell, shell("echo hello")));
    let page = rig.approve(rig.call("r", Func::Web, json!({ "url": url })));
    let code = rig.approve(rig.call("r", Func::Code, json!({ "code": "print(2+3)" })));

    assert_eq!(
        (read.content.as_str(), read.origin),
        ("hello", "file_content")
    );
    assert_eq!((ran.content.trim(), ran.exit_code), ("hello", Some(0)));
    assert_eq!(
        (page.content.as_str(), page.http_status),
        ("the test page", Some(200))
    );
    assert_eq!(page.origin, "web_content");
    assert_eq!((code.content.trim(), code.origin), ("5", "tool_result"));
}

#[test]
fn fr_tool_11_tc_tool_013_024_switches_are_per_chat_and_change_the_schema_tokens() {
    let rig = Rig::new("tool013");
    let other = new_conversation(&rig.store.lock().unwrap(), "two");
    let list = |chat: &str| rig.tools.list_tools(rig.host(), Some(chat)).unwrap();
    let set = |chat: &str, group: Group, on| {
        let tools = &rig.tools;
        tools
            .set_thread_tool(rig.host(), chat, group.key(), on)
            .unwrap()
    };
    let all: usize = Group::ALL.iter().map(|g| g.schema_tokens()).sum();
    assert_eq!(list(&other)["toolSchemaTokens"], all);
    assert!(Group::ALL.iter().all(|g| g.schema_tokens() > 0));

    let without_shell = set(&rig.chat, Group::Shell, false);
    assert_eq!(without_shell, all - Group::Shell.schema_tokens());
    let mut left = without_shell;
    for group in [Group::Fs, Group::Web, Group::Code] {
        left = set(&rig.chat, group, false);
    }

    assert_eq!(left, 0);
    assert_eq!(list(&rig.chat)["toolSchemaTokens"], 0);
    assert_eq!(list(&other)["toolSchemaTokens"], all);
    assert_eq!(set(&rig.chat, Group::Web, true), Group::Web.schema_tokens());
}

#[test]
fn fr_tool_11_a_tool_switched_off_is_refused_by_core_even_when_called_or_approved() {
    let rig = Rig::new("tooloff");
    let waiting = pending_id(rig.call("r", Func::Shell, shell("echo a")));
    let tools = &rig.tools;
    tools
        .set_thread_tool(rig.host(), &rig.chat, "builtin:shell", false)
        .unwrap();

    let called = refusal(rig.call("r", Func::Shell, shell("echo b")));
    let approved = rig
        .decide(&waiting, Answer::Approve, Scope::ThisCall)
        .unwrap();

    assert_eq!(called, messages::TOOL_OFF);
    assert_eq!(refusal(approved), messages::TOOL_OFF);
}

#[test]
fn fr_ease_04_16e_core_lets_a_planning_turn_only_read_even_where_nothing_is_asked() {
    let rig = Rig::new("planning");
    std::fs::create_dir(rig.ws.0.join("free")).unwrap();
    let free = rig.ws.0.join("free").join("a.txt");
    let folder = Rule::Path(rig.ws.0.join("free").display().to_string());
    rig.rule(folder, true).unwrap();
    // An ordinary turn writes here unasked, so what is refused below is refused for the turn.
    done(rig.call("r", Func::Write, write(&free, "old")));
    let question = json!([{ "type": "text", "text": "plan" }]).to_string();
    let turn = {
        let store = rig.store.lock().unwrap();
        store.start_plan(&rig.chat, &question).unwrap().turn_id
    };

    for (func, args) in [
        (Func::Write, write(&free, "new")),
        (Func::Shell, shell("echo a")),
        (Func::Web, json!({ "url": "http://example.invalid/" })),
        (Func::Code, json!({ "language": "python", "code": "1" })),
    ] {
        let refused = refusal(rig.call(&turn, func, args));
        assert_eq!(refused, messages::PLANNING, "{}", func.name());
    }
    assert_eq!(std::fs::read_to_string(&free).unwrap(), "old");

    let read = rig.call(&turn, Func::Read, json!({ "path": free }));
    assert!(!matches!(read, Outcome::Denied { .. }), "{read:?}");
}

#[test]
fn fr_tool_01_without_a_sandbox_commands_code_and_writes_are_refused_and_reads_work() {
    let rig = Rig::on("nosandbox", Box::new(FakeBackend::unavailable("off")));
    let notes = rig.file("notes.txt", "hello");

    let shell_no = refusal(rig.call("r", Func::Shell, shell("echo a")));
    let code_no = refusal(rig.call("r", Func::Code, json!({ "code": "print(1)" })));
    let write_no = refusal(rig.call("r", Func::Write, write(&notes, "x")));

    assert_eq!(shell_no, RUN_READ_ONLY);
    assert_eq!(code_no, RUN_READ_ONLY);
    assert_eq!(write_no, WRITE_READ_ONLY);
    assert!(rig.tools.pending(None).is_empty());
    assert_eq!(done(rig.call("r", Func::Read, at(&notes))).content, "hello");
}

#[test]
fn fr_tool_01_a_machine_without_the_interpreter_is_told_so_and_nothing_is_downloaded() {
    let mut rig = Rig::new("nopython");
    rig.tools.search_path = Some(rig.ws.0.clone().into_os_string());

    let told = refusal(rig.call("r", Func::Code, json!({ "code": "print(1)" })));

    assert_eq!(told, messages::NO_INTERPRETER);
    assert!(rig.tools.pending(None).is_empty());
}

#[test]
fn fr_tool_01_a_malformed_call_is_answered_for_the_model_to_correct() {
    let rig = Rig::new("badargs");

    let no_path = done(rig.call("r", Func::Read, json!({ "file": "x" })));
    let relative = done(rig.call("r", Func::Read, json!({ "path": "notes.txt" })));

    assert_eq!(no_path.content, messages::bad_arguments("fs_read"));
    assert_eq!(relative.content, messages::NOT_ABSOLUTE);
}

#[test]
fn fr_tool_01_results_are_masked_cut_and_labelled() {
    let rig = Rig::new("mask");
    let secret = rig.file("mail.txt", "write to someone@example.com");
    let long = rig.file("long.txt", &"ก".repeat(40_000));

    let masked = done(rig.call("r", Func::Read, at(&secret)));
    let cut = done(rig.call("r", Func::Read, at(&long)));
    let found = done(rig.call(
        "r",
        Func::Search,
        json!({ "path": rig.ws.0, "query": "write" }),
    ));
    let listed = done(rig.call("r", Func::List, at(&rig.ws.0)));

    assert_eq!(masked.content, "write to [email]");
    assert_eq!((cut.content.chars().count(), cut.truncated), (30_000, true));
    assert!(!found.content.contains("example.com"), "{}", found.content);
    assert_eq!(listed.content, "long.txt\nmail.txt");
}

#[test]
fn fr_exec_16_after_the_emergency_stop_nothing_runs_until_resume() {
    let rig = Rig::new("stop");
    let notes = rig.file("notes.txt", "hello");
    let waiting = pending_id(rig.call("r", Func::Shell, shell("echo a")));

    rig.tools.on_emergency_stop(&rig.runner);
    let read = refusal(rig.call("r", Func::Read, at(&notes)));
    let decided = rig.decide(&waiting, Answer::Approve, Scope::ThisCall);

    assert_eq!(read, STOPPED_REQUEST);
    assert_eq!(decided.unwrap_err(), STOPPED_REQUEST);
    rig.runner.resume_all();
    assert_eq!(done(rig.call("r", Func::Read, at(&notes))).content, "hello");
}
