//! FR-SBX-06: hooks, filters and tool config found inside a project are written by whoever made
//! the project, so none loads until the user reviewed it and pressed allow (`hook_trust`,
//! `mcp_server_trust`).
use super::messages;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub enum Load {
    Trusted(Vec<u8>),
    /// Show `messages::PROJECT_ITEM_UNTRUSTED` and do not run it.
    Untrusted,
}

/// Trust is pinned to the exact content the user saw, so a later edit needs a new approval.
#[derive(Debug, Default)]
pub struct ProjectTrust(HashSet<Pin>);

/// The real path and the SHA-256 of the content the user approved.
type Pin = (PathBuf, [u8; 32]);

impl ProjectTrust {
    /// `shown` is the SHA-256 of the content the review window showed. If the file changed after
    /// that, the user approved something else, so nothing is pinned.
    pub fn trust(&mut self, path: &Path, shown: &[u8; 32]) -> io::Result<()> {
        let (key, _) = read(path)?;
        if &key.1 != shown {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                messages::PROJECT_ITEM_CHANGED,
            ));
        }
        self.0.insert(key);
        Ok(())
    }

    pub fn load(&self, path: &Path) -> io::Result<Load> {
        let (key, bytes) = read(path)?;
        Ok(if self.0.contains(&key) {
            Load::Trusted(bytes)
        } else {
            Load::Untrusted
        })
    }
}

/// What the review window pins: the SHA-256 of the bytes it shows.
pub fn content_hash(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn read(path: &Path) -> io::Result<(Pin, Vec<u8>)> {
    let real = path.canonicalize()?;
    let bytes = std::fs::read(&real)?;
    let hash = content_hash(&bytes);
    Ok(((real, hash), bytes))
}
