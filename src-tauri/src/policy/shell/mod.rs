mod ast;
mod cmd;
pub mod escape;
mod parser;

pub use ast::{Part, Pipeline, RedirOp, Redirect, Script, Simple, Stage, Word};
pub(crate) use cmd::{
    as_cmd_reads, as_cmd_starts, cmd_commands, has_percent_modifier, is_plain_cmd_line, Slash,
};
pub(crate) use parser::parse_at;
pub use parser::{parse, ParseError, MAX_DEPTH, MAX_LEN};
use serde::{Deserialize, Serialize};

/// API-SPEC `command_simulate.shell`: which shell will run the line. PowerShell and cmd keep `\` as a
/// path separator; bash treats it as an escape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShellKind {
    #[default]
    Bash,
    Pwsh,
    Cmd,
}

impl ShellKind {
    pub(crate) fn backslash_is_literal(self) -> bool {
        self != Self::Bash
    }
}
