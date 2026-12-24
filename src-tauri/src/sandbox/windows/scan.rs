//! What an ACL cannot express because the name does not exist before the run: a nested `.git`
//! or other read-only name, a bare repository made of ordinary names (`completes_repo`), and a
//! new script named like a command on `PATH`, which cmd runs from the current folder before the
//! real one (`common/paths.rs`, rows 6a–6c). The roots are walked before and after the run;
//! whatever of these appeared is renamed where it is, so nothing finds or runs it. Nothing is
//! ever deleted: what cannot be renamed stays and is reported.
use super::*;
use crate::sandbox::completes_repo;
use std::collections::BTreeSet;

/// Deeper folders are not walked: refused before the run, renamed aside after it.
const MAX_DEPTH: usize = 512;
const MAX_WORKERS: usize = 4;
/// Fewer folders than this are not worth another thread.
const MIN_SHARE: usize = 32;
/// Windows' own list, added to PATHEXT: a terminal opened later may read another value.
const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD;.VBS;.VBE;.JS;.JSE;.WSF;.WSH;.MSC";
/// Names that make up a bare repository (`completes_repo`).
const REPO_PARTS: [&str; 6] = ["head", "config", "gitdir", "commondir", "objects", "refs"];
const ASIDE: &str = ".lite-code-quarantine-";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    ReadOnly,
    RepoPart,
    Runnable,
    TooDeep,
    /// The owner may not list it: a sandboxed command can make such a folder.
    Unreadable,
}

pub struct Suspect {
    pub path: PathBuf,
    pub kind: Kind,
    /// Volume and file index: the same file or folder after a rename or move.
    id: Option<(u32, [u32; 2])>,
}

/// Read-only names, repository parts and runnable files in every root (none entered), one level of
/// folders at a time, each level shared out among a few threads: most of the wait is the disk.
pub fn suspects(rules: &FsRules) -> io::Result<Vec<Suspect>> {
    let names = Names::new(rules);
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(MAX_WORKERS));
    let mut found = Vec::new();
    let mut level: Vec<Folder> = rules
        .writable_roots
        .iter()
        .map(|r| (r, r.clone()))
        .collect();
    for depth in 0.. {
        if level.is_empty() {
            break;
        }
        let share = level.len().div_ceil(workers).max(MIN_SHARE);
        let walked: Vec<io::Result<Walked>> = std::thread::scope(|scope| {
            let walk = |part| walk(part, depth, &names, rules);
            let started: Vec<_> = level
                .chunks(share)
                .map(|part| {
                    let thread = std::thread::Builder::new();
                    (part, thread.spawn_scoped(scope, move || walk(part)))
                })
                .collect();
            let failed = |_| Err(io::Error::other("folder scan failed"));
            started
                .into_iter()
                .map(|(part, thread)| match thread {
                    Ok(thread) => thread.join().unwrap_or_else(failed),
                    // Too little memory for another thread: this one does the share.
                    Err(_) => walk(part),
                })
                .collect()
        });
        let mut below = Vec::new();
        for part in walked {
            let part = part?;
            found.extend(part.found);
            below.extend(part.below);
        }
        level = below;
    }
    Ok(found)
}

/// (its write root, the folder)
type Folder<'a> = (&'a PathBuf, PathBuf);

struct Walked<'a> {
    found: Vec<Suspect>,
    below: Vec<Folder<'a>>,
}

/// The entries of `folders`, all `depth` levels below their roots.
fn walk<'a>(
    folders: &[Folder<'a>],
    depth: usize,
    names: &Names,
    rules: &FsRules,
) -> io::Result<Walked<'a>> {
    let (mut found, mut below) = (Vec::new(), Vec::new());
    for (root, dir) in folders {
        let entries = match std::fs::read_dir(dir).and_then(Iterator::collect::<io::Result<Vec<_>>>)
        {
            Ok(entries) => entries,
            Err(e) if depth == 0 => return Err(e),
            // Deleted by another program since its parent was listed.
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(_) => {
                found.push(Suspect::new(dir.clone(), Kind::Unreadable));
                continue;
            }
        };
        for entry in entries {
            let (path, kind) = (entry.path(), entry.file_type()?);
            let is_dir = kind.is_dir() && !kind.is_symlink();
            match names.kind(rules, root, &path, depth == 0) {
                Some(kind) => found.push(Suspect::new(path, kind)),
                None if is_dir && depth + 1 >= MAX_DEPTH => {
                    found.push(Suspect::new(path, Kind::TooDeep))
                }
                None if is_dir => below.push((*root, path)),
                None => {}
            }
        }
    }
    Ok(Walked { found, below })
}

impl Suspect {
    fn new(path: PathBuf, kind: Kind) -> Self {
        let id = (kind != Kind::Runnable)
            .then(|| file_id(&path).ok())
            .flatten();
        Self { path, kind, id }
    }
}

fn file_id(path: &Path) -> io::Result<(u32, [u32; 2])> {
    let file = std::fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let info = file_information(&file)?;
    Ok((info.volume_serial, info.index))
}

/// The names worth the full `FsRules` check, so most entries cost a set lookup.
struct Names {
    read_only: BTreeSet<String>,
    runnable: BTreeSet<String>,
}

impl Names {
    fn new(rules: &FsRules) -> Self {
        let last = rules
            .read_only_subpaths
            .iter()
            .filter_map(|p| p.file_name());
        let read_only = rules
            .read_only_names
            .iter()
            .chain(rules.read_only_pairs.iter().map(|(_, name)| name))
            .map(|n| n.to_string())
            .chain(last.map(|n| clean(&n.to_string_lossy())))
            .collect();
        Self {
            read_only,
            runnable: runnable_extensions(),
        }
    }

    /// `in_root`: a runnable file counts only directly in a root, where cmd looks first; deeper
    /// ones (`node_modules`) shadow nothing (`paths.rs`).
    fn kind(&self, rules: &FsRules, root: &Path, path: &Path, in_root: bool) -> Option<Kind> {
        let name = clean(&path.file_name()?.to_string_lossy());
        let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, ""));
        let worth = self.read_only.contains(&name) || self.read_only.contains(stem);
        if (worth || name.contains('~')) && rules.is_read_only(path) {
            return Some(Kind::ReadOnly);
        }
        if REPO_PARTS.contains(&name.as_str()) && completes_repo(path, root) {
            return Some(Kind::RepoPart);
        }
        (in_root && self.runnable.contains(ext)).then_some(Kind::Runnable)
    }
}

/// The way Windows reads a name: any case, no `:stream`, no trailing dots or spaces.
fn clean(name: &str) -> String {
    let name = name.split(':').next().unwrap_or_default();
    name.trim_end_matches(['.', ' ']).to_lowercase()
}

/// PATHEXT of this machine and Windows' own list, without dots, in lower case.
fn runnable_extensions() -> BTreeSet<String> {
    let pathext = std::env::var("PATHEXT").unwrap_or_default();
    format!("{pathext};{DEFAULT_PATHEXT}")
        .split(';')
        .map(|e| e.trim().trim_start_matches('.').to_lowercase())
        .filter(|e| !e.is_empty())
        .collect()
}

/// Sets aside what appeared during the run and reports each as blocked. A read-only name or
/// repository part is new when no such file or folder was there before, wherever it moved; a
/// runnable file when its name is new, since its content may have been rewritten.
pub fn quarantine_new(rules: &FsRules, before: &[Suspect]) -> io::Result<Vec<Blocked>> {
    let (shut, listed): (Vec<_>, Vec<_>) = before.iter().partition(|s| s.kind == Kind::Unreadable);
    let ids: BTreeSet<_> = listed.iter().filter_map(|s| s.id).collect();
    let paths: BTreeSet<&Path> = before.iter().map(|s| s.path.as_path()).collect();
    let after = suspects(rules)?;
    let new_runnable = after
        .iter()
        .filter(|s| s.kind == Kind::Runnable && !paths.contains(s.path.as_path()));
    let commands = commands_on_path(new_runnable.clone().count());
    let refused = after.iter().filter(|s| match s.kind {
        Kind::Runnable => !paths.contains(s.path.as_path()) && commands.contains(&stem(&s.path)),
        // Nobody saw what is inside, so it is known only where it was: under another name (`.git`)
        // it may be a repository a command filled.
        Kind::Unreadable => !shut.iter().any(|b| b.path == s.path && b.id == s.id),
        _ => !s.id.is_some_and(|id| ids.contains(&id)),
    });
    Ok(refused.map(|s| set_aside(&s.path)).collect())
}

fn stem(path: &Path) -> String {
    clean(&path.file_stem().unwrap_or_default().to_string_lossy())
}

/// Names of the programs cmd finds on `PATH` (`git` for `git.exe`); read only when needed.
fn commands_on_path(new_runnable: usize) -> BTreeSet<String> {
    if new_runnable == 0 {
        return BTreeSet::new();
    }
    let runnable = runnable_extensions();
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let files = std::env::split_paths(&path_var)
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten().map(|e| e.path()));
    files
        .filter(|f| runnable.contains(&clean(&f.extension().unwrap_or_default().to_string_lossy())))
        .map(|f| stem(&f))
        .collect()
}

/// Renamed in its own folder (same drive, so a rename cannot turn into a copy): git no longer
/// finds it and cmd no longer runs it. Reported where it now is, or where it stayed.
fn set_aside(path: &Path) -> Blocked {
    let mut aside = path.as_os_str().to_owned();
    aside.push(format!("{ASIDE}{}", uuid::Uuid::now_v7()));
    let now = match std::fs::rename(path, &aside) {
        Ok(()) => PathBuf::from(aside),
        Err(_) => path.to_path_buf(),
    };
    Blocked {
        kind: BlockKind::ProtectedPath,
        target: now.display().to_string(),
    }
}
