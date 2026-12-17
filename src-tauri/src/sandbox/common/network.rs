//! FR-SBX-04: the domains the network proxy lets through. Empty means no network.
use super::messages;
use serde::Serialize;
use std::collections::BTreeSet;

/// Serialises as the plain list the approval window shows next to the command.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct NetAllowlist(BTreeSet<String>);

impl NetAllowlist {
    /// Takes a bare host name only (`a-z`, `0-9`, `.`, `-` after lowercasing): `user@host`,
    /// `host:port`, a URL, `%`-escapes or a non-ASCII (unconverted IDN) name would be matched
    /// against something other than what the user read.
    pub fn add(&mut self, domain: &str) -> Result<(), &'static str> {
        let key = host_key(domain);
        let fine = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-');
        if key.is_empty() || key == "." || !key.chars().all(fine) {
            return Err(messages::DOMAIN_INVALID);
        }
        self.0.insert(key);
        Ok(())
    }

    pub fn allows(&self, host: &str) -> bool {
        self.0.contains(&host_key(host))
    }
}

/// Exact host match: allowing `example.com` does not allow `evil.example.com`.
fn host_key(host: &str) -> String {
    host.trim().trim_end_matches('.').to_ascii_lowercase()
}
