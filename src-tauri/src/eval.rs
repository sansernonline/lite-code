//! What a run of an evaluation set calls (FR-BRAIN-14, FR-CTX-19). The web view asks the questions, as it
//! does those of a chat.
use crate::brain::trial::Trials;
use crate::store::{EvalCase, EvalRun, NewEvalRun, Result, Store, TrialQuestion};
use std::sync::Mutex;
use tauri::State;

type Database<'a> = State<'a, Mutex<Store>>;
type Asked<T> = std::result::Result<T, String>;

fn with<T>(store: &Mutex<Store>, work: impl FnOnce(&Store) -> Result<T>) -> Asked<T> {
    let store = store.lock().map_err(|_| "db_failed")?;
    work(&store).map_err(|e| e.code().into())
}

pub fn begin(run: &NewEvalRun, store: &Mutex<Store>, trials: &Trials) -> Asked<String> {
    trials.start(store)?;
    with(store, |s| s.begin_eval(run)).inspect_err(|_| trials.end())
}

#[tauri::command(async)]
pub fn eval_run_begin(run: NewEvalRun, store: Database, trials: State<Trials>) -> Asked<String> {
    begin(&run, &store, &trials)
}

/// The id of a turn for `brain_run` and what follows it.
#[tauri::command(async)]
pub fn eval_question_begin(question: TrialQuestion, trials: State<Trials>) -> Asked<String> {
    trials.ask(&question)
}

#[tauri::command(async)]
pub fn eval_case_save(run_id: String, case: EvalCase, store: Database) -> Asked<()> {
    with(&store, |s| s.save_eval_case(&run_id, &case))
}

/// Also of a run that was stopped, which is then not a finished one.
#[tauri::command(async)]
pub fn eval_run_end(run_id: String, store: Database, trials: State<Trials>) -> Asked<()> {
    trials.end();
    with(&store, |s| s.finish_eval(&run_id))
}

#[tauri::command(async)]
pub fn eval_run_latest(suite: String, store: Database) -> Asked<Option<EvalRun>> {
    with(&store, |s| s.latest_eval(&suite))
}
