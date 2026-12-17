//! FR-FS-06, FR-EXEC-14: one checkpoint per round. Each file is copied once, before its first
//! change in the round; rollback puts every file back in one action (files the round created are
//! removed). Only local files come back — see `messages::CHECKPOINT_SCOPE`. A file whose folder now
//! resolves somewhere else (a junction or symlink swapped in after the save) or onto a protected
//! path is skipped and reported, never written through.
use super::messages;
use crate::policy::protected_class;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

type CopyFn = fn(&Path, &Path) -> io::Result<u64>;

#[derive(Debug)]
struct Saved {
    path: PathBuf,
    /// The folder's real path at save time; rollback writes only if it still resolves there.
    real_parent: Option<PathBuf>,
    /// `None`: the file did not exist before the round.
    backup: Option<PathBuf>,
}

/// What a rollback put back, and the files it refused to touch.
#[derive(Debug, PartialEq, Eq)]
pub struct Restored {
    pub restored: usize,
    pub skipped: Vec<PathBuf>,
}

#[derive(Debug)]
pub struct Checkpoint {
    dir: PathBuf,
    saved: Mutex<Vec<Saved>>,
    copy: CopyFn,
}

impl Checkpoint {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            saved: Mutex::new(Vec::new()),
            copy: |from, to| std::fs::copy(from, to),
        }
    }

    #[cfg(test)]
    pub(crate) fn with_copy(self, copy: CopyFn) -> Self {
        Self { copy, ..self }
    }

    /// Saves every file before a command group runs; on `Err` the group must not run.
    pub fn save_all(&self, paths: &[PathBuf]) -> Result<(), String> {
        paths.iter().try_for_each(|p| self.save(p))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let mut saved = self.lock();
        if saved.iter().any(|s| s.path == path) {
            return Ok(());
        }
        let backup = self
            .backup(path, saved.len())
            .map_err(|e| messages::checkpoint_failed(&e))?;
        saved.push(Saved {
            path: path.to_path_buf(),
            real_parent: real_parent(path),
            backup,
        });
        Ok(())
    }

    pub fn files(&self) -> Vec<PathBuf> {
        self.lock().iter().map(|s| s.path.clone()).collect()
    }

    /// Restores in reverse order and empties the checkpoint; returns how many files came back.
    pub fn rollback(&self) -> io::Result<Restored> {
        let mut saved = self.lock();
        let mut skipped = Vec::new();
        for s in saved.iter().rev() {
            if !s.still_in_place() {
                skipped.push(s.path.clone());
                continue;
            }
            match &s.backup {
                Some(backup) => crate::proc::write_whole(&s.path, &std::fs::read(backup)?)?,
                None => remove_if_present(&s.path)?,
            }
        }
        let restored = saved.len() - skipped.len();
        saved.clear();
        Ok(Restored { restored, skipped })
    }

    fn backup(&self, path: &Path, index: usize) -> io::Result<Option<PathBuf>> {
        if !path.exists() {
            return Ok(None);
        }
        std::fs::create_dir_all(&self.dir)?;
        let backup = self.dir.join(index.to_string());
        (self.copy)(path, &backup)?;
        Ok(Some(backup))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Saved>> {
        self.saved.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Saved {
    fn still_in_place(&self) -> bool {
        let (Some(then), Some(now)) = (&self.real_parent, real_parent(&self.path)) else {
            return false;
        };
        let real = now.join(self.path.file_name().unwrap_or_default());
        *then == now && protected_class(&real.to_string_lossy()).is_none()
    }
}

fn real_parent(path: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(path.parent()?).ok()
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
