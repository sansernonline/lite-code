//! What the screens and the turn loop call.
use super::{Brain, Change, DecisionView, ListedModel, Model, Outcome, Settings, Status};
use crate::keychain::app_secret_store;
use crate::store::Store;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{Manager, State};

type Database<'a> = State<'a, Mutex<Store>>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(flatten)]
    settings: Settings,
    /// The asked chat's own switch; `null` follows `enabled`.
    chat_enabled: Option<bool>,
    /// From a file and not confirmed here, so the default model is never looked for in them.
    unconfirmed_connections: Vec<String>,
}

pub(super) fn config(
    store: &Mutex<Store>,
    conversation_id: Option<String>,
    settings: Settings,
) -> Result<Config, String> {
    let store = super::locked(store);
    let chat_enabled = match conversation_id {
        Some(id) => store.chat_brain_enabled(&id).map_err(super::db_failed)?,
        None => None,
    };
    Ok(Config {
        settings,
        chat_enabled,
        unconfirmed_connections: store.imported_connections().map_err(super::db_failed)?,
    })
}

#[tauri::command(async)]
pub fn brain_config_get(
    conversation_id: Option<String>,
    store: Database,
) -> Result<Config, String> {
    config(&store, conversation_id, super::settings(&store)?)
}

#[tauri::command]
pub async fn brain_config_set(change: Change, app: tauri::AppHandle) -> Result<Config, String> {
    let (store, brain) = (app.state::<Mutex<Store>>(), app.state::<Brain>());
    let saved = super::choose(&store, &app_secret_store(), &brain, change).await?;
    config(&store, None, saved)
}

#[tauri::command(async)]
pub fn brain_thread_set(
    conversation_id: String,
    enabled: Option<bool>,
    store: Database,
    brain: State<Brain>,
) -> Result<(), String> {
    if enabled == Some(false) {
        brain.stop_measuring();
        brain.stop_notes();
    }
    super::locked(&store)
        .save_chat_brain_enabled(&conversation_id, enabled)
        .map_err(|e| e.code().into())
}

#[tauri::command]
pub async fn brain_run(
    turn_id: String,
    direct_send: bool,
    app: tauri::AppHandle,
) -> Result<Outcome, String> {
    let (store, brain) = (app.state::<Mutex<Store>>(), app.state::<Brain>());
    let secrets = app_secret_store();
    let (outcome, after) = super::run(&store, &secrets, &brain, &turn_id, direct_send).await?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let (store, brain) = (app.state::<Mutex<Store>>(), app.state::<Brain>());
        after.run(&store, &app_secret_store(), &brain).await;
    });
    Ok(outcome)
}

/// Without a turn: everything Mini Brain is asking, as before an import.
#[tauri::command]
pub fn brain_cancel(turn_id: Option<String>, brain: State<Brain>) {
    match turn_id {
        Some(turn_id) => brain.cancel(&turn_id),
        None => brain.cancel_all(),
    }
}

#[tauri::command(async)]
pub fn brain_status(store: Database, brain: State<Brain>) -> Result<Status, String> {
    super::status(&store, &app_secret_store(), &brain)
}

#[tauri::command]
pub async fn brain_models(
    models: Vec<ListedModel>,
    app: tauri::AppHandle,
) -> Result<Vec<Model>, String> {
    let (store, brain) = (app.state::<Mutex<Store>>(), app.state::<Brain>());
    super::local_models(&store, &app_secret_store(), &brain, models).await
}

#[tauri::command(async)]
pub fn brain_decision_get(
    turn_id: String,
    store: Database,
) -> Result<Option<DecisionView>, String> {
    super::view(&store, &turn_id)
}
