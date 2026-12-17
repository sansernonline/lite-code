//! FR-EXEC-09: before an irreversible command runs, list the files it would delete or overwrite,
//! taken from what the policy analysis says the command writes.
use crate::policy::analyze;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Names kept for the approval card; `count` still counts every file.
const MAX_LISTED: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Impact {
    pub count: usize,
    pub files: Vec<PathBuf>,
}

pub fn impact_of(command: &str, cwd: &Path) -> Impact {
    let mut impact = Impact {
        count: 0,
        files: Vec::new(),
    };
    for target in analyze(command).writes {
        collect(&cwd.join(target), &mut impact);
    }
    impact
}

/// Does not follow symlinked folders: deleting a link removes the link, not what it points to.
fn collect(path: &Path, impact: &mut Impact) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    if !meta.is_dir() {
        impact.count += 1;
        if impact.files.len() < MAX_LISTED {
            impact.files.push(path.to_path_buf());
        }
        return;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        collect(&entry.path(), impact);
    }
}
