//! The built-in tools (FR-TOOL-01, 06, 07, 10, 11): files, shell, web and code. The model's calls
//! come in through `tool_call`; only the user's `pending_decide` can approve one, and core then
//! runs the arguments it stored itself. Commands and code run only through the gate, the sandbox
//! and `proc::Runner`.
mod attachments;
pub mod command;
mod decide;
mod engine;
mod events;
mod exec;
mod files;
mod grants;
mod input;
mod local_addr;
mod messages;
mod run;
mod settings;
mod spec;
mod state;
mod web;

pub(crate) use command::usable_rules;
pub use events::report_cancelled;
pub use state::Toolbox;

#[cfg(test)]
mod tests;
