//! API-SPEC 4.2.5 and the provider channel. A key never crosses back to the web view.
use super::local_only::{self, Origin};
use super::{
    CallError, ConnectionSummary, NewConnection, Place, Providers, Reply, Request, Target,
};
use crate::dialog;
use crate::keychain::{app_secret_store, SecretStore};
use crate::store::{ModelPrice, Store};
use crate::tools::Toolbox;
use serde_json::{json, Value};
use std::sync::Mutex;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::webview::PageLoadEvent;
use tauri::{Manager, State};

type Database<'a> = State<'a, Mutex<Store>>;

/// On a worker of its own: the dialog waits for a person, away from the runtime and the window.
#[tauri::command]
pub async fn connection_add(
    name: String,
    dialect: String,
    base_url: String,
    preset_id: Option<String>,
    app: tauri::AppHandle,
) -> Result<Value, String> {
    let new = NewConnection {
        name,
        dialect,
        base_url,
        preset_id,
    };
    let adding = tauri::async_runtime::spawn_blocking(move || {
        let store = app.state::<Mutex<Store>>();
        let owner = crate::data::window_of(&app);
        dialog::with_question(owner, "ask_open".into(), |ask| {
            let ask_to_send = |destination: &str| ask(&send_question(destination));
            super::add_connection(&store, &app_secret_store(), new, ask_to_send)
        })
    });
    let id = adding.await.map_err(|_| "add_failed")??;
    Ok(json!({ "connection": { "id": id } }))
}

/// `owner` is the window the question belongs to.
pub(crate) fn ask_to_send_over(owner: isize, destination: &str) -> bool {
    dialog::ask_one(owner, &send_question(destination))
}

fn send_question(destination: &str) -> String {
    format!(
        "อนุญาตให้ Lite Code ส่งข้อความไปยังปลายทางนี้หรือไม่\n\n{destination}\n\n\
         ข้อความในบทสนทนาที่ใช้การเชื่อมต่อนี้จะถูกส่งไปที่นั่น\n\
         ถ้าคุณไม่ได้เพิ่มที่อยู่นี้เอง ให้ตอบ No"
    )
}

#[tauri::command(async)]
pub fn connection_confirm(
    connection_id: String,
    status: String,
    store: Database,
) -> Result<(), String> {
    super::confirm_connection(&store, &connection_id, &status)
}

#[tauri::command(async)]
pub fn connection_remove(connection_id: String, store: Database) -> Result<(), String> {
    super::remove_connection(&store, &app_secret_store(), &connection_id)
}

#[tauri::command(async)]
pub fn connection_list(store: Database) -> Result<Vec<ConnectionSummary>, String> {
    super::list_connections(&store, &app_secret_store())
}

/// `None` goes back to what the provider lists.
#[tauri::command(async)]
pub fn model_price_set(
    connection_id: String,
    model: String,
    price: Option<ModelPrice>,
    store: Database,
) -> Result<(), String> {
    let store = store.lock().map_err(|_| "db_failed")?;
    store
        .set_model_price(&connection_id, &model, price.as_ref())
        .map_err(|e| e.code().into())
}

#[tauri::command(async)]
pub fn params_load(conversation_id: String, store: Database) -> Result<Option<String>, String> {
    let store = store.lock().map_err(|_| "db_failed")?;
    store
        .load_params(&conversation_id)
        .map_err(|e| e.code().into())
}

#[tauri::command(async)]
pub fn params_save(
    conversation_id: String,
    params_json: String,
    store: Database,
) -> Result<(), String> {
    let store = store.lock().map_err(|_| "db_failed")?;
    store
        .save_params(&conversation_id, &params_json)
        .map_err(|e| e.code().into())
}

#[tauri::command]
pub async fn provider_request(
    request: Request,
    turn_id: Option<String>,
    conversation_id: Option<String>,
    place: Option<Place>,
    on_event: Channel<InvokeResponseBody>,
    app: tauri::AppHandle,
) -> Result<(), CallError> {
    let providers = app.state::<Providers>();
    let store = app.state::<Mutex<Store>>();
    let secrets = app_secret_store();
    let origin = Origin {
        turn_id: turn_id.as_deref(),
        conversation_id: conversation_id.as_deref(),
        place,
        has_local_only_file: app.state::<Toolbox>().has_local_only_file(
            &store,
            turn_id.as_deref(),
            conversation_id.as_deref(),
        ),
    };
    relay_allowed(&store, &secrets, &providers, &request, &origin, |message| {
        on_event.send(message).map_err(|_| CallError::Cancelled)
    })
    .await
}

/// `relay`, unless `local_only::check` keeps the request on this machine.
pub(super) async fn relay_allowed(
    store: &Mutex<Store>,
    secrets: &(dyn SecretStore + Sync),
    providers: &Providers,
    request: &Request,
    origin: &Origin<'_>,
    send: impl Fn(InvokeResponseBody) -> Result<(), CallError>,
) -> Result<(), CallError> {
    let allowed = local_only::check(store, secrets, providers, request, origin).await;
    let target =
        || allowed.and_then(|()| super::target_for(store, secrets, &request.connection_id));
    relay(providers, request, target, send).await
}

#[tauri::command]
pub async fn model_places(
    connection_id: String,
    models: Vec<String>,
    app: tauri::AppHandle,
) -> Result<Vec<Place>, String> {
    let (store, providers) = (app.state::<Mutex<Store>>(), app.state::<Providers>());
    let secrets = app_secret_store();
    Ok(local_only::model_places(&store, &secrets, &providers, &connection_id, &models).await)
}

#[tauri::command(async)]
pub fn chat_is_local_only(
    conversation_id: Option<String>,
    store: Database,
) -> Result<bool, String> {
    local_only::chat_is_local_only(&store, conversation_id.as_deref())
}

#[tauri::command]
pub fn provider_cancel(request_id: String, providers: State<Providers>) {
    providers.cancel(&request_id);
}

#[tauri::command]
pub fn provider_ack(request_id: String, bytes: usize, providers: State<Providers>) {
    providers.ack(&request_id, bytes);
}

/// A reloaded page has lost its readers, so nothing it asked for keeps running.
pub fn on_page_load(providers: &Providers, event: PageLoadEvent) {
    if matches!(event, PageLoadEvent::Started) {
        providers.cancel_all();
    }
}

/// One call, as the messages the web view gets. The end and the error go the same way as the body,
/// so they arrive in order.
pub(super) async fn relay(
    providers: &Providers,
    request: &Request,
    target: impl FnOnce() -> Result<Target, CallError>,
    send: impl Fn(InvokeResponseBody) -> Result<(), CallError>,
) -> Result<(), CallError> {
    let event = |value: Value| send(InvokeResponseBody::Json(value.to_string()));
    let done = providers
        .call(request, target, |reply| match reply {
            Reply::Status(status) => event(json!({ "type": "status", "status": status })),
            Reply::Chunk(bytes) => send(InvokeResponseBody::Raw(bytes)),
        })
        .await;
    event(match done {
        Ok(()) => json!({ "type": "end" }),
        Err(kind) => json!({ "type": "error", "kind": kind }),
    })
}
