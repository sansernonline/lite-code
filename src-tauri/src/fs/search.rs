//! Finding lines under a granted folder. The check needs the store; the scan that follows does
//! not, so no lock is held while files are read and masked. Every size has a cap.
use super::access::{allowed, FileAccess, FileOpKind, FsError, Session};
use super::local_only::DataRoute;
use super::mask::{mask, mask_for_cloud};
use super::{messages, secrets};
use crate::proc::messages::STOPPED_REQUEST;
use serde::Serialize;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub path: PathBuf,
    pub line_no: usize,
    pub line: String,
}

/// Stops a broad needle from filling memory; `is_truncated` tells the caller more were left out.
pub const MAX_SEARCH_HITS: usize = 1_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub hits: Vec<SearchHit>,
    pub is_truncated: bool,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SearchLimits {
    pub file_bytes: u64,
    pub total_bytes: u64,
    pub files: usize,
    pub line_chars: usize,
}

impl Default for SearchLimits {
    fn default() -> Self {
        Self {
            file_bytes: 4 * 1024 * 1024,
            total_bytes: 64 * 1024 * 1024,
            files: 20_000,
            line_chars: 2_000,
        }
    }
}

/// What a checked search looks for.
pub(crate) struct Query<'a> {
    pub conversation: Option<&'a str>,
    pub now: i64,
    pub dir: &'a Path,
    pub needle: &'a str,
    pub route: DataRoute,
}

impl FileAccess {
    /// Lines containing `needle` under a granted folder, at most `MAX_SEARCH_HITS`. Secret files
    /// and symlinks are skipped, so no secret text and no path outside the grant reaches the
    /// result. Cloud-bound hits pass the same gate as `send_to_model`: local-only files drop out,
    /// and the whole file is masked before its lines are matched (a PEM body needs its header).
    pub fn search(
        &self,
        s: &Session,
        dir: &Path,
        needle: &str,
        route: DataRoute,
    ) -> Result<SearchResult, FsError> {
        self.check_search(s, dir, needle, route)?;
        let query = Query {
            conversation: s.conversation,
            now: s.now,
            dir,
            needle,
            route,
        };
        self.scan(&query, SearchLimits::default(), &|| false)
    }

    pub(crate) fn check_search(
        &self,
        s: &Session,
        dir: &Path,
        needle: &str,
        route: DataRoute,
    ) -> Result<(), FsError> {
        if needle.is_empty() {
            return Err(FsError::Denied(messages::EMPTY_SEARCH.into()));
        }
        allowed(self.check(s, FileOpKind::List, dir)?)?;
        match route {
            DataRoute::Cloud => self.cloud_allowed(s, dir),
            DataRoute::OnDevice => Ok(()),
        }
    }

    /// Only after `check_search`. `is_stopped` is asked before each file.
    pub(crate) fn scan(
        &self,
        query: &Query,
        limits: SearchLimits,
        is_stopped: &dyn Fn() -> bool,
    ) -> Result<SearchResult, FsError> {
        let mut files = Vec::new();
        let mut is_truncated = !files_in(query.dir, &mut files, limits.files);
        let mut hits = Vec::new();
        let mut read = 0;
        for path in files {
            if is_stopped() {
                return Err(FsError::Denied(STOPPED_REQUEST.into()));
            }
            let room = MAX_SEARCH_HITS + 1 - hits.len();
            if room == 0 {
                break;
            }
            let size = path.metadata().map_or(0, |m| m.len());
            read += size.min(limits.file_bytes);
            if read > limits.total_bytes {
                is_truncated = true;
                break;
            }
            is_truncated |= size > limits.file_bytes;
            // The raw scan reads line by line and filters out most files before any masking.
            let raw = search_file(&path, query, room, limits);
            if query.route == DataRoute::OnDevice || raw.is_empty() {
                hits.extend(raw);
            } else if !self.is_kept_local(&path, query.conversation, query.now) {
                hits.extend(search_masked(&path, query, room, limits)?);
            }
        }
        is_truncated |= hits.len() > MAX_SEARCH_HITS;
        hits.truncate(MAX_SEARCH_HITS);
        Ok(SearchResult { hits, is_truncated })
    }
}

/// `false` when there are more than `most` files.
fn files_in(dir: &Path, files: &mut Vec<PathBuf>, most: usize) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return true;
    };
    for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_symlink() || secrets::is_secret(&path) {
            continue;
        }
        if meta.is_dir() {
            if !files_in(&path, files, most) {
                return false;
            }
        } else if files.len() == most {
            return false;
        } else {
            files.push(path);
        }
    }
    true
}

/// Line by line, so a file never sits in memory whole.
fn search_file(path: &Path, query: &Query, room: usize, limits: SearchLimits) -> Vec<SearchHit> {
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let lines = BufReader::new(file.take(limits.file_bytes))
        .lines()
        .map_while(Result::ok);
    hits_in(path, lines, query.needle, room, limits.line_chars)
}

fn search_masked(
    path: &Path,
    query: &Query,
    room: usize,
    limits: SearchLimits,
) -> Result<Vec<SearchHit>, FsError> {
    let Ok(file) = std::fs::File::open(path) else {
        return Ok(Vec::new());
    };
    let mut bytes = Vec::new();
    if file
        .take(limits.file_bytes)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return Ok(Vec::new());
    }
    let masked = mask_for_cloud(&String::from_utf8_lossy(&bytes), mask).map_err(FsError::Denied)?;
    let lines = masked.text.lines().map(str::to_string);
    Ok(hits_in(path, lines, query.needle, room, limits.line_chars))
}

fn hits_in(
    path: &Path,
    lines: impl Iterator<Item = String>,
    needle: &str,
    room: usize,
    line_chars: usize,
) -> Vec<SearchHit> {
    lines
        .enumerate()
        .filter(|(_, l)| l.contains(needle))
        .take(room)
        .map(|(i, mut line)| {
            if let Some((at, _)) = line.char_indices().nth(line_chars) {
                line.truncate(at);
            }
            SearchHit {
                path: path.to_path_buf(),
                line_no: i + 1,
                line,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::TempDir;

    fn scan(dir: &Path, limits: SearchLimits, is_stopped: &dyn Fn() -> bool) -> (usize, bool) {
        let query = Query {
            conversation: None,
            now: 0,
            dir,
            needle: "x",
            route: DataRoute::OnDevice,
        };
        match FileAccess::default().scan(&query, limits, is_stopped) {
            Ok(found) => (found.hits.len(), found.is_truncated),
            Err(_) => (0, false),
        }
    }

    fn three_files(name: &str) -> TempDir {
        let dir = TempDir::new(name);
        for file in ["a", "b", "c"] {
            std::fs::write(dir.0.join(file), "xxxxxxxxx\n").unwrap();
        }
        dir
    }

    #[test]
    fn nfr_perf_s8_a_search_is_capped_per_file_in_total_and_in_files() {
        let dir = three_files("searchcaps");
        let limits = SearchLimits::default;
        let none = || false;

        let per_file = SearchLimits {
            file_bytes: 4,
            line_chars: 2,
            ..limits()
        };
        let total = SearchLimits {
            total_bytes: 25,
            ..limits()
        };
        let files = SearchLimits {
            files: 1,
            ..limits()
        };

        assert_eq!(scan(&dir.0, limits(), &none), (3, false));
        assert_eq!(scan(&dir.0, per_file, &none), (3, true));
        assert_eq!(scan(&dir.0, total, &none), (2, true));
        assert_eq!(scan(&dir.0, files, &none), (1, true));
    }

    #[test]
    fn fr_exec_16_s8_a_search_stops_between_files() {
        let dir = three_files("searchstop");
        let asked = std::cell::Cell::new(0);
        let query = Query {
            conversation: None,
            now: 0,
            dir: &dir.0,
            needle: "x",
            route: DataRoute::OnDevice,
        };

        let found = FileAccess::default().scan(&query, SearchLimits::default(), &|| {
            asked.set(asked.get() + 1);
            asked.get() > 1
        });

        assert!(matches!(found, Err(FsError::Denied(m)) if m == STOPPED_REQUEST));
        assert_eq!(asked.get(), 2);
    }
}
