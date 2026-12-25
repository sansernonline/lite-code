//! The four tools of FR-TOOL-01, their functions, and the schemas a model is given.
use serde_json::{json, Value};

/// What a chat switches on and off (FR-TOOL-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Fs,
    Shell,
    Web,
    Code,
}

impl Group {
    pub const ALL: [Self; 4] = [Self::Fs, Self::Shell, Self::Web, Self::Code];

    pub fn key(self) -> &'static str {
        match self {
            Self::Fs => "builtin:fs",
            Self::Shell => "builtin:shell",
            Self::Web => "builtin:web",
            Self::Code => "builtin:code",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|g| g.key() == key)
    }

    pub fn functions(self) -> impl Iterator<Item = Func> {
        Func::ALL.into_iter().filter(move |f| f.group() == self)
    }

    /// Counted the way the web view counts (`estimateTokens`: 4 UTF-16 units a token).
    pub fn schema_tokens(self) -> usize {
        let units: usize = self
            .functions()
            .map(|f| f.schema().to_string().encode_utf16().count())
            .sum();
        units.div_ceil(4)
    }
}

/// One thing a model can call; approval policies are set per function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Func {
    Read,
    Write,
    List,
    Search,
    Shell,
    Web,
    Code,
}

impl Func {
    pub const ALL: [Self; 7] = [
        Self::Read,
        Self::Write,
        Self::List,
        Self::Search,
        Self::Shell,
        Self::Web,
        Self::Code,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Read => "builtin:fs_read",
            Self::Write => "builtin:fs_write",
            Self::List => "builtin:fs_list",
            Self::Search => "builtin:fs_search",
            Self::Shell => "builtin:shell",
            Self::Web => "builtin:web",
            Self::Code => "builtin:code",
        }
    }

    /// The name a provider accepts.
    pub fn name(self) -> &'static str {
        self.key().trim_start_matches("builtin:")
    }

    /// From a model's name or a tool key.
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|f| f.name() == name || f.key() == name)
    }

    pub fn group(self) -> Group {
        match self {
            Self::Read | Self::Write | Self::List | Self::Search => Group::Fs,
            Self::Shell => Group::Shell,
            Self::Web => Group::Web,
            Self::Code => Group::Code,
        }
    }

    /// Writes files or runs programs: asked every time (BR-EXEC-090).
    pub fn changes(self) -> bool {
        matches!(self, Self::Write | Self::Shell | Self::Code)
    }

    /// Reads inside a granted folder: changes nothing and sends nothing out.
    pub fn only_reads(self) -> bool {
        matches!(self, Self::Read | Self::List | Self::Search)
    }

    pub fn schema(self) -> Value {
        let (description, properties, required): (&str, Value, &[&str]) = match self {
            Self::Read => (
                "Read a text file inside a granted folder.",
                json!({ "path": text("Absolute file path") }),
                &["path"],
            ),
            Self::Write => (
                "Write a whole text file inside a granted folder. The user is asked first.",
                json!({ "path": text("Absolute file path"), "content": text("New file content") }),
                &["path", "content"],
            ),
            Self::List => (
                "List the entries of a granted folder.",
                json!({ "path": text("Absolute folder path") }),
                &["path"],
            ),
            Self::Search => (
                "Find lines containing a text in the files of a granted folder.",
                json!({ "path": text("Absolute folder path"), "query": text("Text to find") }),
                &["path", "query"],
            ),
            Self::Shell => (
                match cfg!(windows) {
                    true => "Run a cmd command line in the sandbox. The user is asked first. A program in the current folder needs .\\ in front.",
                    false => "Run a command line in the sandbox. The user is asked first.",
                },
                json!({
                    "command": text("Command line"),
                    "cwd": text("Absolute folder to run in"),
                    "timeoutSeconds": { "type": "integer", "minimum": 1, "maximum": 600 },
                }),
                &["command"],
            ),
            Self::Web => (
                "Fetch a public web page over http or https.",
                json!({ "url": text("Page address") }),
                &["url"],
            ),
            Self::Code => (
                "Run a short program in the sandbox and return what it prints. The user is asked first.",
                json!({
                    "code": text("Program text"),
                    "language": { "type": "string", "enum": ["python", "javascript"] },
                }),
                &["code"],
            ),
        };
        json!({
            "name": self.name(),
            "description": description,
            "parameters": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false,
            },
        })
    }
}

fn text(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}
