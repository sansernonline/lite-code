//! Path normalisation and the protected-path list (FR-EXEC-18, 19). Matching is lexical and
//! case-insensitive: symlinks and the real file system are the sandbox's job (CON-11, rows 5–6).
use super::fold::fold;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProtectedClass {
    Vcs,
    AgentDeskConfig,
    ShellConfig,
    PackageManagerConfig,
    KeyOrCert,
}

const VCS_DIRS: &[&str] = &[".git", ".hg", ".svn", ".bzr", ".jj"];
// The app was renamed agent-desk → lite-code on 2026-12-14; the old folders stay protected because
// an older install may still use them and a later release will migrate their data.
const APP_DIRS: &[&str] = &[
    ".lite-code",
    "com.litecode.app",
    ".agent-desk",
    "com.agentdesk.app",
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

/// `~`, `/`, `c:/` or a relative path, lower case, `/` separators, `.`/`..` resolved lexically,
/// Windows trailing dots/spaces and `::$DATA` streams removed, home variables mapped to `~`.
pub fn normalize(raw: &str) -> String {
    let mut s = fold(raw).replace('\\', "/");
    for (var, path) in [
        ("%userprofile%", "~"),
        ("%homepath%", "~"),
        ("%appdata%", "~/appdata/roaming"),
        ("%localappdata%", "~/appdata/local"),
        ("$env:userprofile", "~"),
        ("$env:home", "~"),
        ("$env:appdata", "~/appdata/roaming"),
        ("$env:localappdata", "~/appdata/local"),
        ("${home}", "~"),
        ("$home", "~"),
    ] {
        if let Some(rest) = s.strip_prefix(var) {
            s = format!("{path}{rest}");
        }
    }
    if let Some(rest) = s.strip_prefix("//./").or_else(|| s.strip_prefix("//?/")) {
        if is_device_name(rest) {
            return format!("//./{rest}");
        }
        s = rest.to_string();
    }
    let (root, body) = split_root(&s);
    let mut parts: Vec<String> = Vec::new();
    for (i, comp) in body.split('/').enumerate() {
        match comp {
            // `host:` of a remote spec (`host:/tmp`) is not a stream name; keeping the colon keeps it remote.
            _ if i == 0 && root.is_empty() && comp.len() > 2 && comp.ends_with(':') => {
                parts.push(comp.to_string())
            }
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() && root.is_empty() {
                    parts.push("..".into());
                }
            }
            _ => {
                let clean = clean_component(comp);
                if !clean.is_empty() {
                    parts.push(clean);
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

fn clean_component(comp: &str) -> String {
    let no_stream = comp.split_once(':').map_or(comp, |(name, _)| name);
    no_stream.trim_end_matches(['.', ' ']).to_string()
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
pub fn protected_class(raw: &str) -> Option<ProtectedClass> {
    let norm = normalize(raw);
    let comps = components(&norm);
    let has = |list: &[&str]| {
        comps
            .iter()
            .any(|c| list.contains(c) || short_name_of(c, list))
    };
    let pair = |list: &[(&str, &str)]| comps.windows(2).any(|w| list.contains(&(w[0], w[1])));
    let app_dir = comps
        .windows(2)
        .any(|w| CONFIG_ROOTS.contains(&w[0]) && APP_NAMES.contains(&w[1]))
        || comps.windows(3).any(|w| {
            w[0] == "appdata" && APPDATA_ROOTS.contains(&w[1]) && APP_NAMES.contains(&w[2])
        });
    if has(VCS_DIRS) {
        return Some(ProtectedClass::Vcs);
    }
    if has(APP_DIRS) || app_dir {
        return Some(ProtectedClass::AgentDeskConfig);
    }
    if has(SHELL_FILES)
        || under(&norm, SHELL_SYSTEM)
        || comps.windows(2).any(|w| w == [".config", "fish"])
    {
        return Some(ProtectedClass::ShellConfig);
    }
    if has(PACKAGE_FILES) || pair(PACKAGE_PAIRS) || under(&norm, PACKAGE_SYSTEM) {
        return Some(ProtectedClass::PackageManagerConfig);
    }
    let key_ext = comps
        .last()
        .and_then(|c| c.rsplit_once('.'))
        .is_some_and(|(_, ext)| KEY_EXTENSIONS.contains(&ext));
    if has(KEY_DIRS) || has(KEY_FILES) || key_ext || under(&norm, KEY_SYSTEM) {
        return Some(ProtectedClass::KeyOrCert);
    }
    None
}

/// Windows 8.3 short names (`GIT~1` for `.git`) reach the same file. The stem is the first up-to-6
/// characters of the name without dots and spaces, so `S~1` does not stand for `.ssh`.
fn short_name_of(comp: &str, list: &[&str]) -> bool {
    let Some((stem, n)) = comp.split_once('~') else {
        return false;
    };
    if stem.is_empty() || stem.len() > 6 || n.is_empty() || !n.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    list.iter().any(|name| {
        let bare: String = name.chars().filter(|c| !matches!(c, '.' | ' ')).collect();
        stem.len() >= bare.len().min(6) && bare.starts_with(stem)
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
