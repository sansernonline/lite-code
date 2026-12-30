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

    let outcome = rig
        .tools
        .ask(rig.host(), &call, Func::Shell, input, Default::default());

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

#[test]
fn r2_a_command_cut_at_its_time_limit_is_not_done() {
    let rig = Rig::new("cuttime");
    let mut args = shell("ping -n 30 127.0.0.1 > nul");
    args["timeoutSeconds"] = json!(1);

    let result = rig.approve(rig.call("r", Func::Shell, args));

    assert!(result.unfinished && !result.is_error, "{result:?}");
    assert!(
        result.content.contains("อาจทำไปแล้วบางส่วน"),
        "{}",
        result.content
    );
}

#[test]
fn r2_a_command_stopped_midway_may_have_done_part_of_its_work() {
    let rig = Rig::new("cutstop");
    let line = shell("ping -n 30 127.0.0.1 > nul");
    let id = pending_id(rig.call("r", Func::Shell, line));

    let outcome = std::thread::scope(|s| {
        let running = s.spawn(|| rig.decide(&id, Answer::Approve, Scope::ThisCall));
        while rig.runner.processes().is_empty() {
            assert!(!running.is_finished(), "the command did not start");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        rig.runner.stop(rig.runner.processes()[0].run_id);
        running.join().unwrap()
    });

    let result = done(outcome.unwrap());
    assert!(result.unfinished, "{result:?}");
    assert!(
        result.content.contains("อาจทำไปแล้วบางส่วน"),
        "{}",
        result.content
    );
}

#[test]
fn r2_a_command_that_exits_is_finished_whatever_its_code() {
    let rig = Rig::new("cutnone");

    let result = rig.approve(rig.call("r", Func::Shell, shell("exit 3")));

    assert!(!result.unfinished, "{result:?}");
}
