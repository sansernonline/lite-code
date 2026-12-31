//! What the step does once its deadline has passed.
use super::*;

/// The figures `SAVE_TIME` comes from:
/// `cargo test time_of_each_part_after_the_deadline -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, not a check"]
fn nfr_perf_06_15f_time_of_each_part_after_the_deadline() {
    let limit = Duration::from_millis(150);
    let server = hanging("POST /v1/chat", Arc::new(AtomicBool::new(true)));
    let rig = Rig::bare("brain-after");
    rig.connect(&format!("{}/v1", server.url), "on_device", "lmstudio");
    rig.set(json!({ "connectionId": ID, "model": MODEL }))
        .unwrap();
    let config = settings(&rig.store).unwrap();
    let message: String = "ช่วยแก้บั๊กหน้าล็อกอินให้หน่อย "
        .chars()
        .cycle()
        .take(10_000)
        .collect();
    let mut parts = std::collections::BTreeMap::<&str, Vec<Duration>>::new();
    for _ in 0..100 {
        let turn_id = rig.turn(&message);
        let mut asked = Asked::default();
        let cancel = CancellationToken::new();
        let started = tokio::time::Instant::now();
        let call = Call {
            providers: &rig.brain.providers,
            deadline: started + limit,
            cancel: &cancel,
        };
        let asking = ask(
            &rig.brain,
            &rig.store,
            &rig.secrets,
            &config,
            &message,
            &call,
            &mut asked,
        );
        let end = tauri::async_runtime::block_on(asking);
        let late = started.elapsed() - limit;
        assert_eq!((end, asked.is_sent), (Err(Reason::Timeout), true));
        let made = BrainDecision {
            turn_id,
            original_text: message.clone(),
            fallback: "timeout".into(),
            reason: Some("timeout".into()),
            prompt_versions_json: prompt_versions(&config, true),
            ..BrainDecision::default()
        };
        let at = Instant::now();
        drop(crate::keychain::redact(&message));
        let redacted = at.elapsed();
        let at = Instant::now();
        let usage = usage_of(&rig.conversation, &asked, &made);
        let store = rig.store.lock().unwrap();
        store.save_brain_decision(&made, usage.as_ref()).unwrap();
        let stored = at.elapsed();
        let found = [
            ("timer", late),
            ("redaction, part of storing", redacted),
            ("storing", stored),
            ("timer and storing", late + stored),
        ];
        for (name, took) in found {
            parts.entry(name).or_default().push(took);
        }
    }
    for (name, mut times) in parts {
        times.sort();
        println!(
            "{name}: median {:?}, p95 {:?}, longest {:?}",
            times[49], times[94], times[99]
        );
    }
}
