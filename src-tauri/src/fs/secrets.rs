//! Secret files no grant opens (FR-FS-03): `.env` and its variants, `credentials.json`, and every
//! key or certificate on the protected-path list (`id_rsa`, `*.pem`, `.ssh/` …).
//!
//! This is the name check only. A hard link gives a secret a second, harmless name: on unix a
//! file with more than one name is refused; on Windows the link count needs the unstable
//! `windows_by_handle` or a new dependency, so that gap and the OS-level deny of `.env`,
//! `credentials.json` and key files belong to the sandbox backends (rows 6a–6c).
use crate::policy::{analyze, protected_class, ProtectedClass, MAX_PROGRAM_CHARS};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf, Prefix};

const SECRET_NAMES: &[&str] = &[".env", "credentials.json"];
/// Folder levels the words of one command may name together: each is looked up on disk.
const MAX_LEVELS: usize = 10_000;
/// Names a wildcard in a shell argument is tried against (`cat .e*`, `type cred*`).
const SECRET_SAMPLES: &[&str] = &[
    ".env",
    ".env.local",
    "credentials.json",
    "id_rsa",
    "key.pem",
];

pub fn is_secret(path: &Path) -> bool {
    let text = path.to_string_lossy();
    is_secret_name(base_name(&text))
        || protected_class(&text) == Some(ProtectedClass::KeyOrCert)
        || has_other_names(path)
}

/// The first argument of a shell command that names a secret file, if any (TC-FS-005 step 2).
/// Command text is not the security boundary (CON-11); this only stops the plain cases early.
/// Relative arguments are resolved against `cwd`, the folder the command runs in. A command that
/// names more than [`MAX_LEVELS`] is stopped at the word that passes it: it cannot be checked.
pub fn command_reads_secret(command: &str, cwd: &Path) -> Option<String> {
    first_secret(command, cwd, true)
}

/// The same for program code, where `*` multiplies: Python and Node open no file by wildcard.
pub fn program_reads_secret(program: &str, cwd: &Path) -> Option<String> {
    first_secret(program, cwd, false)
}

fn first_secret(command: &str, cwd: &Path, has_wildcards: bool) -> Option<String> {
    if command.chars().count() > MAX_PROGRAM_CHARS {
        return None;
    }
    let analysis = analyze(command);
    // `cmd` drops quotes and carets before it opens a name (`".e"nv`).
    let unquoted = command.replace(['"', '^'], "");
    let args = analysis
        .segments
        .iter()
        .flat_map(|s| s.argv.iter().skip(1).cloned());
    // Raw words too: the parser reads `\` as an escape (Windows `config\.env`) and keeps
    // `< .env` out of argv.
    let words = command
        .split_whitespace()
        .chain(unquoted.split_whitespace());
    let raw = words.map(|w| {
        w.trim_start_matches('<')
            .trim_matches(['"', '\''])
            .to_string()
    });
    let mut looked_up = HashSet::new();
    let mut levels = 0;
    args.chain(raw)
        .filter(|arg| looked_up.insert(arg.clone()))
        .find(|arg| {
            levels += Path::new(arg).components().count();
            levels > MAX_LEVELS
                || names_secret(arg.rsplit('=').next().unwrap_or(arg), cwd, has_wildcards)
        })
}

fn names_secret(arg: &str, cwd: &Path, has_wildcards: bool) -> bool {
    let name = base_name(arg);
    let is_glob = has_wildcards && name.contains(['*', '?', '[']);
    // The real path spells out 8.3 short names (`ENV~1` → `.env`). Never asked of a network
    // path: opening one is already a connection.
    let full = cwd.join(arg);
    let is_local = stays_local(&full, |p| std::fs::read_link(p).ok());
    let real = is_local.then(|| std::fs::canonicalize(&full).ok());
    is_secret(Path::new(arg))
        || real.flatten().is_some_and(|r| is_secret(&r))
        || (is_glob && SECRET_SAMPLES.iter().any(|s| glob(name, s)))
}

/// On Windows only a drive letter is this machine's disk: `\\host`, `/\host`, `\\?\UNC` and
/// `\\.\` devices all start with another kind of prefix.
pub(crate) fn on_this_disk(path: &Path) -> bool {
    match path.components().next() {
        Some(Component::Prefix(p)) => {
            match p.kind() {
                Prefix::Disk(_) | Prefix::VerbatimDisk(_) => true,
                // A volume of this machine, as a folder it is mounted on leads to.
                Prefix::Verbatim(name) => name.to_string_lossy().starts_with("Volume{"),
                _ => false,
            }
        }
        _ => cfg!(unix),
    }
}

/// Follows the links of `path` from the root down, never opening past one it has not read: opening
/// a link to another machine already connects. `..` is resolved first, as Windows does it.
pub(crate) fn stays_local(path: &Path, read_link: impl Fn(&Path) -> Option<PathBuf>) -> bool {
    /// As many as Windows follows.
    const MAX_LINKS: usize = 63;
    let absolute = |p: PathBuf| std::path::absolute(&p).unwrap_or(p);
    let mut path = absolute(path.to_path_buf());
    for _ in 0..MAX_LINKS {
        if !on_this_disk(&path) {
            return false;
        }
        let mut down: Vec<&Path> = path.ancestors().collect();
        down.reverse();
        let link = down.into_iter().find_map(|p| Some((p, read_link(p)?)));
        let Some((at, target)) = link else {
            return true;
        };
        let rest = path.strip_prefix(at).unwrap_or(Path::new(""));
        let next = at.parent().unwrap_or(at).join(target);
        path = absolute(match rest.as_os_str().is_empty() {
            true => next,
            false => next.join(rest),
        });
    }
    false
}

#[cfg(unix)]
fn has_other_names(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    path.metadata().is_ok_and(|m| m.is_file() && m.nlink() > 1)
}

/// See the module note: Windows link counts are left to the sandbox backend (row 6a).
#[cfg(not(unix))]
fn has_other_names(_: &Path) -> bool {
    false
}

fn is_secret_name(name: &str) -> bool {
    // Windows drops trailing dots and spaces, so `.env.` and `.env ` open `.env`.
    let name = name.trim_end_matches(['.', ' ']).to_lowercase();
    SECRET_NAMES.contains(&name.as_str()) || name.starts_with(".env.")
}

fn base_name(text: &str) -> &str {
    text.rsplit(['/', '\\']).next().unwrap_or(text)
}

/// `*`, `?` and `[` (any one character) — wide on purpose, a false match only refuses a read.
/// Goes back to the last `*` only: trying every split at every `*` takes ages for a row of them.
fn glob(pattern: &str, name: &str) -> bool {
    let pattern = one_per_character(pattern);
    let name: Vec<char> = name.chars().collect();
    let (mut p, mut n) = (0, 0);
    let mut last_star = None;
    while n < name.len() {
        match pattern.get(p) {
            Some('*') => {
                last_star = Some((p, n));
                p += 1;
            }
            Some(c) if *c == '?' || c.eq_ignore_ascii_case(&name[n]) => {
                p += 1;
                n += 1;
            }
            _ => {
                let Some((star, from)) = last_star else {
                    return false;
                };
                last_star = Some((star, from + 1));
                (p, n) = (star + 1, from + 1);
            }
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// `[…]` as `?`; one that is never closed ends the pattern.
fn one_per_character(pattern: &str) -> Vec<char> {
    let mut out = Vec::new();
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c == '[' {
            out.push('?');
            chars.by_ref().find(|c| *c == ']');
        } else {
            out.push(c);
        }
    }
    out
}
