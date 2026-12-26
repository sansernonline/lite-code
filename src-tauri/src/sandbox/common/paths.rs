//! FR-SBX-05: where a write may land, checked on the real file system when the file is opened.
use super::backend::{BlockKind, Blocked, WriteError};
use super::vcs::{hooks_setting, work_tree_top};
use crate::fs::plain;
use crate::policy::{protected_class, ProtectedClass};
use std::io;
use std::path::{Path, PathBuf};

/// What `git add`, `commit`, `branch` and `checkout` write in the root's own `.git`; the rest of
/// it (`config`, `commondir`, `hooks`, `modules`, `worktrees`, `info`, `rebase-*`, `sequencer`)
/// can run code or point git elsewhere, so it stays read-only (Beltdown pattern, G1, G3).
/// `refs/**/*.lock` falls under `refs`. Applied to every folder git really uses (`git_dirs`).
/// `packed-refs` stays read-only: a planted `refs/replace/<sha>` line there makes the user's own
/// `git show` print other content. New refs are loose files, so `commit`, `branch`, `checkout`,
/// `switch` and `merge` still work and exit 0, though git 2.54 prints
/// `error: Unable to create '…packed-refs.lock'` on each; `branch -d` and `tag -d` lock
/// `packed-refs` and are refused inside the sandbox.
const GIT_WRITABLE: [&str; 10] = [
    "objects",
    "refs",
    "logs",
    "index",
    "index.lock",
    "HEAD",
    "HEAD.lock",
    "ORIG_HEAD",
    "FETCH_HEAD",
    "COMMIT_EDITMSG",
];

/// Inside the writable parts above, yet they make git read objects or refs from elsewhere (an
/// `alternates` line can name a `\\host\share` path and leak the user's NTLM hash).
const GIT_READ_ONLY_INSIDE: [&str; 3] = [
    "objects/info/alternates",
    "objects/info/http-alternates",
    "refs/replace",
];

/// Row 5 g1: object files are named by their hash and git never rewrites one, so in these
/// folders of `objects` a write may only create a new file (git's temp file + rename included).
const GIT_CREATE_ONLY: [&str; 1] = ["pack"];

/// The temporary index `git commit <path>` builds (`next-index-<pid>.lock`): data only.
const GIT_WRITABLE_PATTERN: &str = "next-index-*.lock";

/// Read-only wherever they appear under a root, by name in any case. A copy of what
/// `policy::protected_class` refuses inside a project (its lists are private to `policy`); the
/// test `every_read_only_name_in_fs_rules_is_refused_by_check` keeps the copy honest.
#[rustfmt::skip]
const READ_ONLY_NAMES: &[&str] = &[
    // version control (`.git` here means a nested one; the root's own is `GIT_WRITABLE`)
    ".git", ".hg", ".svn", ".bzr", ".jj",
    // Lite Code's own folders, old names included
    ".lite-code", "com.litecode.app", ".litecode", ".agent-desk", "com.agentdesk.app", ".agentdesk",
    // shell start-up files
    ".bashrc", ".bash_profile", ".bash_login", ".bash_logout", ".bash_aliases", ".profile",
    ".zshrc", ".zprofile", ".zshenv", ".zlogin", ".zlogout", ".cshrc", ".tcshrc", ".kshrc",
    ".mkshrc", ".inputrc", "config.fish", "profile.ps1", "microsoft.powershell_profile.ps1",
    "microsoft.vscode_powershell_profile.ps1",
    // package manager config
    ".npmrc", ".yarnrc", ".yarnrc.yml", ".pypirc", "pip.conf", "pip.ini", ".gemrc", ".condarc",
    "nuget.config", "bunfig.toml",
    // keys
    ".ssh", ".gnupg", ".aws", ".kube", "id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", ".netrc",
    "_netrc", ".pgpass",
];

/// Read-only as a folder and the name inside it (`.cargo/config.toml`).
const READ_ONLY_PAIRS: [(&str, &str); 7] = [
    (".cargo", "config"),
    (".cargo", "config.toml"),
    (".cargo", "credentials"),
    (".cargo", "credentials.toml"),
    (".m2", "settings.xml"),
    (".gradle", "gradle.properties"),
    (".config", "fish"),
];

/// `<read-only name>.<one of these>` is read-only too (`id_rsa.pem`); `cert.pem` alone is data.
const KEY_EXTENSIONS: [&str; 11] = [
    "pem", "key", "p12", "pfx", "crt", "cer", "der", "p8", "jks", "keystore", "ppk",
];

/// Folders the sandboxed process and Lite Code's own file tool may write, kept as real paths,
/// with the folders git really uses for each and the hooks folder its config names (read when the
/// profile is built).
#[derive(Debug, Clone, Default)]
pub struct WriteRoots {
    roots: Vec<PathBuf>,
    git_dirs: Vec<PathBuf>,
    hook_dirs: Vec<PathBuf>,
    config_files: Vec<PathBuf>,
}

/// The file-system part of the confinement, as data an OS backend enforces. Inside a root the
/// deepest entry of `read_only_subpaths` / `writable_in_git` holding a path decides; entries,
/// names and pairs are compared the way Windows reads a name (any case, no `:stream`, no trailing
/// dots or spaces) and 8.3 short names are expanded on the existing part of both sides.
/// - macOS Seatbelt: `allow file-write*` per root, `deny` per read-only subpath, `allow` per
///   `writable_in_git` entry after it (last match wins), names and pairs as `regex` denies.
/// - Linux: Landlock only grants, so bubblewrap `--ro-bind` each read-only subpath over its root
///   and `--bind` the `writable_in_git` folders back. Files directly in `.git` (`index`, `HEAD`,
///   their `.lock`) are made and renamed in `.git` itself, so they need the backend's write
///   broker (or a seccomp-notify check) reading `is_read_only`.
/// - Windows (row 6a): write ACE on each root for the restricted token's SID, a deny ACE on each
///   read-only subpath, and deny DELETE + FILE_DELETE_CHILD on the parent folders of read-only
///   subpaths, so a read-only folder cannot be renamed away and made again. An ACE cannot hold a
///   wildcard, so the write broker checks `writable_in_git_patterns` on each create.
///   Rows 6a–6c: the broker refuses a new file named like a
///   command found on `PATH` (`git.exe`, `.com`, `.bat`, `.cmd`) in a root, since Windows looks in
///   the current folder first; the backend starts git by its absolute path; and no reparse point
///   (junction, symbolic link, mount point) may be made inside a folder git uses.
/// - Every backend: an existing file in `git_objects_create_only` is never written, renamed onto
///   or replaced (Windows: deny FILE_WRITE_DATA on existing files there; Linux and macOS: the
///   broker reading `is_create_only`). Shadowing a packed object with a new loose file of the
///   same hash (g2) is still open: it needs the 6a–6c broker to hash the file on close.
///
/// Not expressible as fixed paths, so a backend's write broker checks them on each create:
/// a nested `.git` that appears mid-run (Seatbelt regex covers it), and a bare repository shape
/// made from ordinary names (`completes_repo`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FsRules {
    pub writable_roots: Vec<PathBuf>,
    /// Each root's `.git`, the folders a `.git` file and `commondir` lead to, the alternates and
    /// replace refs inside them, and the hooks folder the config names (with husky's parent).
    pub read_only_subpaths: Vec<PathBuf>,
    /// Opened again inside a read-only git folder: folders with everything in them, and files.
    pub writable_in_git: Vec<PathBuf>,
    /// Files opened again by name pattern: one `*` standing for digits in the last part.
    pub writable_in_git_patterns: Vec<PathBuf>,
    /// Each `objects` folder git uses: in `<2 hex>/` and `pack/` an existing file is never
    /// overwritten.
    pub git_objects_create_only: Vec<PathBuf>,
    pub read_only_names: Vec<&'static str>,
    pub read_only_pairs: Vec<(&'static str, &'static str)>,
    pub key_extensions: Vec<&'static str>,
}

impl FsRules {
    /// The reading every backend's write broker shares; `real` is the path after links.
    pub fn is_read_only(&self, real: &Path) -> bool {
        let Some(root) = root_of(&self.writable_roots, real) else {
            return true;
        };
        let names = cleaned_below(real, root);
        let own_git = names.first().is_some_and(|n| n == ".git");
        let ro = deepest(&self.read_only_subpaths, real, clean);
        let pattern = self.writable_in_git_patterns.iter();
        let by_pattern = pattern
            .filter(|p| matches_pattern(p, real))
            .map(|p| depth(p));
        let rw = deepest(&self.writable_in_git, real, lower).max(by_pattern.max());
        ro > rw || self.names_hit(&names[usize::from(own_git)..])
    }

    /// `real` is a file in `objects/<2 hex>/` or `objects/pack/`, where only new files are made.
    pub fn is_create_only(&self, real: &Path) -> bool {
        let Some(dir) = real.parent() else {
            return false;
        };
        let name = clean(&dir.file_name().unwrap_or_default().to_string_lossy());
        let loose = name.len() == 2 && name.bytes().all(|b| b.is_ascii_hexdigit());
        let objects = dir.parent().map(|o| in_form(o, clean));
        let in_objects = |o: &PathBuf| objects.as_ref() == Some(&in_form(o, clean));
        (loose || GIT_CREATE_ONLY.contains(&name.as_str()))
            && self.git_objects_create_only.iter().any(in_objects)
    }

    fn names_hit(&self, names: &[String]) -> bool {
        let named = |n: &str| self.read_only_names.contains(&n);
        let key_file = names
            .last()
            .and_then(|n| n.rsplit_once('.'))
            .is_some_and(|(stem, ext)| named(stem) && self.key_extensions.contains(&ext));
        let pair = names.windows(2).any(|w| {
            let w = (w[0].as_str(), w[1].as_str());
            self.read_only_pairs.contains(&w)
        });
        key_file || pair || names.iter().any(|n| named(n))
    }
}

impl WriteRoots {
    pub fn new(roots: &[PathBuf]) -> io::Result<Self> {
        let roots: Vec<PathBuf> = roots
            .iter()
            .map(|r| r.canonicalize())
            .collect::<io::Result<_>>()?;
        if roots.iter().any(|root| crate::app_folder::overlaps(root)) {
            let refused = crate::app_folder::RUN_REFUSED;
            return Err(io::Error::new(io::ErrorKind::InvalidInput, refused));
        }
        let git_dirs = roots.iter().flat_map(|r| git_dirs(r)).collect();
        let config_files: Vec<PathBuf> = roots.iter().flat_map(|r| included_configs(r)).collect();
        let hook_dirs = roots
            .iter()
            .flat_map(|r| hook_dirs(r, &config_files))
            .collect();
        Ok(Self {
            roots,
            git_dirs,
            hook_dirs,
            config_files,
        })
    }

    pub fn rules(&self) -> FsRules {
        let under = |parts: &'static [&str]| {
            let dirs = self.git_dirs.iter();
            dirs.flat_map(|d| parts.iter().map(|p| d.join(p)))
                .collect::<Vec<_>>()
        };
        let mut read_only: Vec<PathBuf> = self.roots.iter().map(|r| r.join(".git")).collect();
        read_only.extend(self.git_dirs.iter().cloned());
        read_only.extend(under(&GIT_READ_ONLY_INSIDE));
        read_only.extend(self.hook_dirs.iter().cloned());
        read_only.extend(self.config_files.iter().cloned());
        read_only.dedup();
        FsRules {
            writable_roots: self.roots.clone(),
            read_only_subpaths: read_only,
            writable_in_git: under(&GIT_WRITABLE),
            writable_in_git_patterns: under(&[GIT_WRITABLE_PATTERN]),
            git_objects_create_only: under(&["objects"]),
            read_only_names: READ_ONLY_NAMES.to_vec(),
            read_only_pairs: READ_ONLY_PAIRS.to_vec(),
            key_extensions: KEY_EXTENSIONS.to_vec(),
        }
    }

    /// A write by the sandboxed process: the real path after links and junctions, so a link made
    /// earlier cannot carry it outside. Protected paths stay read-only even inside a root, except
    /// the root's own `.git` and key-like files in ordinary project folders (`node_modules`).
    pub fn check(&self, path: &Path) -> Result<PathBuf, Blocked> {
        let (real, root) = self.inside(path)?;
        let own_git = cleaned_below(&real, root)
            .first()
            .is_some_and(|n| n == ".git")
            || self.git_dirs.iter().any(|d| holds(d, &real));
        let rules = self.rules();
        let overwrite = rules.is_create_only(&real) && real.symlink_metadata().is_ok();
        let refused = rules.is_read_only(&real)
            || overwrite
            || (!own_git && (protected_for_process(&real) || completes_repo(&real, root)));
        if refused {
            return Err(blocked(path, BlockKind::ProtectedPath));
        }
        Ok(real)
    }

    /// A write by Lite Code's own file tool: the full protected-path list (FR-EXEC-18, TC-EXEC-027).
    pub fn check_own_write(&self, path: &Path) -> Result<PathBuf, Blocked> {
        let (real, _) = self.inside(path)?;
        if protected_class(&plain(&real)).is_some() {
            return Err(blocked(path, BlockKind::ProtectedPath));
        }
        Ok(real)
    }

    /// The common-layer write for backends without a handle-based broker (the test fake).
    pub fn write_own(&self, path: &Path, text: &str) -> Result<(), WriteError> {
        let real = self.check_own_write(path).map_err(WriteError::Blocked)?;
        crate::proc::write_checked(&real, text.as_bytes()).map_err(WriteError::Io)
    }

    fn inside(&self, path: &Path) -> Result<(PathBuf, &PathBuf), Blocked> {
        let outside = || blocked(path, BlockKind::OutsideWriteRoots);
        let real = resolve(path).map_err(|_| outside())?;
        let root = root_of(&self.roots, &real).ok_or_else(outside)?;
        if has_other_names(&real) {
            return Err(outside());
        }
        Ok((real, root))
    }
}

fn blocked(path: &Path, kind: BlockKind) -> Blocked {
    Blocked {
        kind,
        target: path.display().to_string(),
    }
}

fn protected_for_process(real: &Path) -> bool {
    match protected_class(&plain(real)) {
        None => false,
        // `cert.pem` in a project folder is data; `.ssh/x.pem` or `id_rsa.pem` is not.
        Some(ProtectedClass::KeyOrCert) => {
            protected_class(&plain(&real.with_extension(""))).is_some()
        }
        Some(_) => true,
    }
}

/// G2: a folder with `HEAD` + `objects/` + `refs/` (or `HEAD` + `commondir`) is a repository git
/// finds by walking up from a subfolder, and its `config` runs programs. Any part of the path that
/// would complete that shape in its folder is refused, whichever part comes last.
pub(crate) fn completes_repo(real: &Path, root: &Path) -> bool {
    real.ancestors()
        .take_while(|part| *part != root)
        .any(|part| match (part.parent(), part.file_name()) {
            (Some(dir), Some(name)) => completes_repo_in(dir, &clean(&name.to_string_lossy())),
            _ => false,
        })
}

fn completes_repo_in(dir: &Path, name: &str) -> bool {
    let has = |n: &str| dir.join(n).exists();
    let objects_and_refs = has("objects") && has("refs");
    match name {
        "head" => objects_and_refs || has("commondir"),
        "config" | "gitdir" => objects_and_refs,
        "commondir" => has("HEAD") || objects_and_refs,
        "objects" => has("HEAD") && (has("refs") || has("config")),
        "refs" => has("HEAD") && (has("objects") || has("config")),
        _ => false,
    }
}

/// Item 2: the folders git really uses for `root`: `.git`, or the one a `.git` file names
/// (`gitdir: ./.bare`), and the common folder its `commondir` names. Read as text: running git
/// would run the project's config.
fn git_dirs(root: &Path) -> Vec<PathBuf> {
    let dot_git = root.join(".git");
    let git_dir = pointed_to(&dot_git, "gitdir:").unwrap_or(dot_git);
    let common = pointed_to(&git_dir.join("commondir"), "");
    std::iter::once(git_dir).chain(common).collect()
}

/// The existing folder a pointer file names, relative to the file's own folder.
fn pointed_to(file: &Path, prefix: &str) -> Option<PathBuf> {
    let text = std::fs::read_to_string(file).ok()?;
    let target = text.trim().strip_prefix(prefix)?.trim();
    file.parent()?.join(target).canonicalize().ok()
}

/// G6 (husky): the hooks folders the user's own commits may run, read-only so a run cannot plant
/// a hook for later. husky's `_` folder only calls the scripts beside it, so its parent too.
fn hook_dirs(root: &Path, included: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = hooks_path(root).into_iter().collect();
    dirs.extend(written_hooks_paths(root, included));
    let husky = dirs
        .iter()
        .filter(|d| d.file_name() == Some("_".as_ref()))
        .filter_map(|d| d.parent().map(Path::to_path_buf))
        .collect::<Vec<_>>();
    dirs.extend(husky);
    dirs
}

/// Round 5 item 2: every `core.hooksPath` written in the repository's config files and the files
/// they include, read as text. An `includeIf "onbranch:…"` value is not in effect now but is after
/// a checkout. A relative value is taken from the folder holding `.git`.
fn written_hooks_paths(root: &Path, included: &[PathBuf]) -> Vec<PathBuf> {
    let Some(top) = repo_top(root) else {
        return Vec::new();
    };
    let files = repo_configs(root)
        .into_iter()
        .chain(included.iter().cloned());
    let texts = files.filter_map(|f| std::fs::read(f).ok());
    let values =
        texts.flat_map(|t| section_values(&String::from_utf8_lossy(&t), &["core"], "hookspath"));
    values
        .filter_map(|v| resolve(&include_target(top, &v)).ok())
        .collect()
}

/// The effective `core.hooksPath` (any scope, includes followed), whether the folder exists yet or
/// not. A relative value is taken from the work tree's top, the way git runs hooks. Outside every
/// repository no commit runs a hook, so git is not started.
fn hooks_path(root: &Path) -> Option<PathBuf> {
    repo_top(root)?;
    let value = hooks_setting(root)?;
    if Path::new(&value).is_absolute() {
        return resolve(Path::new(&value)).ok();
    }
    let top = work_tree_top(root).unwrap_or_else(|| root.to_path_buf());
    resolve(&join_parts(top, &value)).ok()
}

fn repo_top(root: &Path) -> Option<&Path> {
    root.ancestors().find(|d| d.join(".git").exists())
}

/// Joined part by part: a `\\?\` base does not split on `/`, and `..` may lead to a missing folder.
fn join_parts(base: PathBuf, rel: &str) -> PathBuf {
    rel.split(['/', '\\']).fold(base, |dir, part| match part {
        "" | "." => dir,
        ".." => dir.parent().map_or(dir.clone(), Path::to_path_buf),
        _ => dir.join(part),
    })
}

/// git's own limit on nested includes.
const MAX_INCLUDE_DEPTH: usize = 10;

/// Round 4 item 1: a file the repository's config includes can set `core.hooksPath` or
/// `core.fsmonitor` for the user's next git, so it is read-only, whether it exists yet or not.
/// Every `includeIf` condition counts as met. Read as text, so no git starts. `.gitmodules` stays
/// writable: git refuses `update = !command` from it and refuses `ext::` URLs by default.
fn included_configs(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for config in repo_configs(root) {
        collect_includes(&config, MAX_INCLUDE_DEPTH, &mut found);
    }
    found
}

/// The repository's own `config` and `config.worktree`, in every folder git uses.
fn repo_configs(root: &Path) -> Vec<PathBuf> {
    let dirs = repo_top(root).map(git_dirs).unwrap_or_default();
    dirs.iter()
        .flat_map(|d| [d.join("config"), d.join("config.worktree")])
        .collect()
}

fn collect_includes(config: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let (Some(dir), Ok(bytes)) = (config.parent(), std::fs::read(config)) else {
        return;
    };
    let text = String::from_utf8_lossy(&bytes);
    for value in section_values(&text, &["include", "includeif"], "path") {
        let Ok(file) = resolve(&include_target(dir, &value)) else {
            continue;
        };
        if depth > 0 && !found.contains(&file) {
            found.push(file.clone());
            collect_includes(&file, depth - 1, found);
        }
    }
}

/// Relative to the including file's folder; `~/` is the home folder, as git reads it.
fn include_target(dir: &Path, value: &str) -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
    match (value.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => join_parts(PathBuf::from(home), rest),
        _ if Path::new(value).is_absolute() => PathBuf::from(value),
        _ => join_parts(dir.to_path_buf(), value),
    }
}

/// The values of `key` (lowercase) under the named sections, any subsection (`[includeIf "…"]`).
/// Continued lines are not joined.
fn section_values(text: &str, sections: &[&str], key: &str) -> Vec<String> {
    let mut in_section = false;
    let mut values = Vec::new();
    for line in text.lines() {
        let mut line = line.trim();
        if let Some((section, after)) = line.strip_prefix('[').and_then(split_header) {
            in_section = sections.contains(&section.as_str());
            line = after;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if in_section && name.trim().eq_ignore_ascii_case(key) {
            values.push(config_value(value));
        }
    }
    values
}

/// `name "sub"]` or `name.sub]` → the lowercase name and the text after `]`.
fn split_header(rest: &str) -> Option<(String, &str)> {
    let name_end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))?;
    let mut tail = &rest[name_end..];
    if let Some(sub) = tail.trim_start().strip_prefix('"') {
        tail = &sub[closing_quote(sub)?..];
    }
    let after = &tail[tail.find(']')? + 1..];
    Some((rest[..name_end].to_ascii_lowercase(), after.trim()))
}

/// The byte just after the `"` that ends a quoted subsection (`\"` does not end it).
fn closing_quote(sub: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in sub.char_indices() {
        match c {
            '"' if !escaped => return Some(i + 1),
            _ => escaped = c == '\\' && !escaped,
        }
    }
    None
}

/// A config value with its quotes, escapes and trailing comment taken out.
fn config_value(raw: &str) -> String {
    let mut out = String::new();
    let mut quoted = false;
    let mut chars = raw.trim().chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' => out.extend(chars.next()),
            '#' | ';' if !quoted => break,
            _ => out.push(c),
        }
    }
    out.trim_end().to_string()
}

/// The root holding `path`, compared as stored: roots and the real path are both canonical.
fn root_of<'a>(roots: &'a [PathBuf], path: &Path) -> Option<&'a PathBuf> {
    roots
        .iter()
        .filter(|p| path.starts_with(p))
        .max_by_key(|p| depth(p))
}

/// The depth of the deepest entry of `list` holding `path`, names compared in the `form` given:
/// `clean` (wider) for read-only entries, `lower` (no `:stream`, no trailing dots) for writable.
fn deepest(list: &[PathBuf], path: &Path, form: fn(&str) -> String) -> Option<usize> {
    let path = in_form(path, form);
    let held = list.iter().filter(|p| path.starts_with(&in_form(p, form)));
    held.map(|p| depth(p)).max()
}

fn holds(base: &Path, path: &Path) -> bool {
    in_form(path, clean).starts_with(&in_form(base, clean))
}

fn in_form(path: &Path, form: fn(&str) -> String) -> Vec<String> {
    path.iter().map(|c| form(&c.to_string_lossy())).collect()
}

fn lower(name: &str) -> String {
    name.to_ascii_lowercase()
}

/// `real` is a file directly in the pattern's folder whose name has digits where the `*` is.
fn matches_pattern(pattern: &Path, real: &Path) -> bool {
    let (Some(dir), Some(real_dir)) = (pattern.parent(), real.parent()) else {
        return false;
    };
    let name = real.file_name().unwrap_or_default().to_string_lossy();
    let name = name.to_ascii_lowercase();
    let wanted = pattern.file_name().unwrap_or_default().to_string_lossy();
    let Some((head, tail)) = wanted.split_once('*') else {
        return false;
    };
    let digits = name
        .strip_prefix(head)
        .and_then(|n| n.strip_suffix(tail))
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
    digits && in_form(dir, lower) == in_form(real_dir, lower)
}

fn depth(path: &Path) -> usize {
    path.components().count()
}

/// The names below `root`, the way Windows reads them.
fn cleaned_below(real: &Path, root: &Path) -> Vec<String> {
    let rel = real.strip_prefix(root).unwrap_or(real);
    rel.iter().map(|c| clean(&c.to_string_lossy())).collect()
}

/// How Windows reads a name: any case, no `:stream`, no trailing dots or spaces.
fn clean(name: &str) -> String {
    let no_stream = name.split_once(':').map_or(name, |(n, _)| n);
    no_stream.trim_end_matches(['.', ' ']).to_ascii_lowercase()
}

/// A hard link's other name may be outside every root, and nothing on the path shows it.
#[cfg(unix)]
fn has_other_names(real: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    real.symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.nlink() > 1)
}

/// The link count needs `MetadataExt::number_of_links`, still unstable (`windows_by_handle`), or a
/// new `windows-sys` dependency; the Windows backend (row 6a) reads `nNumberOfLinks` from
/// `GetFileInformationByHandle` on the handle it opens, which also closes the swap race.
#[cfg(not(unix))]
fn has_other_names(_: &Path) -> bool {
    false
}

/// The real path of the deepest part that exists, plus the parts not created yet. A relative path,
/// a dangling link or a `..` after the existing part cannot be resolved, so it is refused.
fn resolve(path: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut missing = Vec::new();
    let mut existing = path;
    while existing.symlink_metadata().is_err() {
        missing.push(existing.file_name().ok_or(io::ErrorKind::InvalidInput)?);
        existing = existing.parent().ok_or(io::ErrorKind::InvalidInput)?;
    }
    let real = existing.canonicalize()?;
    Ok(missing.iter().rev().fold(real, |p, part| p.join(part)))
}
