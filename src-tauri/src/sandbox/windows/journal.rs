//! ACL changes written down before they are made, and undone from that record: a project grant
//! (`project`, taken off on uninstall), and what a run of rounds 2–4 left when the app died
//! mid-run (`recover`, at start).
use super::acl::{self, Reach};
use super::ffi;
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One change, and what takes it off again.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Change {
    pub path: PathBuf,
    /// Entries these SIDs hold on `path` itself come off.
    pub sids: Vec<String>,
    /// The label to put back (`S:`: none) when the change set one.
    pub label: Option<String>,
    /// Placeholders made, the deepest last; removed while still empty.
    pub created: Vec<PathBuf>,
    pub reach: Reach,
}

impl Change {
    pub fn at(path: &Path, reach: Reach) -> Self {
        Self {
            path: path.to_path_buf(),
            sids: Vec::new(),
            label: None,
            created: Vec::new(),
            reach,
        }
    }

    /// Best effort: a failure here cannot be reported, so each step is tried.
    pub fn undo(&self) {
        if !self.sids.is_empty() || self.label.is_some() {
            let sids: Vec<&str> = self.sids.iter().map(String::as_str).collect();
            let _ = acl::undo(&self.path, &sids, self.label(), self.reach);
        }
        for part in self.created.iter().rev() {
            let _ = std::fs::remove_dir(part).or_else(|_| remove_if_empty(part));
        }
    }
}

impl Change {
    /// A Low label is never the one to put back: a session that started over a label a crashed one
    /// left would have recorded it as the original (review round 3).
    fn label(&self) -> Option<&str> {
        match self.label.as_deref() {
            Some(label) if label.contains(";;;LW)") => Some("S:"),
            label => label,
        }
    }
}

fn remove_if_empty(file: &Path) -> io::Result<()> {
    if std::fs::metadata(file)?.len() == 0 {
        std::fs::remove_file(file)?;
    }
    Ok(())
}

/// Where rounds 2–4 kept one journal per process: what a run that died left there is still
/// undone at start.
fn folder() -> PathBuf {
    if cfg!(test) {
        return std::env::temp_dir().join("lite-code-sandbox-journal-test");
    }
    let base = std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from);
    base.join("com.litecode.app").join("sandbox-journal")
}

#[cfg(test)]
pub fn folder_for_tests() -> PathBuf {
    folder()
}

static WRITING: Mutex<()> = Mutex::new(());

/// Appends `change`; written before the change is made, so no change goes unrecorded.
pub fn record_to(path: &Path, change: &Change) -> io::Result<()> {
    let _one = lock();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut line = serde_json::to_vec(change)?;
    line.push(b'\n');
    let mut journal = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    journal.write_all(&line)
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    WRITING.lock().unwrap_or_else(|e| e.into_inner())
}

/// Undoes, newest first, what every process no longer running left, then removes its file.
pub fn recover() {
    let Ok(entries) = std::fs::read_dir(folder()) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        let pid = path
            .file_name()
            .and_then(|n| n.to_str()?.split('-').next()?.parse().ok());
        if pid.is_some_and(|pid| !is_running(pid)) {
            undo_file(&path);
        }
    }
}

pub fn undo_file(path: &Path) {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let changes: Vec<Change> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    for change in changes.iter().rev() {
        change.undo();
    }
    let _ = std::fs::remove_file(path);
}

/// A process this user cannot open is counted as running: its changes are not ours to undo.
fn is_running(pid: u32) -> bool {
    // SAFETY: plain call; the handle is closed below.
    let process = unsafe { ffi::OpenProcess(ffi::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        let error = io::Error::last_os_error().raw_os_error();
        return error != Some(ffi::ERROR_INVALID_PARAMETER);
    }
    let mut code = 0;
    // SAFETY: `process` is open; closed right after.
    let running =
        unsafe { ffi::GetExitCodeProcess(process, &mut code) } != 0 && code == ffi::STILL_ACTIVE;
    // SAFETY: opened above.
    unsafe { ffi::CloseHandle(process) };
    running
}
