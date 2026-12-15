//! A flattened POSIX-shell syntax tree: enough to see every command that would run, what feeds
//! its stdin and which files it writes. Control flow (if/while/&&) is not kept — every branch is
//! assumed to run, which can only make a decision stricter.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// Text after quote removal; `quoted` text is never split, globbed or tilde-expanded.
    Lit {
        text: String,
        quoted: bool,
    },
    Tilde,
    Var {
        name: String,
        quoted: bool,
        modified: bool,
        nested: Vec<Script>,
    },
    /// `$(...)` or backticks.
    Subst {
        script: Script,
        quoted: bool,
    },
    /// `<(...)` or `>(...)`.
    ProcSubst(Script),
    Arith(String),
    Glob(char),
    /// `{a,b}` brace expansion.
    Brace(Vec<Word>),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Word {
    pub parts: Vec<Part>,
}

impl Word {
    /// The word if it is a single unquoted literal, as shell keywords must be.
    pub fn keyword(&self) -> Option<&str> {
        match self.parts.as_slice() {
            [Part::Lit {
                text,
                quoted: false,
            }] => Some(text),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RedirOp {
    Out,
    Append,
    OutErr,
    In,
    ReadWrite,
    Dup,
    HereDoc,
    HereString,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redirect {
    pub op: RedirOp,
    pub target: Word,
    /// Here-document body (expansions kept unless the delimiter was quoted).
    pub body: Option<Word>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Simple {
    pub assigns: Vec<(String, Word)>,
    pub words: Vec<Word>,
    pub redirects: Vec<Redirect>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    Simple(Simple),
    /// `( ... )` subshell or `{ ...; }` group with its trailing redirects.
    Group(Script, Vec<Redirect>),
    /// `for NAME in ITEMS` / `select`: `items` is `None` for the C-style form.
    Loop {
        var: String,
        items: Option<Vec<Word>>,
    },
    FuncDef(String),
    /// Parsed past but not modelled (e.g. `case`): the analyser treats it as unknown code.
    Opaque(&'static str),
    Arith(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pipeline {
    pub stages: Vec<Stage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Script {
    pub pipelines: Vec<Pipeline>,
}
