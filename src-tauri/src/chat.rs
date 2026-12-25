//! Conversations, messages and turns for the chat page (API-SPEC 4.2.2).
use crate::store::{ChatMessage, ConversationSummary, Result, Store, TurnStarted};
use std::sync::Mutex;
use tauri::State;

type Database<'a> = State<'a, Mutex<Store>>;

fn with<T>(
    store: Database,
    work: impl FnOnce(&Store) -> Result<T>,
) -> std::result::Result<T, String> {
    let store = store.lock().map_err(|_| "db_failed")?;
    work(&store).map_err(|e| e.code().into())
}

#[tauri::command(async)]
pub fn conversation_list(store: Database) -> std::result::Result<Vec<ConversationSummary>, String> {
    with(store, Store::conversations)
}

#[tauri::command(async)]
pub fn conversation_create(title: String, store: Database) -> std::result::Result<String, String> {
    with(store, |s| s.new_conversation(&title))
}

#[tauri::command(async)]
pub fn message_list(
    conversation_id: String,
    store: Database,
) -> std::result::Result<Vec<ChatMessage>, String> {
    with(store, |s| s.chat_messages(&conversation_id))
}

#[tauri::command(async)]
pub fn turn_begin(
    conversation_id: String,
    content_json: String,
    store: Database,
) -> std::result::Result<TurnStarted, String> {
    with(store, |s| s.start_turn(&conversation_id, &content_json))
}

#[tauri::command(async)]
pub fn tool_message_save(
    turn_id: String,
    content_json: String,
    origin: String,
    store: Database,
) -> std::result::Result<(), String> {
    with(store, |s| {
        s.save_tool_result(&turn_id, &content_json, &origin)
    })
}

#[tauri::command(async)]
pub fn message_save(
    turn_id: String,
    content_json: String,
    status: String,
    model_label: String,
    store: Database,
) -> std::result::Result<(), String> {
    with(store, |s| {
        s.save_answer(&turn_id, &content_json, &status, &model_label)
    })
}
