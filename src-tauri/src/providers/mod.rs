//! The only place a provider key meets the network (NFR-SEC-01/02, FR-CONN-02): the web view names a
//! connection and a path, the address and the key come from here.
mod client;
pub mod commands;
mod preset;
mod record;
mod target;

pub use client::{Limits, Providers, Reply, Request};
pub(crate) use preset::is_local;
pub use record::{
    add_connection, confirm_connection, list_connections, remove_connection, remove_unfinished,
    renew_ids, target_for, vet_imported, ConnectionSummary, NewConnection,
};
pub use target::Target;

use serde::Serialize;

/// All that crosses to the web view about a failed call: no URL, no query, no provider text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CallError {
    Timeout,
    Unreachable,
    Refused,
    Cancelled,
}

#[cfg(test)]
pub(crate) mod tests;
