//! Usage records and turn traces for the screens (FR-OBS-01, 06, 07).
use crate::store::{ModelCost, NewUsage, Result, Store, TraceInput, TurnTrace, UsageRow};
use std::sync::Mutex;
use tauri::State;

const MAX_LISTED: u32 = 500;

type Database<'a> = State<'a, Mutex<Store>>;

fn with<T>(
    store: Database,
    work: impl FnOnce(&Store) -> Result<T>,
) -> std::result::Result<T, String> {
    let store = store.lock().map_err(|_| "db_failed")?;
    work(&store).map_err(|e| e.code().into())
}

#[tauri::command(async)]
pub fn usage_record_add(record: NewUsage, store: Database) -> std::result::Result<(), String> {
    with(store, |s| s.add_usage(&record))
}

#[tauri::command(async)]
pub fn usage_record_list(
    limit: u32,
    store: Database,
) -> std::result::Result<Vec<UsageRow>, String> {
    with(store, |s| s.usage_requests(limit.min(MAX_LISTED)))
}

#[tauri::command(async)]
pub fn usage_cost_by_model(
    conversation_id: String,
    store: Database,
) -> std::result::Result<Vec<ModelCost>, String> {
    with(store, |s| s.cost_by_model(&conversation_id))
}

#[tauri::command(async)]
pub fn turn_trace_save(
    turn_id: String,
    trace: TraceInput,
    store: Database,
) -> std::result::Result<(), String> {
    with(store, |s| s.save_turn_trace(&turn_id, &trace))
}

#[tauri::command(async)]
pub fn turn_trace_list(
    conversation_id: String,
    store: Database,
) -> std::result::Result<Vec<TurnTrace>, String> {
    with(store, |s| s.turn_traces(&conversation_id))
}
