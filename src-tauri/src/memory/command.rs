//! What the memory page and the turn loop call (API-SPEC memory_*).
use super::text_file::{read_import, Edited, MAX_IMPORT_BYTES};
use super::{order_in, EditFile};
use crate::brain::{skip_while_off, Brain, Noted};
use crate::data::window_of;
use crate::file_dialog;
use crate::keychain::app_secret_store;
use crate::store::{Category, MemoryItem, NewMemory, Result, Store, StoreError};
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use tauri::{Emitter, Manager, State};

type Database<'a> = State<'a, Mutex<Store>>;
type Answer<T> = std::result::Result<T, String>;

/// The memory file open in the user's editor, one at a time.
#[derive(Default)]
pub struct OpenFile(Mutex<Option<EditFile>>);

const FOLDER: &str = "memory-edit";
const FILE: &str = "lite-code-memory.txt";
/// Every tier full, with room for the words around it.
const MAX_EDIT_BYTES: u64 = 8 * 1024 * 1024;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn with<T>(store: &Mutex<Store>, work: impl FnOnce(&Store) -> Result<T>) -> Answer<T> {
    work(&locked(store)).map_err(|e| e.code().into())
}

#[tauri::command(async)]
pub fn memory_list(conversation_id: Option<String>, store: Database) -> Answer<Vec<MemoryItem>> {
    with(&store, |s| s.memories(conversation_id.as_deref()))
}

#[tauri::command(async)]
pub fn memory_create(
    conversation_id: Option<String>,
    item: NewMemory,
    store: Database,
) -> Answer<MemoryItem> {
    with(&store, |s| s.add_memory(conversation_id.as_deref(), &item))
}

#[tauri::command(async)]
pub fn memory_update(
    id: String,
    revision: i64,
    category: Category,
    text: String,
    store: Database,
) -> Answer<MemoryItem> {
    with(&store, |s| s.update_memory(&id, revision, category, &text))
}

#[tauri::command(async)]
pub fn memory_delete(id: String, store: Database) -> Answer<()> {
    with(&store, |s| s.delete_memory(&id))
}

#[tauri::command(async)]
pub fn memory_clear_project(conversation_id: Option<String>, store: Database) -> Answer<usize> {
    with(&store, |s| {
        s.clear_project_memory(conversation_id.as_deref())
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnMemory {
    pub items: Vec<MemoryItem>,
    /// Why what the user told the app to remember was not kept: an error code.
    pub refusal: Option<&'static str>,
    /// That nothing is to be noted of this turn could not be written down.
    pub is_mark_lost: bool,
}

/// Follows an order to remember in the question, then gives all that goes with it to the model.
/// `is_typed`: the question is new and in the user's own words; nothing is ever kept from another.
pub(crate) fn for_turn(store: &Store, turn_id: &str, is_typed: bool) -> Result<TurnMemory> {
    let (chat, question) = store.running_question(turn_id)?;
    let mut refusal = None;
    let is_mark_lost = !skip_while_off(store, &chat, turn_id);
    if !is_typed {
        store.skip_notes(turn_id)?;
    } else if let Some(order) = order_in(&question) {
        let new = NewMemory {
            tier: order.tier,
            category: Category::Other,
            text: order.text,
        };
        // The question goes either way.
        match store.add_memory(Some(&chat), &new) {
            Ok(_) => {}
            Err(StoreError::MemoryKey) => refusal = Some("memory_key"),
            Err(StoreError::MemoryFull) => refusal = Some("memory_full"),
            Err(StoreError::InvalidRecord) => refusal = Some("memory_too_long"),
            Err(error) => return Err(error),
        }
    }
    Ok(TurnMemory {
        items: store.use_memories(&chat)?,
        refusal,
        is_mark_lost,
    })
}

#[tauri::command(async)]
pub fn memory_for_turn(turn_id: String, is_typed: bool, store: Database) -> Answer<TurnMemory> {
    with(&store, |s| for_turn(s, &turn_id, is_typed))
}

/// Mini Brain's notes once a turn is over; nothing waits for it. Emits `memory:changed`.
#[tauri::command]
pub async fn memory_write(turn_id: String, app: tauri::AppHandle) -> Answer<Noted> {
    let (store, brain) = (app.state::<Mutex<Store>>(), app.state::<Brain>());
    let noted = crate::brain::take_notes(&store, &app_secret_store(), &brain, &turn_id).await?;
    if noted.changed > 0 {
        let _ = app.emit("memory:changed", ());
    }
    Ok(noted)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub added: usize,
    /// With words the project already had.
    pub skipped: usize,
}

/// `None` when the user closed the box. The web view picks no path.
#[tauri::command]
pub async fn memory_import(
    conversation_id: Option<String>,
    app: tauri::AppHandle,
) -> Answer<Option<Imported>> {
    let import = tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = file_dialog::open_text(window_of(&app))? else {
            return Ok(None);
        };
        import_from(&app.state::<Mutex<Store>>(), &path, conversation_id).map(Some)
    });
    import.await.map_err(|_| "db_failed")?
}

pub(super) fn import_from(
    store: &Mutex<Store>,
    path: &Path,
    conversation_id: Option<String>,
) -> Answer<Imported> {
    let is_named = path.extension().is_some_and(|e| {
        let e = e.to_string_lossy().to_lowercase();
        e == "md" || e == "txt"
    });
    let bytes = read_up_to(path, MAX_IMPORT_BYTES).filter(|_| is_named);
    let items = bytes.and_then(|bytes| read_import(&bytes));
    let items = items.ok_or("memory_unreadable")?;
    let added = with(store, |s| {
        s.import_project_memory(conversation_id.as_deref(), &items)
    })?;
    Ok(Imported {
        added,
        skipped: items.len() - added,
    })
}

/// `None` for a file that is larger or cannot be read.
fn read_up_to(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

fn folder(app: &tauri::AppHandle) -> Answer<PathBuf> {
    let dir = app.path().app_local_data_dir();
    Ok(dir.map_err(|_| "memory_file_failed")?.join(FOLDER))
}

/// Writes what the chat sees as text and opens it in the user's own editor. The path never comes from
/// the web view.
#[tauri::command(async)]
pub fn memory_text_open(
    conversation_id: Option<String>,
    app: tauri::AppHandle,
    store: Database,
    open: State<OpenFile>,
) -> Answer<()> {
    let dir = folder(&app)?;
    let file = write_text(&store, &dir, conversation_id)?;
    let path = file.path.clone();
    *locked(&open.0) = Some(file);
    if open_in_editor(&path).is_err() {
        close(&open, &dir);
        return Err("memory_file_failed".into());
    }
    Ok(())
}

pub(super) fn write_text(
    store: &Mutex<Store>,
    dir: &Path,
    conversation_id: Option<String>,
) -> Answer<EditFile> {
    let items = with(store, |s| s.memories(conversation_id.as_deref()))?;
    let (file, text) = EditFile::new(dir.join(FILE), conversation_id, &items);
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&file.path, text))
        .map_err(|_| "memory_file_failed")?;
    Ok(file)
}

/// What changed in the file since the last look; `None` when none is open.
#[tauri::command(async)]
pub fn memory_text_read(store: Database, open: State<OpenFile>) -> Answer<Option<Edited>> {
    read_text(&store, &open)
}

pub(super) fn read_text(store: &Mutex<Store>, open: &OpenFile) -> Answer<Option<Edited>> {
    let mut open = locked(&open.0);
    let Some(file) = open.as_mut() else {
        return Ok(None);
    };
    let bytes = read_up_to(&file.path, MAX_EDIT_BYTES);
    let text = bytes.and_then(|bytes| String::from_utf8(bytes).ok());
    let text = text.ok_or("memory_unreadable")?;
    let edited = file.apply(&text, &locked(store));
    let edited = edited.map_err(|e| match e {
        StoreError::InvalidArchive => "memory_unreadable",
        other => other.code(),
    })?;
    Ok(Some(edited))
}

#[tauri::command(async)]
pub fn memory_text_close(app: tauri::AppHandle, open: State<OpenFile>) -> Answer<()> {
    close(&open, &folder(&app)?);
    Ok(())
}

fn close(open: &OpenFile, dir: &Path) {
    *locked(&open.0) = None;
    clear_leftovers(dir);
}

/// The text is not encrypted, so none stays behind.
pub fn clear_leftovers(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(FILE));
    let _ = std::fs::remove_dir(dir);
}

/// Also at the start, for a run that ended with the file open.
pub fn clear_at_start(data_dir: &Path) {
    clear_leftovers(&data_dir.join(FOLDER));
}

#[cfg(test)]
impl OpenFile {
    pub(super) fn of(file: EditFile) -> Self {
        Self(Mutex::new(Some(file)))
    }
}

#[cfg(windows)]
fn open_in_editor(path: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    let (verb, file) = (wide("open".as_ref()), wide(path.as_os_str()));
    // SAFETY: both strings end in NUL and outlive the call; the others may be null.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // Documented: more than 32 is a success.
    if result as isize > 32 {
        return Ok(());
    }
    Err(std::io::Error::other("no editor"))
}

#[cfg(not(windows))]
fn open_in_editor(path: &Path) -> std::io::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program).arg(path).spawn()?;
    Ok(())
}
