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
    write_through(path, |temp| {
        write_synced(temp, bytes)?;
        fs::rename(temp, path)
    })
}

/// `write_whole` for a path already checked as the real one (D134). It refuses unless the file
/// just opened really sits in that folder, so a folder swapped for a link after the check is
/// caught; the open file then keeps the folders above it from being renamed until it is in place.
pub fn write_checked(real: &Path, bytes: &[u8]) -> io::Result<()> {
    write_pinned(real, bytes, || ())
}

/// `in_gap` runs between the check of the open file and the write; tests swap folders there.
pub(crate) fn write_pinned(real: &Path, bytes: &[u8], in_gap: impl FnOnce()) -> io::Result<()> {
    write_through(real, |temp| {
        let mut file = create_new(temp)?;
        if final_path(&file, temp)?.parent() != real.parent() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the folder changed after it was checked",
            ));
        }
        in_gap();
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(temp, real)
    })
}

fn write_through(path: &Path, write: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    let temp = temp_beside(path)?;
    remove_dead_temps(path);
    let written = write(&temp);
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

/// Where the open handle really is, after every link on the way to it.
#[cfg(windows)]
fn final_path(file: &fs::File, _: &Path) -> io::Result<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::io::{AsRawHandle, RawHandle};
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFinalPathNameByHandleW(file: RawHandle, path: *mut u16, len: u32, flags: u32) -> u32;
    }
    let mut units = vec![0u16; 32 * 1024];
    let len = units.len() as u32;
    // SAFETY: the handle is open for the call and `units` holds `len` units.
    let used =
        unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), units.as_mut_ptr(), len, 0) };
    if used == 0 || used >= len {
        return Err(io::Error::last_os_error());
    }
    Ok(std::ffi::OsString::from_wide(&units[..used as usize]).into())
}

// simple: by name, not by handle; no other OS has a sandbox backend that writes yet (rows 6b-6c).
#[cfg(not(windows))]
fn final_path(_: &fs::File, path: &Path) -> io::Result<PathBuf> {
    path.canonicalize()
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

fn create_new(temp: &Path) -> io::Result<fs::File> {
    OpenOptions::new().write(true).create_new(true).open(temp)
}

fn write_synced(temp: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = create_new(temp)?;
    file.write_all(bytes)?;
    file.sync_all()
}
