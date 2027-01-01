//! What the screens and the turn loop call.
use super::risk::{advise, Advice, Question};
use super::trial::{Trial, Trials};
use super::{
    Brain, Change, DecisionView, Hold, LargeModel, ListedModel, LocalAnswer, Model, Offer, Outcome,
    Proposal, Settings, Status,
};
use crate::keychain::app_secret_store;
use crate::store::{BrainStats, RewriteChoice, Store};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use tauri::{Manager, State};

type Database<'a> = State<'a, Mutex<Store>>;

/// Where a turn lives, and the Mini Brain that is asked about it.
fn place_of<'a>(
    app: &'a tauri::AppHandle,
    trial: &'a Option<Arc<Trial>>,
) -> (&'a Mutex<Store>, &'a Brain) {
    match trial {
        Some(trial) => (&trial.store, &trial.brain),
        None => (
            app.state::<Mutex<Store>>().inner(),
            app.state::<Brain>().inner(),
        ),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(flatten)]
    settings: Settings,
    /// The asked chat's own switch; `null` follows `enabled`.
    chat_enabled: Option<bool>,
    /// Of the asked chat: an adjusted message goes without being shown first.
    is_rewrite_auto: bool,
    /// From a file and not confirmed here, so the default model is never looked for in them.
    unconfirmed_connections: Vec<String>,
}

pub(super) fn config(
    store: &Mutex<Store>,
    conversation_id: Option<String>,
    settings: Settings,
) -> Result<Config, String> {
    let store = super::locked(store);
    let (chat_enabled, is_rewrite_auto) = match conversation_id {
        Some(id) => (
            store.chat_brain_enabled(&id).map_err(super::db_failed)?,
            store.is_rewrite_auto(&id).map_err(super::db_failed)?,
        ),
        None => (None, false),
    };
    Ok(Config {
        settings,
        chat_enabled,
        is_rewrite_auto,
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
    let trial = app.state::<Trials>().of(&turn_id);
    let (store, brain) = place_of(&app, &trial);
    let secrets = app_secret_store();
    let (outcome, after) = super::run(store, &secrets, brain, &turn_id, direct_send).await?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let (store, brain) = place_of(&app, &trial);
        after.run(store, &app_secret_store(), brain).await;
    });
    Ok(outcome)
}

/// `null`: the message goes as typed.
#[tauri::command]
pub async fn brain_rewrite(
    turn_id: String,
    app: tauri::AppHandle,
) -> Result<Option<Proposal>, String> {
    let trial = app.state::<Trials>().of(&turn_id);
    let (store, brain) = place_of(&app, &trial);
    let secrets = app_secret_store();
    let (proposal, hold) = super::propose(store, &secrets, brain, &turn_id).await?;
    if let Some(hold) = hold {
        keep_loaded(&app, trial, hold);
    }
    Ok(proposal)
}

/// `null`: the question goes to the model the user chose. Otherwise the turn is over, and stored.
#[tauri::command]
pub async fn brain_answer_here(
    turn_id: String,
    large: LargeModel,
    app: tauri::AppHandle,
) -> Result<Option<LocalAnswer>, String> {
    let trial = app.state::<Trials>().of(&turn_id);
    let (store, brain) = place_of(&app, &trial);
    let secrets = app_secret_store();
    let (answer, hold) = super::answer_here(store, &secrets, brain, &turn_id, &large).await?;
    if let Some(hold) = hold {
        keep_loaded(&app, trial, hold);
    }
    Ok(answer)
}

/// The ids of the older turns to send as well; `null`: what the app chose stands.
#[tauri::command]
pub async fn brain_context(
    turn_id: String,
    offer: Offer,
    app: tauri::AppHandle,
) -> Result<Option<Vec<String>>, String> {
    let trial = app.state::<Trials>().of(&turn_id);
    let (store, brain) = place_of(&app, &trial);
    let secrets = app_secret_store();
    let (picked, hold) = super::pick_turns(store, &secrets, brain, &turn_id, &offer).await?;
    if let Some(hold) = hold {
        keep_loaded(&app, trial, hold);
    }
    Ok(picked)
}

/// What the tools ask before a command is judged. On a worker thread: it waits for the model.
pub fn risk_advice(app: &tauri::AppHandle, question: &Question) -> Advice {
    let (store, brain) = (app.state::<Mutex<Store>>(), app.state::<Brain>());
    let secrets = app_secret_store();
    let asked = advise(&store, &secrets, &brain, question);
    let (advice, hold) = tauri::async_runtime::block_on(asked);
    if let Some(hold) = hold {
        keep_loaded(app, None, hold);
    }
    advice
}

fn keep_loaded(app: &tauri::AppHandle, trial: Option<Arc<Trial>>, hold: Hold) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let (store, brain) = place_of(&app, &trial);
        hold.send(store, &app_secret_store(), brain).await;
    });
}

#[tauri::command(async)]
pub fn brain_rewrite_decide(
    turn_id: String,
    decision: RewriteChoice,
    edited_text: Option<String>,
    app: tauri::AppHandle,
) -> Result<(), String> {
    let trial = app.state::<Trials>().of(&turn_id);
    super::decide(
        place_of(&app, &trial).0,
        &turn_id,
        decision,
        edited_text.as_deref(),
    )
}

/// "ไม่ต้องถามอีก ใช้ที่ปรับให้เสมอ" of one chat.
#[tauri::command(async)]
pub fn brain_rewrite_auto_set(
    conversation_id: String,
    is_auto: bool,
    store: Database,
) -> Result<(), String> {
    super::locked(&store)
        .save_rewrite_auto(&conversation_id, is_auto)
        .map_err(|e| e.code().into())
}

/// Without a turn: everything Mini Brain is asking, as before an import.
#[tauri::command]
pub fn brain_cancel(turn_id: Option<String>, app: tauri::AppHandle) {
    let trials = app.state::<Trials>();
    match turn_id {
        Some(turn_id) => place_of(&app, &trials.of(&turn_id)).1.cancel(&turn_id),
        None => {
            trials.end();
            app.state::<Brain>().cancel_all();
        }
    }
}

#[tauri::command(async)]
pub fn brain_status(store: Database, brain: State<Brain>) -> Result<Status, String> {
    super::status(&store, &app_secret_store(), &brain)
}

#[tauri::command(async)]
pub fn brain_stats_get(store: Database) -> Result<BrainStats, String> {
    super::locked(&store)
        .brain_stats()
        .map_err(super::db_failed)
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
