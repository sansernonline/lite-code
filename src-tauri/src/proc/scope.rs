//! FR-EXEC-01 / CON-10: machine control is shell, files and processes only. There is no tool to
//! capture the screen, read the clipboard or drive another program's UI, so none can be asked for.
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecTool {
    Shell,
    FileRead,
    FileWrite,
    ProcessList,
    ProcessStop,
}

impl ExecTool {
    pub const ALL: [Self; 5] = [
        Self::Shell,
        Self::FileRead,
        Self::FileWrite,
        Self::ProcessList,
        Self::ProcessStop,
    ];

    /// A tool name from model output; anything outside the scope is `None`.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.name() == name)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Shell => "shell",
            Self::FileRead => "file_read",
            Self::FileWrite => "file_write",
            Self::ProcessList => "process_list",
            Self::ProcessStop => "process_stop",
        }
    }
}
