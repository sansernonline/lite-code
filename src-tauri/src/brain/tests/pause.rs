//! The app stops waiting on a computer that is too slow, and finds out when it no longer is (D179).
use super::pace::Paused;
use super::*;

const WAIT_MS: u64 = 300;

struct Slow {
    rig: Rig,
    fake: Arc<Mutex<Fake>>,
    server: Server,
    /// When the model was seen to run here, for each question about that.
    seen_here: HashMap<String, Instant>,
}

impl Slow {
    /// The model has answered once, and from now on takes twice the wait time.
    fn new(name: &str, fake: Fake) -> Self {
        let preset = match fake.tags {
            Some(_) => "ollama",
            None => "lmstudio",
        };
        let fake = Arc::new(Mutex::new(fake));
        let server = serve_shared(fake.clone());
        let rig = Rig::bare(name);
        rig.connect(&format!("{}/v1", server.url), "on_device", preset);
        rig.set(json!({ "connectionId": ID, "model": MODEL, "timeoutMs": 5000 }))
            .unwrap();
        assert_eq!(rig.ask("hi").state, State::Ran);
        rig.set(json!({ "timeoutMs": WAIT_MS })).unwrap();
        let seen_here = locked(&rig.brain.checked).clone();
        let slow = Self {
            rig,
            fake,
            server,
            seen_here,
        };
        slow.takes(WAIT_MS * 2);
        slow
    }

    fn paused(name: &str) -> Self {
        Self::paused_with(name, Fake::default())
    }

    fn paused_with(name: &str, fake: Fake) -> Self {
        let slow = Self::new(name, fake);
        assert_eq!([(); 3].map(|_| slow.reason()), ["timeout"; 3]);
        assert!(slow.shown().is_some(), "the three timeouts are a pause");
        // On a busy machine the server notes a request after its caller gave up on it.
        std::thread::sleep(Duration::from_millis(WAIT_MS * 2));
        slow
    }

    fn takes(&self, ms: u64) {
        self.fake.lock().unwrap().chat_delay = Duration::from_millis(ms);
    }

    /// The second timeout in a row makes the next turn ask again where the model runs. On a busy machine
    /// that alone took the whole wait: the message never left, and such a timeout is rightly not counted.
    fn keep_seen_here(&self) {
        *locked(&self.rig.brain.checked) = self.seen_here.clone();
    }

    /// Of the next turn, without what goes on beside the send.
    fn reason(&self) -> String {
        self.keep_seen_here();
        let outcome = self.rig.ask("hi");
        decision(&outcome).reason.clone().unwrap_or("none".into())
    }

    /// The next turn with everything the app does after it.
    fn turn(&self) -> (Outcome, bool) {
        self.keep_seen_here();
        let (outcome, after) = self.rig.run_all(&self.rig.turn("hi"), false);
        let is_measured = after.measure.is_some();
        self.finish(after);
        (outcome, is_measured)
    }

    fn finish(&self, after: After) {
        let Rig {
            store,
            secrets,
            brain,
            ..
        } = &self.rig;
        tauri::async_runtime::block_on(after.run(store, secrets, brain));
    }

    fn chats(&self) -> usize {
        asked(&self.server, CHAT)
    }

    fn median(&self) -> Option<u64> {
        self.shown().map(|paused| paused.median_ms)
    }

    fn shown(&self) -> Option<Paused> {
        let Rig {
            store,
            secrets,
            brain,
            ..
        } = &self.rig;
        status(store, secrets, brain).unwrap().paused
    }
}

#[test]
fn fr_brain_08_15f_after_three_timeouts_the_message_goes_at_once() {
    let slow = Slow::paused("pause-enter");
    let sent = slow.chats();
    let turn = slow.rig.turn("hi");

    let (outcome, _) = slow.rig.run_all(&turn, false);

    let made = decision(&outcome);
    assert_eq!((outcome.state, slow.chats()), (State::Skipped, sent));
    assert_eq!(slow.rig.reason(&turn).as_deref(), Some("too_slow"));
    assert_eq!(
        (made.fallback.as_str(), made.is_on_device),
        ("timeout", false)
    );
    assert_eq!(made.model.as_deref(), Some(MODEL));
    assert_eq!(made.prompt_versions["intent"], Value::Null);
    assert!(made.duration_ms < WAIT_MS as i64, "{}", made.duration_ms);
}

#[test]
fn fr_brain_08_15f_a_model_never_seen_loaded_does_not_start_the_pause() {
    for tags in [None, Some(json!({}))] {
        let fake = Fake {
            tags: tags.clone(),
            ..Fake::default()
        };
        let slow = Slow::new(&format!("pause-loading{}", tags.is_some()), fake);
        slow.rig.brain.pace.lock().unwrap().lost();

        let reasons = [(); 4].map(|_| slow.reason());

        assert_eq!(reasons, ["timeout"; 4]);
    }
}

#[test]
fn fr_brain_08_15f_what_the_runtime_says_after_a_timeout_shows_that_the_model_is_loaded() {
    let studio = |is_loaded| Fake {
        is_loaded,
        ..Fake::default()
    };
    let cases = [
        (studio(true), "too_slow"),
        (studio(false), "timeout"),
        (Fake::ollama(), "too_slow"),
    ];
    for (at, (fake, expected)) in cases.into_iter().enumerate() {
        let slow = Slow::new(&format!("pause-look{at}"), fake);
        slow.rig.brain.pace.lock().unwrap().lost();
        // The first one is the load.
        for _ in 0..4 {
            slow.turn();
        }

        assert_eq!(slow.reason(), expected, "case {at}");
    }
}

#[test]
fn fr_brain_08_15f_the_first_paused_turn_and_then_every_fifth_is_measured() {
    let slow = Slow::paused("pause-fifth");
    let before = (slow.chats(), slow.rig.brain_usage().len());

    let measured: Vec<bool> = (0..7).map(|_| slow.turn().1).collect();

    assert_eq!(measured, [true, false, false, false, false, true, false]);
    let after = (slow.chats(), slow.rig.brain_usage().len());
    assert_eq!((after.0 - before.0, after.1 - before.1), (2, 2));
}

#[test]
fn fr_brain_08_15f_one_measurement_at_a_time() {
    let slow = Slow::paused("pause-one");
    let (_, running) = slow.rig.run_all(&slow.rig.turn("hi"), false);
    let is_measured = || {
        let (_, after) = slow.rig.run_all(&slow.rig.turn("hi"), false);
        after.measure.is_some()
    };

    let beside = (0..8).any(|_| is_measured());
    slow.finish(running);

    assert_eq!((beside, is_measured()), (false, true));
}

#[test]
fn fr_brain_10_15f_the_answer_of_a_measurement_is_not_stored_and_not_counted() {
    let slow = Slow::paused("pause-unused");
    let sample = || {
        let made = status(&slow.rig.store, &slow.rig.secrets, &slow.rig.brain).unwrap();
        (made.sample_count, made.p95_ms)
    };
    let before = sample();

    let (outcome, is_measured) = slow.turn();

    let turn = &decision(&outcome).turn_id;
    let stored = view(&slow.rig.store, turn).unwrap().unwrap();
    assert!(is_measured);
    assert_eq!(
        (stored.intent, stored.reason.as_deref()),
        (None, Some("too_slow"))
    );
    assert_eq!(sample(), before);
}

#[test]
fn fr_brain_08_15f_two_measurements_in_time_and_the_send_waits_again() {
    let slow = Slow::paused("pause-leave");
    slow.takes(0);
    let mut reasons = Vec::new();
    for _ in 0..7 {
        let (outcome, _) = slow.turn();
        reasons.push(decision(&outcome).reason.clone());
    }

    let too_slow = Some("too_slow".to_string());
    assert_eq!(reasons[..6], [(); 6].map(|_| too_slow.clone()));
    assert_eq!(reasons[6], None);
    assert_eq!(slow.median(), None);
}

#[test]
fn fr_brain_08_15f_a_measurement_ends_at_its_limit() {
    let slow = Slow::paused("pause-limit");
    slow.takes(900);
    let (_, mut after) = slow.rig.run_all(&slow.rig.turn("hi"), false);
    let measure = after.measure.as_mut().unwrap();
    assert_eq!(measure.limit, Duration::from_secs(10));
    measure.limit = Duration::from_millis(400);

    let started = Instant::now();
    slow.finish(after);

    assert!(started.elapsed() < Duration::from_millis(850));
    assert_eq!(slow.reason(), "too_slow");
}

#[test]
fn fr_brain_08_15f_a_change_starts_fresh() {
    let changes = [
        json!({ "timeoutMs": WAIT_MS + 1 }),
        json!({ "connectionId": ID, "model": "gemma:2b" }),
        json!({ "connectionId": "" }),
    ];
    for (at, change) in changes.into_iter().enumerate() {
        let slow = Slow::paused(&format!("pause-change{at}"));
        assert!(slow.median().is_some());

        slow.rig.choose(change).unwrap();

        assert_eq!((slow.median(), slow.reason()), (None, "timeout".into()));
    }
}

#[test]
fn fr_brain_08_15f_off_and_on_again_starts_fresh_and_another_idle_time_does_not() {
    let slow = Slow::paused("pause-switch");

    slow.rig.choose(json!({ "idleUnloadMin": 9 })).unwrap();
    let kept = slow.reason();
    for enabled in [false, true] {
        slow.rig.choose(json!({ "enabled": enabled })).unwrap();
    }

    assert_eq!((kept, slow.reason()), ("too_slow".into(), "timeout".into()));
}

#[test]
fn fr_exec_16_15f_a_stop_or_turning_it_off_ends_a_measurement() {
    let stops: [fn(&Rig); 3] = [
        |rig| rig.brain.cancel_all(),
        |rig| rig.brain.stop_measuring(),
        |rig| drop(rig.choose(json!({ "enabled": false }))),
    ];
    for (at, stop) in stops.into_iter().enumerate() {
        let slow = Slow::paused(&format!("pause-stop{at}"));
        slow.takes(1000);
        let sent = slow.chats();
        let (_, after) = slow.rig.run_all(&slow.rig.turn("hi"), false);
        assert!(after.measure.is_some());

        let ended_after = std::thread::scope(|scope| {
            let measuring = scope.spawn(|| slow.finish(after));
            while slow.chats() == sent {
                std::thread::sleep(Duration::from_millis(5));
            }
            let stopped = Instant::now();
            stop(&slow.rig);
            measuring.join().unwrap();
            stopped.elapsed()
        });

        assert!(ended_after < Duration::from_millis(700), "{ended_after:?}");
    }
}

#[test]
fn fr_brain_09_15f_the_pause_is_no_outage() {
    let slow = Slow::new("pause-quiet", Fake::default());
    let mut is_told = Vec::new();
    // The third timeout is the second in a row, which would be told if it did not start the pause.
    for ms in [600, 0, 600, 600] {
        slow.takes(ms);
        is_told.push(slow.rig.ask("hi").is_notice_due);
    }

    is_told.extend((0..6).map(|_| slow.turn().0.is_notice_due));

    assert_eq!(slow.reason(), "too_slow");
    assert_eq!(is_told, [false; 10]);
}

#[test]
fn fr_brain_09_15f_real_trouble_during_the_pause_is_told_by_the_next_turn() {
    let slow = Slow::paused("pause-trouble");
    slow.takes(0);
    slow.fake.lock().unwrap().status = "500 Internal Server Error";

    let (paused, _) = slow.turn();
    let (next, _) = slow.turn();

    assert!(!paused.is_notice_due);
    assert_eq!(decision(&next).reason.as_deref(), Some("http_status"));
    assert!(next.is_notice_due);
}

#[test]
fn con_02_15f_a_measurement_asks_again_where_the_model_runs() {
    let slow = Slow::paused_with("pause-remote", Fake::ollama());
    slow.fake.lock().unwrap().tags = Some(json!({ "remote_host": "https://ollama.com:443" }));
    let sent = slow.chats();

    let (_, is_measured) = slow.turn();

    assert_eq!((is_measured, slow.chats()), (true, sent));
}

#[test]
fn fr_brain_07_15f_nothing_is_measured_on_a_raw_send_or_a_chat_that_is_off() {
    let slow = Slow::paused("pause-raw");
    let is_measured = |is_direct| {
        let (outcome, after) = slow.rig.run_all(&slow.rig.turn("hi"), is_direct);
        (outcome.state, after.measure.is_some())
    };

    let raw = is_measured(true);
    let store = slow.rig.store.lock().unwrap();
    store
        .save_chat_brain_enabled(&slow.rig.conversation, Some(false))
        .unwrap();
    drop(store);

    assert_eq!([raw, is_measured(false)], [(State::Off, false); 2]);
}

#[test]
fn fr_brain_08_15f_the_page_reads_the_median_of_the_counted_times() {
    let slow = Slow::new("pause-median", Fake::default());
    let waiting = slow.median();
    for _ in 0..3 {
        slow.reason();
    }

    // A timeout counts as the wait time, though the step ends a little before it.
    assert_eq!((waiting, slow.median()), (None, Some(WAIT_MS)));
}

#[test]
fn fr_brain_08_15f_the_page_reads_how_many_of_the_counted_steps_were_in_time() {
    let slow = Slow::new("pause-count", Fake::default());
    slow.takes(0);
    slow.reason();
    slow.takes(WAIT_MS * 2);
    for _ in 0..3 {
        slow.reason();
    }

    let shown = slow.shown().unwrap();

    assert_eq!((shown.in_time_count, shown.count), (1, 4));
}

#[test]
fn fr_brain_09_15f_a_runtime_that_lists_its_models_but_never_answers_is_told() {
    let slow = Slow::paused("pause-dead");
    slow.takes(1000);
    let mut is_told = Vec::new();
    for _ in 0..10 {
        let (outcome, mut after) = slow.rig.run_all(&slow.rig.turn("hi"), false);
        if let Some(measure) = after.measure.as_mut() {
            measure.limit = Duration::from_millis(400);
        }
        slow.finish(after);
        is_told.push(outcome.is_notice_due);
    }

    // Measured at the first and the sixth turn, and again at the seventh as the model was not there.
    let at: Vec<usize> = (0..10).filter(|at| is_told[*at]).collect();
    assert_eq!(at, [8]);
}

#[test]
fn nfr_perf_06_15f_measured_times_stay_out_of_the_p95_after_an_import_that_replaces_all() {
    let slow = Slow::paused("pause-replace");
    slow.turn();
    let other = Rig::bare("pause-replace-from");
    let file = other._dir.0.join("all.jsonl");
    other.store.lock().unwrap().export_archive(&file).unwrap();
    let store = slow.rig.store.lock().unwrap();
    store
        .import_archive(&file, ImportMode::Replace, &[])
        .unwrap();
    drop(store);

    let made = status(&slow.rig.store, &slow.rig.secrets, &slow.rig.brain).unwrap();

    assert!(slow.rig.brain_usage().len() > 1);
    assert_eq!((made.sample_count, made.p95_ms), (0, None));
}

/// Nothing would measure the computer again, and every command would count as one it was too slow to judge.
#[test]
fn fr_brain_03_08_switching_the_intent_off_ends_the_pause() {
    let slow = Slow::paused("pause-intent-off");

    let off = json!({ "functions": { "intent": false } });
    slow.rig.choose(off).unwrap();
    let state = slow.rig.ask("hi").state;

    assert_eq!((state, slow.shown()), (State::Off, None));
}

/// As in the app: the second timeout in a row makes the third turn ask again where the model runs. The
/// wait is long enough for that on a busy machine.
#[test]
fn fr_brain_08_15f_the_pause_starts_also_when_the_third_turn_checks_the_runtime_again() {
    let slow = Slow::new("pause-recheck", Fake::default());
    slow.rig.set(json!({ "timeoutMs": 3000 })).unwrap();
    slow.takes(4500);
    let reason = || decision(&slow.rig.ask("hi")).reason.clone();
    assert_eq!([reason(), reason()].map(Option::unwrap), ["timeout"; 2]);
    let checks = || slow.server.requests().len() - slow.chats();
    let before = checks();

    let third = reason();

    assert!(checks() > before, "it asked where the model runs");
    assert_eq!(third.as_deref(), Some("timeout"));
    assert!(slow.shown().is_some());
}

/// Counted, it would be the first of the three that start the pause.
#[test]
fn fr_brain_03_08_a_call_during_which_the_app_or_the_chat_goes_off_does_not_count() {
    let switches: [fn(&Rig, bool); 2] = [
        |rig, is_on| _ = rig.set(json!({ "enabled": is_on })).unwrap(),
        |rig, is_on| {
            let store = locked(&rig.store);
            let chat = (!is_on).then_some(false);
            store
                .save_chat_brain_enabled(&rig.conversation, chat)
                .unwrap();
        },
    ];
    for (at, switch) in switches.into_iter().enumerate() {
        let slow = Slow::new(&format!("pause-off-meanwhile{at}"), Fake::default());
        slow.keep_seen_here();
        let turn = slow.rig.turn("hi");
        let sent = slow.chats();
        std::thread::scope(|scope| {
            let running = scope.spawn(|| slow.rig.run_all(&turn, false));
            while slow.chats() == sent {
                std::thread::sleep(Duration::from_millis(5));
            }
            switch(&slow.rig, false);
            running.join().unwrap();
        });
        assert_eq!(slow.rig.reason(&turn).as_deref(), Some("timeout"));
        switch(&slow.rig, true);

        assert_eq!([slow.reason(), slow.reason()], ["timeout"; 2]);
        assert!(slow.shown().is_none(), "case {at}");
        assert_eq!(slow.reason(), "timeout");
        assert!(slow.shown().is_some(), "case {at}");
    }
}
