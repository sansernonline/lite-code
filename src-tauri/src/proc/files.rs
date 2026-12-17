//! Lite Code's own writes land whole or not at all (NFR-REL-06): the bytes go to a temp file next
//! to the target, reach the disk, then one rename puts them in place. A stop, a crash or a full
//! disk leaves the old file, never half a new one. A writer killed before the rename leaves its
//! temp file; the next write to the same target removes it.
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Ends the name of a temp file that has not been renamed into place yet.
pub const TEMP_SUFFIX: &str = ".lite-tmp";

pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temp = temp_beside(path)?;
    remove_dead_temps(path);
    let written = write_synced(&temp, bytes).and_then(|()| fs::rename(&temp, path));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

fn temp_beside(path: &Path) -> io::Result<PathBuf> {
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let temp = format!(
        ".{}.{}.{}{TEMP_SUFFIX}",
        name.to_string_lossy(),
        std::process::id(),
        Uuid::now_v7()
    );
    Ok(path.with_file_name(temp))
}

/// Temp files of `path` made by another process: that writer died before its rename. This
/// process's own temps may belong to a write still running, so they stay.
// simple: another Lite Code open on the same folder at once could lose a write in flight; the
// target still holds the old or the whole content.
fn remove_dead_temps(path: &Path) {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return;
    };
    let prefix = format!(".{}.", name.to_string_lossy());
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    for entry in entries {
        let file_name = entry.file_name();
        let pid = file_name
            .to_str()
            .and_then(|n| n.strip_prefix(&prefix)?.strip_suffix(TEMP_SUFFIX))
            .and_then(|rest| rest.split_once('.'))
            .filter(|(_, uuid)| Uuid::parse_str(uuid).is_ok())
            .and_then(|(pid, _)| pid.parse::<u32>().ok());
        if pid.is_some_and(|pid| pid != std::process::id()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn write_synced(temp: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(temp)?;
    file.write_all(bytes)?;
    file.sync_all()
}
