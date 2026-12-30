//! Export and import of all data (API-SPEC 4.2.13, FR-DATA-02). The web view picks no path.
use crate::keychain::{app_secret_store, SecretStore};
use crate::providers::{commands::ask_to_send_over, remove_connection, renew_ids, vet_imported};
use crate::store::{ExportReport, ImportMode, ImportReport, Store, StoreError};
use crate::tools::Toolbox;
use crate::{dialog, file_dialog};
use serde::Serialize;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use tauri::Manager;

/// One box at a time.
static BUSY: Mutex<()> = Mutex::new(());

const REPLACE_QUESTION: &str = "แทนที่ข้อมูลในเครื่องด้วยข้อมูลจากไฟล์นี้หรือไม่\n\n\
     บทสนทนาและความจำที่มีอยู่จะถูกลบ และการเชื่อมต่อจะถูกแทนด้วยรายการในไฟล์\n\
     กุญแจยังอยู่เฉพาะการเชื่อมต่อเดิมที่ปลายทางไม่เปลี่ยน รายการอื่นต้องใส่กุญแจใหม่\n\
     บันทึกค่าใช้จ่ายและบันทึกตรวจสอบจะไม่ถูกลบ";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    #[serde(flatten)]
    pub report: ImportReport,
    /// Left out because the user did not agree to their destination.
    pub refused_connections: u64,
}

fn locked(store: &Mutex<Store>) -> MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(|e| e.into_inner())
}

/// `None` when the user closed the box.
#[tauri::command]
pub async fn data_export_all(app: tauri::AppHandle) -> Result<Option<ExportReport>, String> {
    let export = tauri::async_runtime::spawn_blocking(move || {
        let _only = BUSY.try_lock().map_err(|_| "busy")?;
        let Some(target) = file_dialog::save_archive_as(window_of(&app))? else {
            return Ok(None);
        };
        let data_dir = app
            .path()
            .app_local_data_dir()
            .map_err(|_| "export_failed")?;
        export_to(&app.state::<Mutex<Store>>(), &target, &data_dir).map(Some)
    });
    export.await.map_err(|_| "export_failed")?
}

/// `None` when the user closed the box or said No to replacing.
#[tauri::command]
pub async fn data_import_archive(
    mode: ImportMode,
    app: tauri::AppHandle,
) -> Result<Option<ImportResult>, String> {
    let import = tauri::async_runtime::spawn_blocking(move || {
        let _only = BUSY.try_lock().map_err(|_| "busy")?;
        let owner = window_of(&app);
        let Some(source) = file_dialog::open_archive(owner)? else {
            return Ok(None);
        };
        if mode == ImportMode::Replace && !dialog::confirm_over(owner, REPLACE_QUESTION) {
            return Ok(None);
        }
        let store = app.state::<Mutex<Store>>();
        let ask = |destination: &str| ask_to_send_over(owner, destination);
        let result = import_from(&store, &app_secret_store(), &source, mode, ask);
        // Also after a failure: some of the file may be in.
        if let Some(tools) = app.try_state::<Toolbox>() {
            tools.on_data_imported(mode == ImportMode::Replace && result.is_ok());
        }
        result.map(Some)
    });
    import.await.map_err(|_| "import_failed")?
}

/// The main window, so a box cannot slip behind it; 0 when there is none.
#[cfg(windows)]
pub(crate) fn window_of(app: &tauri::AppHandle) -> isize {
    let window = app.get_webview_window("main");
    window
        .and_then(|w| w.hwnd().ok())
        .map_or(0, |handle| handle.0 as isize)
}

#[cfg(not(windows))]
pub(crate) fn window_of(_app: &tauri::AppHandle) -> isize {
    0
}

/// The app's own folder is refused: the export could overwrite the database.
fn export_to(store: &Mutex<Store>, target: &Path, data_dir: &Path) -> Result<ExportReport, String> {
    let folder = target.parent().and_then(|p| p.canonicalize().ok());
    let own = data_dir.canonicalize().ok();
    if folder.zip(own).is_some_and(|(f, o)| f.starts_with(o)) {
        return Err("export_app_folder".into());
    }
    locked(store).export_archive(target).map_err(export_code)
}

fn export_code(error: StoreError) -> String {
    use std::io::ErrorKind;
    match error {
        StoreError::Io(ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem) => {
            "export_denied"
        }
        StoreError::Io(ErrorKind::StorageFull | ErrorKind::QuotaExceeded) => "export_disk_full",
        StoreError::Io(ErrorKind::NotFound) => "export_no_folder",
        StoreError::ArchiveTooLarge(_) => return error.code().into(),
        _ => "export_failed",
    }
    .into()
}

/// No lock is held while the user is asked about a destination.
fn import_from(
    store: &Mutex<Store>,
    secrets: &dyn SecretStore,
    source: &Path,
    mode: ImportMode,
    ask: impl FnMut(&str) -> bool,
) -> Result<ImportResult, String> {
    let code = |e: StoreError| e.code().to_string();
    let mut found = locked(store).archive_connections(source).map_err(code)?;
    let here = locked(store).connections().map_err(code)?;
    // A merge keeps the connections that are already here, so there is nothing to ask about them.
    let in_file = found.len();
    // One that is on its way out is not here: it comes back from the file under a new id.
    let is_here = |id: &str| {
        here.iter()
            .any(|h| h.id == id && h.status_checked_at.is_some())
    };
    if mode == ImportMode::Merge {
        found.retain(|c| !is_here(&c.row.id));
    }
    let already_here = (in_file - found.len()) as u64;
    let offered = found.len();
    let mut accepted = vet_imported(found, &here, ask)?;
    let refused_connections = (offered - accepted.len()) as u64;
    renew_ids(&mut accepted, &here, secrets)?;
    let (mut report, dropped) = locked(store)
        .import_archive(source, mode, &accepted)
        .map_err(code)?;
    report.skipped += already_here;
    for id in dropped {
        // The import is done either way; what stays behind is cleared at the next start.
        let _ = remove_connection(store, secrets, &id);
    }
    Ok(ImportResult {
        report,
        refused_connections,
    })
}

#[cfg(test)]
mod tests;
