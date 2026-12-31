use super::archive::connection;
use super::*;
use serde_json::json;

const HERE: &str = "0198a000-0000-7000-8000-000000000001";

fn open(name: &str) -> (TempDir, MemoryStore, Store) {
    let (dir, secrets) = (TempDir::new(name), MemoryStore::default());
    let store = Store::open(&dir.db(), &secrets).unwrap();
    (dir, secrets, store)
}

fn run_of(case_count: i64) -> NewEvalRun {
    NewEvalRun {
        suite: "brain".into(),
        dataset_version: "D-AB v1".into(),
        case_count,
        route_label: "Cloud".into(),
        model_label: "big".into(),
    }
}

fn answer(score: Option<f64>) -> EvalAnswer {
    EvalAnswer {
        score,
        error_code: score.is_none().then(|| "timeout".into()),
        tokens_in: 10,
        tokens_out: 5,
        cost_usd_micros: Some(7),
        total_ms: 100,
        is_brain_used: false,
    }
}

fn case(at: usize) -> EvalCase {
    EvalCase {
        case_id: format!("ab-{at}"),
        base: answer(Some(0.5)),
        tested: answer(None),
    }
}

#[test]
fn tc_brain_036_a_run_cut_by_closing_the_app_keeps_its_20_cases_and_is_not_finished() {
    let (dir, secrets, store) = open("eval-cut");
    let id = store.begin_eval(&run_of(50)).unwrap();
    (0..20).for_each(|at| store.save_eval_case(&id, &case(at)).unwrap());
    drop(store);

    let store = Store::open(&dir.db(), &secrets).unwrap();

    let run = store.latest_eval("brain").unwrap().unwrap();
    assert_eq!((run.cases.len(), run.case_count), (20, 50));
    assert_eq!(run.finished_at, None);
    assert_eq!(run.cases[19], case(19));
}

#[test]
fn fr_brain_14_only_a_run_with_every_case_is_finished() {
    let (_dir, _secrets, store) = open("eval-finish");
    let id = store.begin_eval(&run_of(2)).unwrap();
    store.save_eval_case(&id, &case(0)).unwrap();
    let is_finished = || {
        let run = store.latest_eval("brain").unwrap().unwrap();
        run.finished_at.is_some()
    };

    store.finish_eval(&id).unwrap();
    assert!(!is_finished());

    store.save_eval_case(&id, &case(1)).unwrap();
    store.finish_eval(&id).unwrap();
    assert!(is_finished());
}

#[test]
fn fr_brain_14_the_newest_run_with_a_result_is_shown_for_each_set() {
    let (_dir, _secrets, store) = open("eval-latest");
    let id = store.begin_eval(&run_of(1)).unwrap();
    store.save_eval_case(&id, &case(0)).unwrap();
    store.begin_eval(&run_of(3)).unwrap();

    assert_eq!(store.latest_eval("brain").unwrap().unwrap().id, id);
    assert_eq!(store.latest_eval("context").unwrap(), None);
}

#[test]
fn fr_brain_14_a_case_is_stored_whole_or_not_at_all() {
    let (_dir, _secrets, store) = open("eval-whole");
    let id = store.begin_eval(&run_of(1)).unwrap();
    let mut broken = case(0);
    broken.tested.score = Some(1.5);

    assert!(store.save_eval_case(&id, &broken).is_err());

    assert_eq!(store.latest_eval("brain").unwrap(), None);
}

#[test]
fn fr_brain_03_14_a_function_that_is_off_is_off_in_a_trial_too() {
    let (_dir, _secrets, store) = open("eval-trial-off");
    let names = ["intent", "rewrite", "route", "memory", "risk"];
    let names = names.map(|name| format!("brain.functions.{name}"));
    for name in &names {
        store.save_setting(name, &json!(false)).unwrap();
    }

    let trial = store.for_trial().unwrap();

    let kept = names.map(|name| trial.setting(&name).unwrap());
    assert_eq!(kept, [(); 5].map(|_| Some(json!(false))));
}

#[test]
fn fr_brain_14_a_trial_has_the_connections_and_settings_and_leaves_nothing_behind() {
    let (_dir, _secrets, store) = open("eval-trial");
    store.insert_connection(&connection(HERE, "a")).unwrap();
    store.confirm_connection(HERE, "ready").unwrap();
    store.save_setting("brain.enabled", &json!(false)).unwrap();
    store.save_setting("brain.timeoutMs", &json!(900)).unwrap();
    let question = TrialQuestion {
        memory: vec!["The port is 8080.".into()],
        before: vec![("hi".into(), "hello".into())],
        text: "What is the port?".into(),
    };

    let trial = store.for_trial().unwrap();
    let turn_id = trial.begin_trial_question(&question).unwrap();

    let turn = trial.brain_turn(&turn_id).unwrap();
    assert!(turn.is_running);
    assert_eq!(turn.text, question.text);
    assert_eq!(
        trial.facts_for(&turn.conversation_id).unwrap(),
        question.memory
    );
    assert_eq!(trial.said_before(&turn_id).unwrap().last().unwrap(), "hi");
    assert_eq!(trial.connections().unwrap().len(), 1);
    assert_eq!(trial.setting("brain.timeoutMs").unwrap(), Some(json!(900)));
    // It is Mini Brain that is measured, also while the user has it switched off.
    assert_eq!(trial.setting("brain.enabled").unwrap(), None);

    assert!(store.conversations().unwrap().is_empty());
    assert!(store.memories(None).unwrap().is_empty());
    assert_eq!(store.brain_stats().unwrap().answered_count, 0);
    assert!(store.brain_turn(&turn_id).is_err());
}

#[test]
fn fr_brain_14_the_texts_of_a_case_are_bounded() {
    let (_dir, _secrets, store) = open("eval-bounds");
    let id = store.begin_eval(&run_of(1)).unwrap();
    let long = "x".repeat(10_000);
    let mut long_id = case(0);
    long_id.case_id = long.clone();
    let mut long_code = case(0);
    long_code.tested.error_code = Some(long);

    assert!(store.save_eval_case(&id, &long_id).is_err());
    assert!(store.save_eval_case(&id, &long_code).is_err());
}
