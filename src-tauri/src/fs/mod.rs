//! File-access layer (FR-FS-01–03, 05, 07, 10, 11 · FR-EXEC-09). Every agent read, write, listing
//! and search goes through [`FileAccess`]: it resolves the real path, refuses secret files, finds an
//! active grant and writes one `file_access` audit row per attempt. Grants live behind a shared
//! handle, so a revoke reaches a turn that is already running. Row 8 part b (masking, diff
//! approval, checkpoints, local-only mode) sits beside them: every write saves into the round's
//! [`Checkpoint`] first, and cloud-bound content is masked or blocked in `send_to_model`.
mod access;
mod checkpoint;
mod diff;
mod grants;
mod impact;
mod local_only;
mod mask;
pub mod messages;
mod search;
mod secrets;

pub(crate) use access::{load_for, MAX_LOAD_BYTES};
pub use access::{Access, Decision, FileAccess, FileOpKind, FsError, PendingWrite, Session};
pub use checkpoint::{Checkpoint, Restored};
pub use diff::line_diff;
pub(crate) use grants::grantable;
pub use grants::{plain, Grant, GrantExpiry, GrantLevel, GrantStatus, GrantView, Grants, NewGrant};
pub use impact::{impact_of, Impact};
pub use local_only::{enable_tool, selectable_routes, DataRoute, ModelMode, ToolReach};
pub use mask::{mask, mask_for_cloud, Masked, RedactionCounts};
pub(crate) use search::{Query, SearchLimits};
pub use search::{SearchHit, SearchResult, MAX_SEARCH_HITS};
pub use secrets::{command_reads_secret, is_secret, program_reads_secret};
pub(crate) use secrets::{on_this_disk, stays_local};

#[cfg(test)]
mod cloud_tests;
#[cfg(test)]
mod hardening_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod write_tests;
