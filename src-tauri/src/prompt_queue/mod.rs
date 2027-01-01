//! API-SPEC 4.2.14 `queue_*`, for a chat's queue. The web view runs the turns; core holds the rules.
use crate::policy::command::PolicyState;
use crate::policy::CautionLevel;
use crate::store::{NewQueued, Queue, QueueCount, QueueSent, Result, Store};
use std::sync::Mutex;
use tauri::State;

#[cfg(test)]
mod tests;

type Database<'a> = State<'a, Mutex<Store>>;

fn with<T>(
    store: Database,
    work: impl FnOnce(&Store) -> Result<T>,
) -> std::result::Result<T, String> {
    let store = store.lock().map_err(|_| "db_failed")?;
    work(&store).map_err(|e| e.code().into())
}

fn caution(policy: &State<PolicyState>) -> CautionLevel {
    policy.0.lock().unwrap_or_else(|e| e.into_inner()).caution
}

#[tauri::command(async)]
pub fn queue_list(conversation_id: String, store: Database) -> std::result::Result<Queue, String> {
    with(store, |s| s.queue(&conversation_id))
}

#[tauri::command(async)]
pub fn queue_counts(store: Database) -> std::result::Result<Vec<QueueCount>, String> {
    with(store, |s| s.queue_counts())
}

#[tauri::command(async)]
pub fn queue_add(
    item: NewQueued,
    policy: State<PolicyState>,
    store: Database,
) -> std::result::Result<String, String> {
    let caution = caution(&policy);
    with(store, |s| s.queue_add(&item, caution))
}

#[tauri::command(async)]
pub fn queue_update(
    item_id: String,
    text: String,
    expected_revision: i64,
    store: Database,
) -> std::result::Result<(), String> {
    with(store, |s| {
        s.queue_update(&item_id, &text, expected_revision)
    })
}

#[tauri::command(async)]
pub fn queue_reorder(
    conversation_id: String,
    item_ids: Vec<String>,
    store: Database,
) -> std::result::Result<(), String> {
    with(store, |s| s.queue_reorder(&conversation_id, &item_ids))
}

#[tauri::command(async)]
pub fn queue_remove(item_id: String, store: Database) -> std::result::Result<(), String> {
    with(store, |s| s.queue_remove(&item_id))
}

#[tauri::command(async)]
pub fn queue_pause(
    conversation_id: String,
    reason: String,
    store: Database,
) -> std::result::Result<(), String> {
    with(store, |s| s.queue_pause(&conversation_id, &reason))
}

#[tauri::command(async)]
pub fn queue_resume(conversation_id: String, store: Database) -> std::result::Result<(), String> {
    with(store, |s| s.queue_resume(&conversation_id))
}

#[tauri::command(async)]
pub fn queue_send(
    item_id: String,
    policy: State<PolicyState>,
    store: Database,
) -> std::result::Result<QueueSent, String> {
    let caution = caution(&policy);
    with(store, |s| s.queue_send(&item_id, caution))
}
