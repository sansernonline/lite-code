//! Conversations, messages and turns for the chat page (API-SPEC 4.2.2).
use crate::store::{
    ChatMessage, Compaction, ContextItem, ContextLists, ConversationSummary, NewCompaction,
    PlanComment, PlanDoc, RestoredContext, Result, Store, TurnStarted,
};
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
pub fn message_regenerate(
    conversation_id: String,
    message_id: String,
    store: Database,
) -> std::result::Result<TurnStarted, String> {
    with(store, |s| s.regenerate(&conversation_id, &message_id))
}

#[tauri::command(async)]
pub fn message_branch_switch(
    conversation_id: String,
    message_id: String,
    store: Database,
) -> std::result::Result<(), String> {
    with(store, |s| s.switch_branch(&conversation_id, &message_id))
}

#[tauri::command(async)]
pub fn compaction_list(
    conversation_id: String,
    store: Database,
) -> std::result::Result<Vec<Compaction>, String> {
    with(store, |s| s.compactions(&conversation_id))
}

#[tauri::command(async)]
pub fn compaction_save(
    turn_id: String,
    compaction: NewCompaction,
    store: Database,
) -> std::result::Result<String, String> {
    with(store, |s| s.save_compaction(&turn_id, &compaction))
}

#[tauri::command(async)]
pub fn compaction_use(
    turn_id: String,
    compaction_id: String,
    store: Database,
) -> std::result::Result<(), String> {
    with(store, |s| s.use_compaction(&turn_id, &compaction_id))
}

/// "ย่อบริบทตอนนี้": a summary made on the user's own order (FR-CTX-14).
#[tauri::command(async)]
pub fn compaction_save_by_user(
    conversation_id: String,
    compaction: NewCompaction,
    store: Database,
) -> std::result::Result<String, String> {
    with(store, |s| {
        s.save_user_compaction(&conversation_id, &compaction)
    })
}

/// "คืนต้นฉบับ".
#[tauri::command(async)]
pub fn compaction_revert(
    compaction_id: String,
    store: Database,
) -> std::result::Result<(), String> {
    with(store, |s| s.revert_compaction(&compaction_id))
}

/// What a turn sends of its chat and what it leaves out, before it leaves (FR-CTX-15, FR-CTX-18).
#[tauri::command(async)]
pub fn context_items_save(
    turn_id: String,
    items: Vec<ContextItem>,
    store: Database,
) -> std::result::Result<(), String> {
    with(store, |s| s.save_context_items(&turn_id, items))
}

#[tauri::command(async)]
pub fn context_items_get(
    turn_id: String,
    store: Database,
) -> std::result::Result<ContextLists, String> {
    with(store, |s| s.context_lists(&turn_id))
}

/// "ดึงกลับ".
#[tauri::command(async)]
pub fn context_item_restore(
    conversation_id: String,
    item_ref: String,
    store: Database,
) -> std::result::Result<RestoredContext, String> {
    with(store, |s| {
        s.restore_context_item(&conversation_id, &item_ref)
    })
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

#[tauri::command(async)]
pub fn plan_get(
    conversation_id: String,
    store: Database,
) -> std::result::Result<Vec<PlanDoc>, String> {
    with(store, |s| s.plans(&conversation_id))
}

#[tauri::command(async)]
pub fn plan_begin(
    conversation_id: String,
    content_json: String,
    store: Database,
) -> std::result::Result<TurnStarted, String> {
    with(store, |s| s.start_plan(&conversation_id, &content_json))
}

#[tauri::command(async)]
pub fn plan_revise(
    conversation_id: String,
    plan_doc_id: String,
    comment_ids: Vec<String>,
    content_json: String,
    store: Database,
) -> std::result::Result<TurnStarted, String> {
    with(store, |s| {
        s.revise_plan(&conversation_id, &plan_doc_id, &comment_ids, &content_json)
    })
}

#[tauri::command(async)]
pub fn plan_save(plan_doc_id: String, store: Database) -> std::result::Result<(), String> {
    with(store, |s| s.save_plan(&plan_doc_id))
}

#[tauri::command(async)]
pub fn plan_approve(
    conversation_id: String,
    plan_doc_id: String,
    content_json: String,
    store: Database,
) -> std::result::Result<TurnStarted, String> {
    with(store, |s| {
        s.approve_plan(&conversation_id, &plan_doc_id, &content_json)
    })
}

#[tauri::command(async)]
pub fn plan_comment_add(
    plan_doc_id: String,
    quote: String,
    text: String,
    store: Database,
) -> std::result::Result<PlanComment, String> {
    with(store, |s| s.add_plan_comment(&plan_doc_id, &quote, &text))
}

#[tauri::command(async)]
pub fn plan_comment_delete(comment_id: String, store: Database) -> std::result::Result<(), String> {
    with(store, |s| s.delete_plan_comment(&comment_id))
}
