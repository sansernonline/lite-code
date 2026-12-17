//! Secret files no grant opens (FR-FS-03): `.env` and its variants, `credentials.json`, and every
//! key or certificate on the protected-path list (`id_rsa`, `*.pem`, `.ssh/` …).
//!
//! This is the name check only. A hard link gives a secret a second, harmless name: on unix a
//! file with more than one name is refused; on Windows the link count needs the unstable
//! `windows_by_handle` or a new dependency, so that gap and the OS-level deny of `.env`,
//! `credentials.json` and key files belong to the sandbox backends (rows 6a–6c).
use crate::policy::{analyze, protected_class, ProtectedClass};
use std::path::Path;

const SECRET_NAMES: &[&str] = &[".env", "credentials.json"];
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
/// Relative arguments are resolved against `cwd`, the folder the command runs in.
pub fn command_reads_secret(command: &str, cwd: &Path) -> Option<String> {
    let analysis = analyze(command);
    let args = analysis
        .segments
        .iter()
        .flat_map(|s| s.argv.iter().skip(1).cloned());
    // Raw words too: the parser reads `\` as an escape (Windows `config\.env`) and keeps
    // `< .env` out of argv.
    let raw = command.split_whitespace().map(|w| {
        w.trim_start_matches('<')
            .trim_matches(['"', '\''])
            .to_string()
    });
    args.chain(raw)
        .find(|arg| names_secret(arg.rsplit('=').next().unwrap_or(arg), cwd))
}

fn names_secret(arg: &str, cwd: &Path) -> bool {
    let name = base_name(arg);
    let is_glob = name.contains(['*', '?', '[']);
    // The real path spells out 8.3 short names (`ENV~1` → `.env`).
    let real = std::fs::canonicalize(cwd.join(arg));
    is_secret(Path::new(arg))
        || real.is_ok_and(|r| is_secret(&r))
        || (is_glob && SECRET_SAMPLES.iter().any(|s| glob(name, s)))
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
fn glob(pattern: &str, name: &str) -> bool {
    match (pattern.chars().next(), name.chars().next()) {
        (None, _) => name.is_empty(),
        (Some('*'), _) => (0..=name.len())
            .filter(|&i| name.is_char_boundary(i))
            .any(|i| glob(&pattern[1..], &name[i..])),
        (Some('['), Some(c)) => {
            let rest = pattern.find(']').map_or("", |end| &pattern[end + 1..]);
            glob(rest, &name[c.len_utf8()..])
        }
        (Some(p), Some(c)) if p == '?' || p.eq_ignore_ascii_case(&c) => {
            glob(&pattern[p.len_utf8()..], &name[c.len_utf8()..])
        }
        _ => false,
    }
}
