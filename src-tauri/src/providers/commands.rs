//! API-SPEC 4.2.5 and the provider channel. A key never crosses back to the web view.
use super::{CallError, ConnectionSummary, NewConnection, Providers, Reply, Request, Target};
use crate::dialog;
use crate::keychain::app_secret_store;
use crate::store::Store;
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
        super::add_connection(&store, &app_secret_store(), new, ask_to_send)
    });
    let id = adding.await.map_err(|_| "add_failed")??;
    Ok(json!({ "connection": { "id": id } }))
}

/// One question at a time: the web view cannot bury the user in dialogs until one gets a Yes.
static ASKING: Mutex<()> = Mutex::new(());

fn ask_to_send(destination: &str) -> bool {
    ask_to_send_over(0, destination)
}

/// `owner` is the window the question belongs to; 0 for none.
pub(crate) fn ask_to_send_over(owner: isize, destination: &str) -> bool {
    let Ok(_only) = ASKING.try_lock() else {
        return false;
    };
    dialog::confirm_over(
        owner,
        &format!(
            "อนุญาตให้ Lite Code ส่งข้อความไปยังปลายทางนี้หรือไม่\n\n{destination}\n\n\
         ข้อความในบทสนทนาที่ใช้การเชื่อมต่อนี้จะถูกส่งไปที่นั่น\n\
         ถ้าคุณไม่ได้เพิ่มที่อยู่นี้เอง ให้ตอบ No"
        ),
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
    on_event: Channel<InvokeResponseBody>,
    app: tauri::AppHandle,
) -> Result<(), CallError> {
    let providers = app.state::<Providers>();
    let store = app.state::<Mutex<Store>>();
    relay(
        &providers,
        &request,
        || super::target_for(&store, &app_secret_store(), &request.connection_id),
        |message| on_event.send(message).map_err(|_| CallError::Cancelled),
    )
    .await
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
