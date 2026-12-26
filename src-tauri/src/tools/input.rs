//! A model's arguments, checked. Paths come out as the real ones, so the gate, the approval card
//! and the write all name the same file.
use super::messages;
use super::spec::Func;
use super::web::{check_address, BAD_URL};
use crate::fs::{on_this_disk, stays_local};
use serde::Deserialize;
use serde_json::Value;
use std::path::{Component, Path, PathBuf};
use url::Url;

const MAX_ARGS_BYTES: usize = 1024 * 1024;
/// A program travels on a command line.
const MAX_CODE_BYTES: usize = 8 * 1024;
const DEFAULT_SECONDS: u64 = 60;
const MAX_SECONDS: u64 = 600;

#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Read {
        path: PathBuf,
    },
    Write {
        path: PathBuf,
        content: String,
    },
    List {
        path: PathBuf,
    },
    Search {
        path: PathBuf,
        query: String,
    },
    Shell {
        command: String,
        cwd: Option<PathBuf>,
        seconds: u64,
    },
    Web {
        url: String,
    },
    Code {
        code: String,
        language: Language,
        /// The folder it runs in, settled before the user is asked.
        cwd: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Python,
    Javascript,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Args {
    path: Option<String>,
    content: Option<String>,
    query: Option<String>,
    command: Option<String>,
    cwd: Option<String>,
    timeout_seconds: Option<u64>,
    url: Option<String>,
    code: Option<String>,
    #[serde(default)]
    language: Language,
}

impl Input {
    /// `Err` is the text the model gets back to correct itself (FR-AGT-05).
    pub fn parse(func: Func, args: &Value) -> Result<Self, String> {
        if args.to_string().len() > MAX_ARGS_BYTES {
            return Err(messages::TOO_LARGE.into());
        }
        let bad = || messages::bad_arguments(func.name());
        // serde would also read a list by position, past the check for unused fields.
        if !args.is_object() {
            return Err(bad());
        }
        let a = Args::deserialize(args).map_err(|_| bad())?;
        // What is shown to the user must be what is used.
        let used = used_by(func);
        let unused = args.as_object().and_then(|given| {
            given
                .iter()
                .find(|(name, value)| !value.is_null() && !used.contains(&name.as_str()))
        });
        if let Some((name, _)) = unused {
            return Err(messages::unused_argument(func.name(), name));
        }
        let need = |v: Option<String>| v.filter(|v| !v.is_empty()).ok_or_else(bad);
        let path = |v: Option<String>| need(v).and_then(|p| real(&p));
        Ok(match func {
            Func::Read => Self::Read {
                path: path(a.path)?,
            },
            Func::Write => Self::Write {
                path: path(a.path)?,
                content: a.content.ok_or_else(bad)?,
            },
            Func::List => Self::List {
                path: path(a.path)?,
            },
            Func::Search => Self::Search {
                path: path(a.path)?,
                query: need(a.query)?,
            },
            Func::Shell => Self::Shell {
                command: need(a.command)?,
                cwd: a.cwd.map(|c| real(&c)).transpose()?,
                seconds: a
                    .timeout_seconds
                    .unwrap_or(DEFAULT_SECONDS)
                    .clamp(1, MAX_SECONDS),
            },
            Func::Web => Self::Web {
                url: parsed(&need(a.url)?)?,
            },
            Func::Code => {
                let code = need(a.code)?;
                if code.len() > MAX_CODE_BYTES {
                    return Err(messages::TOO_LARGE.into());
                }
                Self::Code {
                    code,
                    language: a.language,
                    cwd: None,
                }
            }
        })
    }
}

/// The fields of each tool's schema (`spec.rs`).
fn used_by(func: Func) -> &'static [&'static str] {
    match func {
        Func::Read | Func::List => &["path"],
        Func::Write => &["path", "content"],
        Func::Search => &["path", "query"],
        Func::Shell => &["command", "cwd", "timeoutSeconds"],
        Func::Web => &["url"],
        Func::Code => &["code", "language"],
    }
}

/// The address as it will be asked for: what the user approves is what is sent.
fn parsed(url: &str) -> Result<String, String> {
    let url = Url::parse(url).map_err(|_| BAD_URL)?;
    check_address(&url)?;
    Ok(url.into())
}

/// The path after every link; a file not made yet keeps its name under its real folder. A network
/// or device path is refused from its text: opening one already connects.
pub fn real(path: &str) -> Result<PathBuf, String> {
    let read_link = |p: &Path| std::fs::read_link(p).ok();
    real_with(path, read_link, |p| std::fs::canonicalize(p))
}

/// Where a write to `path` would land, through every link: the nearest folder that is there, by
/// its real path, then what is not made yet. `None` when that cannot be told.
pub(super) fn landing(path: &str) -> Option<String> {
    let given = Path::new(path);
    if !given.is_absolute() || !on_this_disk(given) || path.starts_with("//") {
        return None;
    }
    // A wildcard may match a link, and which one is known only when it runs.
    if path
        .strip_prefix(r"\\?\")
        .unwrap_or(path)
        .contains(['*', '?'])
    {
        return None;
    }
    let full = std::path::absolute(given).ok()?;
    // Where `..` is not folded away first, what follows a link cannot be told from the text.
    let climbs = full.components().any(|c| c == Component::ParentDir);
    if climbs || !stays_local(&full, |p| std::fs::read_link(p).ok()) {
        return None;
    }
    let there = full.ancestors().find(|p| p.symlink_metadata().is_ok())?;
    let rest = full.strip_prefix(there).ok()?;
    let mut landed = real(there.to_str()?).ok()?;
    landed.extend(rest.components());
    Some(landed.display().to_string())
}

pub(super) fn real_with(
    path: &str,
    read_link: impl Fn(&Path) -> Option<PathBuf>,
    canonicalize: impl Fn(&Path) -> std::io::Result<PathBuf>,
) -> Result<PathBuf, String> {
    let given = Path::new(path);
    if !given.is_absolute() || !on_this_disk(given) || path.starts_with("//") {
        return Err(messages::NOT_ABSOLUTE.into());
    }
    // `file:name` is a hidden stream on Windows, not a file of its own.
    let has_stream = given
        .components()
        .any(|c| matches!(c, Component::Normal(n) if n.to_string_lossy().contains(':')));
    if cfg!(windows) && has_stream {
        return Err(messages::STREAM_NAME.into());
    }
    // Opening a link to another machine already connects, so each step is read first.
    let given = &std::path::absolute(given).map_err(|_| messages::NOT_ABSOLUTE)?;
    if !stays_local(given, read_link) {
        return Err(messages::NOT_ABSOLUTE.into());
    }
    let resolved = canonicalize(given).or_else(|e| {
        let (Some(dir), Some(name)) = (given.parent(), given.file_name()) else {
            return Err(e);
        };
        canonicalize(dir).map(|dir| dir.join(name))
    });
    let real = resolved.map_err(|_| crate::fs::messages::path_not_found(path))?;
    // A link or a mapped drive can lead to the network after all.
    if !on_this_disk(&real) {
        return Err(messages::NOT_ABSOLUTE.into());
    }
    Ok(PathBuf::from(crate::fs::plain(&real)))
}
