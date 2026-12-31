//! The only place a provider key meets the network (NFR-SEC-01/02, FR-CONN-02): the web view names a
//! connection and a path, the address and the key come from here.
mod client;
pub mod commands;
mod fetch;
mod local_only;
mod place;
mod preset;
mod record;
mod target;

pub use client::{Limits, Providers, Reply, Request};
pub use fetch::{Fetch, FetchError};
pub use local_only::{run_here, ModelRef};
pub use place::{
    is_local_model, is_on_this_machine, local_target, Listing, Place, LIST_LIMIT, MAX_LIST_BODY,
};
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
    /// The chat keeps its words on this machine and the model is not confirmed to run here.
    LocalOnly,
    /// The model no longer runs where the user was told.
    PlaceChanged,
}

#[cfg(test)]
pub(crate) mod tests;
