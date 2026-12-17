//! Runs commands and Lite Code's own file writes under the policy and the sandbox (FR-EXEC-01, 08,
//! 10, 11, 16; NFR-REL-06): a max wait and a stop button per command, rate limits, and one
//! emergency stop that ends every command's whole process tree within 2 seconds.
mod approvals;
pub mod command;
mod files;
mod limits;
pub mod messages;
mod runner;
mod scope;
mod stop;
mod tree;

pub use files::{write_whole, TEMP_SUFFIX};
pub use limits::{Limit, RateLimits};
pub use runner::{ExecError, ProcessInfo, Runner, StopReport};
pub use scope::ExecTool;
pub use stop::Stop;
pub use tree::run_tree;

#[cfg(test)]
mod tests;
