//! The emergency stop.
use super::*;
use crate::proc::command::stop_everything;
use crate::proc::messages::STOPPED_REQUEST;
use crate::tools::engine::Call;
use crate::tools::input::Input;

#[test]
fn fr_exec_16_s6_the_emergency_stop_clears_every_allowance_for_a_run() {
    let rig = Rig::new("s6stop");
    let path = rig.ws.0.join("out.txt");
    let id = pending_id(rig.call("r", Func::Write, write(&path, "0")));
    done(rig.decide(&id, Answer::Approve, Scope::ThisRun).unwrap());

    rig.tools.on_emergency_stop(&rig.runner);
    rig.runner.resume_all();

    assert!(is_question(&rig.call("r", Func::Write, write(&path, "1"))));
}

#[test]
fn fr_exec_16_the_emergency_stop_command_cancels_and_records_each_request() {
    let rig = Rig::new("stopcmd");
    let first = pending_id(rig.call("r", Func::Shell, shell("echo a")));
    let second = pending_id(rig.call("r", Func::Shell, shell("echo b")));
    let events = std::cell::RefCell::new(Vec::new());

    stop_everything(
        Some(&rig.tools),
        &rig.runner,
        &Default::default(),
        Some(&rig.store),
        |name, payload| events.borrow_mut().push((name.to_string(), payload)),
    )
    .unwrap();

    let cancelled = |id: &str| json!({ "pendingId": id, "resolution": "cancelled" });
    assert_eq!(
        events.into_inner(),
        [
            ("pending:resolved".to_string(), cancelled(&first)),
            ("pending:resolved".to_string(), cancelled(&second)),
        ]
    );
    let rows = rig.audit();
    let count = rows
        .iter()
        .filter(|(_, a)| a == "pending_cancelled")
        .count();
    assert_eq!(count, 2);
    assert!(rig.tools.pending(None).is_empty());
}

#[test]
fn fr_exec_16_a_request_that_races_the_stop_is_not_left_open() {
    let rig = Rig::new("race");
    let call = Call {
        conversation_id: rig.chat.clone(),
        run_id: "r".into(),
        call_id: "c".into(),
        name: "shell".into(),
        args: shell("echo a"),
    };
    let input = Input::parse(Func::Shell, &call.args).unwrap();
    // The stop lands after `call` looked and before the request is added.
    rig.runner.halt();

    let outcome = rig.tools.ask(rig.host(), &call, Func::Shell, input, None);

    assert_eq!(refusal(outcome), STOPPED_REQUEST);
    assert!(rig.tools.pending(None).is_empty());
}

#[test]
fn nfr_perf_s8_a_search_holds_no_store_lock_and_the_stop_ends_it() {
    let mut rig = Rig::new("searchlock");
    rig.file("a.txt", "needle");
    rig.tools.on_file = Some(|host| {
        assert!(host.store.try_lock().is_ok(), "the store is locked");
        host.runner.halt();
    });
    let args = json!({ "path": rig.ws.0, "query": "needle" });

    let outcome = rig.call("r", Func::Search, args);

    assert_eq!(refusal(outcome), STOPPED_REQUEST);
}
