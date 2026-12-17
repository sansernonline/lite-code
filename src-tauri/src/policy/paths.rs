//! Path normalisation and the protected-path list (FR-EXEC-18, 19). Matching is lexical and
//! case-insensitive: symlinks and the real file system are the sandbox's job (CON-11, rows 5–6).
use super::fold::fold;
use serde::Serialize;
use std::collections::HashSet;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtectedClass {
    Vcs,
    LiteCodeConfig,
    ShellConfig,
    PackageManagerConfig,
    KeyOrCert,
}

const VCS_DIRS: &[&str] = &[".git", ".hg", ".svn", ".bzr", ".jj"];
// The app was renamed agent-desk → lite-code on 2026-12-14; the old folders stay protected because
// an older install may still use them and a later release will migrate their data.
// `.litecode` is the workspace hooks folder (DATA-DICTIONARY, FR-EXEC-19).
const APP_DIRS: &[&str] = &[
    ".lite-code",
    "com.litecode.app",
    ".litecode",
    ".agent-desk",
    "com.agentdesk.app",
    ".agentdesk",
];
const APP_NAMES: &[&str] = &[
    "lite-code",
    "lite code",
    "litecode",
    "agent-desk",
    "agent desk",
    "agentdesk",
];
/// Per-user config roots that hold an app folder directly (`~/.config/lite-code`).
const CONFIG_ROOTS: &[&str] = &[".config", "application support"];
/// macOS files named after the app or bundle id (`com.litecode.app.plist.lockfile`, `….savedState`);
/// other bundle-id names such as `com.litecode.app.xcodeproj` are ordinary project files.
const APP_FILE_SUFFIXES: &[&str] = &[".plist", ".savedstate", ".binarycookies"];
/// Home folders: `/home/me`, `/Users/me`, `C:/Users/me` (name follows), `/root` (no name).
const HOME_PARENTS: &[&str] = &["home", "users"];
/// Under `.local`: `~/.local/share/lite-code`, `~/.local/state/lite-code` (XDG data and state).
const LOCAL_ROOTS: &[&str] = &["share", "state"];
/// Characters a Windows 8.3 short name drops from the long name, and those it turns into `_`.
const NOT_IN_SHORT_NAME: &[char] = &['.', ' ', '"', '/', '\\', ':'];
const UNDERSCORE_IN_SHORT_NAME: &[char] = &['+', ',', ';', '=', '[', ']'];
/// Under `appdata`: `AppData/Roaming/lite-code`, `AppData/Local/lite-code` (and the old agent-desk names).
const APPDATA_ROOTS: &[&str] = &["roaming", "local", "locallow"];
const SHELL_FILES: &[&str] = &[
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".bash_logout",
    ".bash_aliases",
    ".profile",
    ".zshrc",
    ".zprofile",
    ".zshenv",
    ".zlogin",
    ".zlogout",
    ".cshrc",
    ".tcshrc",
    ".kshrc",
    ".mkshrc",
    ".inputrc",
    "config.fish",
    "profile.ps1",
    "microsoft.powershell_profile.ps1",
    "microsoft.vscode_powershell_profile.ps1",
];
const SHELL_SYSTEM: &[&str] = &[
    "/etc/profile",
    "/etc/profile.d",
    "/etc/bash.bashrc",
    "/etc/bashrc",
    "/etc/zshrc",
    "/etc/zsh",
    "/etc/environment",
];
const PACKAGE_FILES: &[&str] = &[
    ".npmrc",
    ".yarnrc",
    ".yarnrc.yml",
    ".pypirc",
    "pip.conf",
    "pip.ini",
    ".gemrc",
    ".condarc",
    "nuget.config",
    "bunfig.toml",
];
const PACKAGE_PAIRS: &[(&str, &str)] = &[
    (".cargo", "config"),
    (".cargo", "config.toml"),
    (".cargo", "credentials"),
    (".cargo", "credentials.toml"),
    (".m2", "settings.xml"),
    (".gradle", "gradle.properties"),
];
const PACKAGE_SYSTEM: &[&str] = &[
    "/etc/apt",
    "/etc/yum.repos.d",
    "/etc/pacman.conf",
    "/etc/dnf",
];
const KEY_DIRS: &[&str] = &[".ssh", ".gnupg", ".aws", ".kube"];
const KEY_FILES: &[&str] = &[
    "id_rsa",
    "id_dsa",
    "id_ecdsa",
    "id_ed25519",
    ".netrc",
    "_netrc",
    ".pgpass",
];
const KEY_EXTENSIONS: &[&str] = &[
    "pem", "key", "p12", "pfx", "crt", "cer", "der", "p8", "jks", "keystore", "ppk",
];
const KEY_SYSTEM: &[&str] = &["/etc/ssl/private"];
/// Single folder names `class_of` checks on their own. `Comp::is` only knows names in
/// `PROTECTED_NAMES`, so a new name checked in `class_of` must join a list there.
const LONE_NAMES: &[&str] = &[
    "appdata", ".local", ".cache", "library", "caches", ".config",
];
/// Home variables in every shell spelling (`%v%`, `$v`, `${v}`, `$env:v`, `${env:v}`); XDG ones
/// map to their defaults so the app-folder check sees the same shape.
const HOME_VARS: &[(&str, &str)] = &[
    ("userprofile", "~"),
    ("homepath", "~"),
    ("home", "~"),
    ("localappdata", "~/appdata/local"),
    ("appdata", "~/appdata/roaming"),
    ("xdg_config_home", "~/.config"),
    ("xdg_data_home", "~/.local/share"),
    ("xdg_state_home", "~/.local/state"),
    ("xdg_cache_home", "~/.cache"),
];

/// How a folder named only dots or spaces (`...`, ` `) is read: Windows drops it, POSIX keeps it.
#[derive(Clone, Copy)]
enum BlankFolder {
    Dropped,
    Kept,
}

/// `~`, `/`, `c:/` or a relative path, lower case, `/` separators, `.`/`..` resolved lexically,
/// Windows trailing dots/spaces and `::$DATA` streams removed, home variables mapped to `~`.
pub fn normalize(raw: &str) -> String {
    normalize_as(prepare(raw), BlankFolder::Dropped)
}

/// Folded, lower case, `/` separators, home variables expanded: the input both readings share.
fn prepare(raw: &str) -> String {
    expand_home_var(fold(raw).replace('\\', "/"))
}

fn normalize_as(prepared: String, blank: BlankFolder) -> String {
    let mut s = prepared;
    if let Some(rest) = s.strip_prefix("//./").or_else(|| s.strip_prefix("//?/")) {
        if is_device_name(rest) {
            return format!("//./{rest}");
        }
        s = rest.to_string();
    }
    let (root, body) = split_root(&s);
    let mut parts: Vec<&str> = Vec::new();
    for (i, comp) in body.split('/').enumerate() {
        match comp {
            // `host:` of a remote spec (`host:/tmp`) is not a stream name; keeping the colon keeps it remote.
            _ if i == 0 && root.is_empty() && comp.len() > 2 && comp.ends_with(':') => {
                parts.push(comp)
            }
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() && root.is_empty() {
                    parts.push("..");
                }
            }
            _ => {
                let clean = clean_component(comp);
                match (clean.is_empty(), blank) {
                    (false, _) => parts.push(clean),
                    // A placeholder, so a following `..` pops it and not the real parent.
                    (true, BlankFolder::Kept) => parts.push(comp),
                    (true, BlankFolder::Dropped) => {}
                }
            }
        }
    }
    match (root.as_str(), parts.is_empty()) {
        ("", true) => ".".into(),
        ("~", true) => "~".into(),
        ("~", false) => format!("~/{}", parts.join("/")),
        (_, _) => format!("{root}{}", parts.join("/")),
    }
}

fn expand_home_var(s: String) -> String {
    for (var, path) in HOME_VARS {
        let forms = [
            format!("%{var}%"),
            format!("${{{var}}}"),
            format!("${{env:{var}}}"),
            format!("$env:{var}"),
            format!("${var}"),
        ];
        if let Some(rest) = forms.iter().find_map(|f| s.strip_prefix(f.as_str())) {
            return format!("{path}{rest}");
        }
        if let Some(rest) = s.strip_prefix(&format!("${{{var}")).and_then(after_default) {
            return format!("{path}{rest}");
        }
    }
    s
}

/// The rest after `${var:-default}` (or `-`, `:=`, `=`): the variable is set in a user shell, so its
/// value wins; the default may hold its own `${…}`.
fn after_default(s: &str) -> Option<&str> {
    let default = [":-", "-", ":=", "="]
        .iter()
        .find_map(|op| s.strip_prefix(op))?;
    let mut depth = 1;
    for (i, c) in default.char_indices() {
        depth += match c {
            '{' => 1,
            '}' => -1,
            _ => 0,
        };
        if depth == 0 {
            return Some(&default[i + 1..]);
        }
    }
    None
}

fn split_root(s: &str) -> (String, &str) {
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return (format!("{}:/", &s[..1]), &s[2..]);
    }
    if let Some(rest) = s.strip_prefix('/') {
        return ("/".into(), rest);
    }
    if s.starts_with('~') {
        // `~user/...` is someone's home: same class as `~`.
        return ("~".into(), s.split_once('/').map_or("", |(_, r)| r));
    }
    (String::new(), s)
}

fn clean_component(comp: &str) -> &str {
    let no_stream = comp.split_once(':').map_or(comp, |(name, _)| name);
    no_stream.trim_end_matches(['.', ' '])
}

fn is_device_name(rest: &str) -> bool {
    rest.starts_with("physicaldrive")
        || rest.starts_with("harddisk")
        || (rest.len() == 2 && rest.ends_with(':'))
}

/// Not relative to the working directory: rooted, home, drive, UNC or a variable.
pub fn is_absolute(raw: &str) -> bool {
    let b = raw.as_bytes();
    matches!(b.first(), Some(b'/' | b'\\' | b'~' | b'$' | b'%'))
        || (b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic())
}

pub fn components(norm: &str) -> Vec<&str> {
    norm.trim_start_matches(['/', '~'])
        .split('/')
        .filter(|c| !c.is_empty() && !c.ends_with(':'))
        .collect()
}

fn under(norm: &str, prefixes: &[&str]) -> bool {
    prefixes
        .iter()
        .any(|p| norm == *p || norm.starts_with(&format!("{p}/")))
}

/// FR-EXEC-18: checked before any allow rule, so no allow rule or hook can open these.
/// Both readings of a blank folder are checked; protected if either hits.
pub fn protected_class(raw: &str) -> Option<ProtectedClass> {
    let prepared = prepare(raw);
    let has_blank = prepared
        .split('/')
        .any(|c| !matches!(c, "" | "." | "..") && clean_component(c).is_empty());
    let kept = has_blank.then(|| normalize_as(prepared.clone(), BlankFolder::Kept));
    class_of(&normalize_as(prepared, BlankFolder::Dropped))
        .or_else(|| kept.and_then(|k| class_of(&k)))
}

fn class_of(norm: &str) -> Option<ProtectedClass> {
    let comps: Vec<Comp> = components(norm).into_iter().map(Comp::new).collect();
    let has = |list: &[&str]| comps.iter().any(|c| c.is(list));
    let pair = |list: &[(&str, &str)]| {
        comps
            .windows(2)
            .any(|w| list.iter().any(|(a, b)| w[0].is(&[a]) && w[1].is(&[b])))
    };
    let app_dir = comps
        .windows(2)
        .any(|w| w[0].is(CONFIG_ROOTS) && w[1].is(APP_NAMES))
        || comps.windows(3).any(|w| {
            let root = (w[0].is(&["appdata"]) && w[1].is(APPDATA_ROOTS))
                || (w[0].is(&[".local"]) && w[1].is(LOCAL_ROOTS));
            root && w[2].is(APP_NAMES)
        })
        || home_starts(norm, &comps).any(|h| match &comps[h..] {
            [cache, app, ..] if cache.is(&[".cache"]) => app.is(APP_NAMES),
            [lib, caches, app, ..] => {
                lib.is(&["library"]) && caches.is(&["caches"]) && app.is(APP_NAMES)
            }
            _ => false,
        })
        || comps.iter().any(|c| is_app_file(c.text));
    if has(VCS_DIRS) {
        return Some(ProtectedClass::Vcs);
    }
    if has(APP_DIRS) || app_dir {
        return Some(ProtectedClass::LiteCodeConfig);
    }
    if has(SHELL_FILES)
        || under(norm, SHELL_SYSTEM)
        || comps
            .windows(2)
            .any(|w| w[0].is(&[".config"]) && w[1].text == "fish")
    {
        return Some(ProtectedClass::ShellConfig);
    }
    if has(PACKAGE_FILES) || pair(PACKAGE_PAIRS) || under(norm, PACKAGE_SYSTEM) {
        return Some(ProtectedClass::PackageManagerConfig);
    }
    let key_ext = comps
        .last()
        .and_then(|c| c.text.rsplit_once('.'))
        .is_some_and(|(_, ext)| KEY_EXTENSIONS.contains(&ext));
    if has(KEY_DIRS) || has(KEY_FILES) || key_ext || under(norm, KEY_SYSTEM) {
        return Some(ProtectedClass::KeyOrCert);
    }
    None
}

/// A path component with the protected names its 8.3 short form can stand for, worked out once.
struct Comp<'a> {
    text: &'a str,
    shorts: Vec<&'static str>,
    /// False for most components (`src`, `a~1`): no list can hold them, so every check is skipped.
    may_match: bool,
}

impl<'a> Comp<'a> {
    fn new(text: &'a str) -> Self {
        let shorts = short_matches(text);
        let may_match = !shorts.is_empty() || PROTECTED_NAMES.contains(text);
        Self {
            text,
            shorts,
            may_match,
        }
    }

    fn is(&self, list: &[&str]) -> bool {
        self.may_match
            && (list.contains(&self.text) || self.shorts.iter().any(|n| list.contains(n)))
    }
}

/// Where a home folder's contents start in `comps`: after `~`, `home/<user>`, `users/<user>`, `root`.
fn home_starts<'a>(norm: &str, comps: &'a [Comp]) -> impl Iterator<Item = usize> + 'a {
    let tilde = norm.starts_with('~').then_some(0);
    let named = comps.iter().enumerate().filter_map(|(i, c)| {
        let skip = if HOME_PARENTS.contains(&c.text) {
            2
        } else if c.text == "root" {
            1
        } else {
            return None;
        };
        (i + skip < comps.len()).then_some(i + skip)
    });
    tilde.into_iter().chain(named)
}

/// Windows 8.3 short names reach the same file: `GIT~1` for `.git`, `COMLIT~1.APP` for
/// `com.litecode.app`, `COMLI~10.APP` once the tail needs two digits, or the hash form
/// `CO1A2B~1.APP` once four names share a prefix.
/// The extension may be left off; `S~1` does not stand for `.ssh`.
#[cfg(test)]
pub(super) fn short_name_of(comp: &str, list: &[&str]) -> bool {
    ShortName::parse(comp).is_some_and(|short| {
        list.iter()
            .any(|name| short.stands_for(&ShortForm::of(name)))
    })
}

/// Every protected name with its 8.3 parts, worked out once and sorted by first letter.
static SHORT_FORMS: LazyLock<Vec<ShortForm<'static>>> = LazyLock::new(|| {
    let mut forms: Vec<ShortForm> = PROTECTED_NAMES.iter().copied().map(ShortForm::of).collect();
    forms.sort_by_key(|f| f.base.as_bytes().first().copied());
    forms
});

/// Every name a `Comp::is` check can ask about.
static PROTECTED_NAMES: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    let lists = [
        VCS_DIRS,
        APP_DIRS,
        APP_NAMES,
        CONFIG_ROOTS,
        LOCAL_ROOTS,
        APPDATA_ROOTS,
        SHELL_FILES,
        PACKAGE_FILES,
        KEY_DIRS,
        KEY_FILES,
        LONE_NAMES,
    ];
    let pairs = PACKAGE_PAIRS.iter().flat_map(|(a, b)| [*a, *b]);
    lists.into_iter().flatten().copied().chain(pairs).collect()
});

/// The protected names a short-name component can stand for; empty when it is not a short name.
fn short_matches(comp: &str) -> Vec<&'static str> {
    let Some(short) = ShortName::parse(comp) else {
        return Vec::new();
    };
    // Every short form keeps the first letter, so only forms sharing it are compared.
    let first = short.stem.as_bytes().first().copied();
    let start = SHORT_FORMS.partition_point(|f| f.base.as_bytes().first().copied() < first);
    SHORT_FORMS[start..]
        .iter()
        .take_while(|f| f.base.as_bytes().first().copied() == first)
        .filter(|form| short.stands_for(form))
        .map(|form| form.name)
        .collect()
}

/// The 8.3 base (cut later by the tail length) and extension (3) Windows derives from a long name.
struct ShortForm<'a> {
    name: &'a str,
    base: String,
    ext: String,
}

impl<'a> ShortForm<'a> {
    fn of(name: &'a str) -> Self {
        let trimmed = name.trim_start_matches('.');
        let (base, ext) = trimmed.rsplit_once('.').unwrap_or((trimmed, ""));
        let keep = |s: &str, n: usize| -> String {
            s.chars()
                .filter(|c| !NOT_IN_SHORT_NAME.contains(c))
                .map(|c| {
                    if UNDERSCORE_IN_SHORT_NAME.contains(&c) {
                        '_'
                    } else {
                        c
                    }
                })
                .take(n)
                .collect()
        };
        Self {
            name,
            base: keep(base, 6),
            ext: keep(ext, 3),
        }
    }
}

/// A component such as `comlit~1.app`: stem, kept length of the long name, extension.
struct ShortName<'a> {
    stem: &'a str,
    kept: usize,
    ext: &'a str,
    is_hashed: bool,
}

impl<'a> ShortName<'a> {
    fn parse(comp: &'a str) -> Option<Self> {
        let (stem, tail) = comp.split_once('~')?;
        let (n, ext) = tail.split_once('.').unwrap_or((tail, ""));
        if stem.is_empty() || n.is_empty() || !n.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let is_hashed =
            stem.chars().count() == 6 && stem.chars().skip(2).all(|c| c.is_ascii_hexdigit());
        Some(Self {
            stem,
            kept: 7usize.saturating_sub(n.len()),
            ext,
            is_hashed,
        })
    }

    fn stands_for(&self, form: &ShortForm) -> bool {
        // Protected names are ASCII, so byte slices are whole characters.
        let base = form.base.as_bytes();
        let same_stem = self.stem.as_bytes() == &base[..self.kept.min(base.len())]
            || (self.is_hashed && self.stem.as_bytes().get(..2) == base.get(..2));
        same_stem && (self.ext.is_empty() || self.ext == form.ext)
    }
}

/// macOS files: `com.litecode.app.plist` (also ByHost `com.litecode.app.<id>.plist`), `….savedState`,
/// `lite-code.plist`, each with or without `.lockfile`.
fn is_app_file(comp: &str) -> bool {
    let comp = comp.strip_suffix(".lockfile").unwrap_or(comp);
    if APP_DIRS.contains(&comp) {
        return true;
    }
    let Some(stem) = APP_FILE_SUFFIXES.iter().find_map(|s| comp.strip_suffix(s)) else {
        return false;
    };
    APP_NAMES.contains(&stem)
        || APP_DIRS.iter().any(|d| {
            stem.strip_prefix(d)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        })
}

/// FR-EXEC-06 "delete the whole file system": roots, homes and OS directories, globs included.
pub fn is_wipe_root(raw: &str) -> bool {
    const ROOTS: &[&str] = &[
        "/",
        "~",
        "/home",
        "/users",
        "/root",
        "/etc",
        "/usr",
        "/bin",
        "/sbin",
        "/lib",
        "/lib32",
        "/lib64",
        "/boot",
        "/var",
        "/opt",
        "/dev",
        "/system",
        "/library",
        "/applications",
        "/private",
    ];
    const DRIVE_DIRS: &[&str] = &[
        "",
        "windows",
        "program files",
        "program files (x86)",
        "users",
        "programdata",
    ];
    let norm = normalize(raw);
    let mut comps: Vec<&str> = norm.split('/').collect();
    while comps.len() > 1
        && comps
            .last()
            .is_some_and(|c| c.chars().all(|ch| "*?.[]".contains(ch)))
    {
        comps.pop();
    }
    let base = match comps.as_slice() {
        [""] => "/".to_string(),
        [drive] if drive.ends_with(':') => format!("{drive}/"),
        _ => comps.join("/"),
    };
    if ROOTS.contains(&base.as_str()) {
        return true;
    }
    let b = base.as_bytes();
    b.len() >= 3 && b[1] == b':' && b[2] == b'/' && DRIVE_DIRS.contains(&&base[3..])
}

/// Raw disks and memory, never ordinary device files such as `/dev/null`.
pub fn is_block_device(raw: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "sd", "hd", "vd", "xvd", "nvme", "mmcblk", "disk", "rdisk", "dm-", "md", "mapper", "loop",
        "nbd", "mtdblock", "ada", "da", "mem", "kmem", "port",
    ];
    let norm = normalize(raw);
    if let Some(name) = norm.strip_prefix("//./") {
        return is_device_name(name);
    }
    let Some(name) = norm.strip_prefix("/dev/") else {
        return false;
    };
    PREFIXES.iter().any(|p| name.starts_with(p))
}

/// Files whose loss stops the machine booting (FR-EXEC-06).
pub fn is_boot_critical(raw: &str) -> bool {
    const PATHS: &[&str] = &[
        "/boot",
        "/efi",
        "/etc/fstab",
        "/etc/default/grub",
        "/etc/passwd",
        "/etc/shadow",
        "/etc/inittab",
        "/sbin/init",
        "c:/windows/system32/config",
        "c:/bootmgr",
        "c:/boot",
        "c:/windows/system32/winload.exe",
    ];
    under(&normalize(raw), PATHS)
}
