//! The user's own rules (FR-EXEC-17, 18). Allow rules are reachable only through `add_allow`, which
//! refuses protected paths, deny-listed commands and catch-all patterns, so no stored config can
//! ever switch questions off wholesale.
use super::analyze::{analyze, Analysis, Segment};
use super::messages;
use super::paths::{is_wipe_root, normalize, protected_class, ProtectedClass};
use super::shell::{as_cmd_starts, ShellKind, Slash};
use serde::Serialize;

/// FR-EXEC-17 / BR-EXEC-130: three levels and no level that turns every question off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CautionLevel {
    AskAlways,
    #[default]
    Balanced,
    AllowListed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Rule {
    /// A folder or file; covers everything below it.
    Path(String),
    /// A command line with `*` wildcards, e.g. `npm test *`.
    Command(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleError {
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct PolicyConfig {
    pub caution: CautionLevel,
    /// Where a written path really lands; unset, it is matched as written.
    landing: Option<fn(&str) -> Option<String>>,
    allow: Vec<Rule>,
    deny: Vec<Rule>,
}

impl PolicyConfig {
    pub fn with_caution(caution: CautionLevel) -> Self {
        Self {
            caution,
            ..Self::default()
        }
    }

    pub fn allow_rules(&self) -> &[Rule] {
        &self.allow
    }

    /// Without the path rules `fits` turns down: a stored one is not trusted for having been added.
    pub(crate) fn keeping_paths(mut self, fits: impl Fn(&str) -> bool) -> Self {
        self.allow.retain(|rule| match rule {
            Rule::Path(path) => fits(path),
            Rule::Command(_) => true,
        });
        self
    }

    /// Path rules then allow only what `landing` can follow, and only where it leads.
    pub(crate) fn resolving(mut self, landing: fn(&str) -> Option<String>) -> Self {
        self.landing = Some(landing);
        self
    }

    /// A rule as a build with looser checks could have stored it.
    #[cfg(test)]
    pub(crate) fn push_stored(&mut self, rule: Rule) {
        self.allow.push(rule);
    }

    /// A written path that a link carries into a protected place, with its class.
    pub(crate) fn carried_into_protected<'a>(
        &self,
        writes: &'a [String],
    ) -> Option<(ProtectedClass, &'a String)> {
        let landing = self.landing?;
        writes
            .iter()
            .find_map(|write| Some((protected_class(&landing(write)?)?, write)))
    }

    pub fn add_allow(&mut self, rule: Rule) -> Result<(), RuleError> {
        check_allow(&rule)?;
        let rule = tidy(rule);
        if !self.allow.contains(&rule) {
            self.allow.push(rule);
        }
        Ok(())
    }

    /// Taking a rule back only makes the policy stricter.
    pub fn remove_allow(&mut self, rule: &Rule) {
        self.allow.retain(|r| r != rule);
    }

    /// Deny rules only ever make the policy stricter, so any non-empty one is accepted.
    pub fn add_deny(&mut self, rule: Rule) {
        if !self.deny.contains(&rule) {
            self.deny.push(rule);
        }
    }

    pub(crate) fn denied_by(&self, a: &Analysis, shell: ShellKind) -> Option<&Rule> {
        // `cmd` mostly ignores case, and reading a deny rule wider only makes it stricter.
        let fold = |text: &str| match shell {
            ShellKind::Cmd => text.to_lowercase(),
            _ => text.to_string(),
        };
        let line = |s: &Segment| fold(&s.argv.join(" "));
        self.deny.iter().find(|rule| match rule {
            Rule::Command(p) => {
                let p = fold(p);
                a.segments.iter().any(|s| glob(&p, &line(s)))
            }
            Rule::Path(p) => a.writes.iter().any(|w| under(w, p)),
        })
    }

    /// FR-EXEC-17 "only the path or pattern the user listed": every simple command on the line needs
    /// its own rule, and one uncovered command makes the whole line ask. A command rule covers what
    /// the command runs but not where its redirects write; a folder rule covers a command only by
    /// its writes, only when it is a plain file tool, and never one that uses the network. A wrapper
    /// (`timeout 5 …`) is judged by the command it starts.
    pub(crate) fn allowed_by(&self, a: &Analysis, shell: ShellKind) -> Option<&Rule> {
        if a.segments.is_empty() && a.loose_writes.is_empty() {
            return None;
        }
        let mut first = None;
        for seg in &a.segments {
            let rule = self
                .command_rule(seg, shell)
                .or_else(|| self.folder_rule(seg));
            match rule {
                Some(rule) => _ = first.get_or_insert(rule),
                None if seg.wrapper && self.all_under_folders(&seg.redirects) => {}
                None => return None,
            }
        }
        for w in &a.loose_writes {
            first.get_or_insert(self.path_rule(w)?);
        }
        first
    }

    fn command_rule(&self, seg: &Segment, shell: ShellKind) -> Option<&Rule> {
        let rule = self
            .allow
            .iter()
            .find(|r| matches!(r, Rule::Command(p) if covers(p, &seg.argv, shell)))?;
        self.all_under_folders(&seg.redirects).then_some(rule)
    }

    fn folder_rule(&self, seg: &Segment) -> Option<&Rule> {
        if !seg.file_tool || seg.network || seg.writes.is_empty() {
            return None;
        }
        let rules: Option<Vec<&Rule>> = seg.writes.iter().map(|w| self.path_rule(w)).collect();
        rules?.first().copied()
    }

    fn all_under_folders(&self, writes: &[String]) -> bool {
        writes.iter().all(|w| self.path_rule(w).is_some())
    }

    fn path_rule(&self, write: &str) -> Option<&Rule> {
        let landed = match self.landing {
            Some(landing) => landing(write)?,
            None => write.to_string(),
        };
        self.allow
            .iter()
            .find(|r| matches!(r, Rule::Path(p) if under(&landed, p)))
    }
}

/// Programs that run whatever text they are given, so a rule for one allows everything.
const RUNS_ANYTHING: &[&str] = &[
    "cmd",
    "powershell",
    "pwsh",
    "sh",
    "bash",
    "zsh",
    "dash",
    "ksh",
    "fish",
    "wsl",
    "call",
    "start",
    "for",
    "forfiles",
    "if",
    "py",
    "python",
    "pypy",
    "node",
    "nodejs",
    "deno",
    "bun",
    "perl",
    "ruby",
    "php",
    "lua",
    "luajit",
    "rscript",
    "osascript",
    "wscript",
    "cscript",
    "mshta",
    "awk",
    "gawk",
    "tclsh",
    "groovy",
    "jshell",
    "tsx",
    "ts-node",
    "env",
    "xargs",
    "sudo",
    "doas",
    "su",
    "runas",
    "gsudo",
    "pkexec",
    "psexec",
    "ssh",
    "rundll32",
    "regsvr32",
    "installutil",
    "msiexec",
    "wmic",
    "schtasks",
    "at",
    "conhost",
    "pcalua",
    "busybox",
    "nohup",
    "nice",
    "setsid",
    "stdbuf",
    "timeout",
    "time",
    "watch",
    "flock",
    "parallel",
    "nsenter",
    "chroot",
    "unshare",
];

/// A warning longer than these pushes its own end off the screen.
const MAX_RULE_CHARS: usize = 200;
const MAX_PATH_CHARS: usize = 260;

/// Characters that hide or reorder what a person reads.
pub fn is_hidden_char(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// `C:\tools\Python3.12.EXE` is `python`.
fn base_of(program: &str) -> String {
    let program = program.to_lowercase();
    let base = program.rsplit(['/', '\\']).next().unwrap_or_default();
    let base = [".exe", ".com", ".cmd", ".bat"]
        .iter()
        .find_map(|ext| base.strip_suffix(ext))
        .unwrap_or(base);
    base.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.')
        .to_string()
}

fn runs_anything(program: &str) -> bool {
    let base = base_of(program);
    // `rundll32` and `regsvr32` lose their digits too.
    RUNS_ANYTHING
        .iter()
        .any(|p| p.trim_end_matches(|c: char| c.is_ascii_digit()) == base)
}

/// Whether a rule may end in ` *` after these words (D156). Everything else is an exact line: a
/// tool that takes a program, a script or a config from its arguments is not on the list.
fn is_open_start(start: &str) -> bool {
    let words: Vec<&str> = start.split(' ').collect();
    let Some((program, rest)) = words.split_first() else {
        return false;
    };
    match (program.to_ascii_lowercase().as_str(), rest) {
        ("npm" | "pnpm" | "yarn", ["test"]) => true,
        ("npm" | "pnpm" | "yarn", ["run", name]) => {
            let in_a_name = |c: char| c.is_alphanumeric() || "-_:.".contains(c);
            !name.starts_with('-') && name.chars().all(in_a_name) && !runs_anything(name)
        }
        ("cargo", ["test" | "check" | "build" | "clippy"]) => true,
        ("go" | "dotnet", ["test"]) => true,
        ("git", ["status" | "add"]) => true,
        _ => false,
    }
}

/// `cmd` finds `NPM` and `npm` alike; the rest of a line means what it says.
fn fold_program(line: &str, shell: ShellKind) -> String {
    if shell != ShellKind::Cmd {
        return line.to_string();
    }
    let (program, rest) = line.split_at(line.find(' ').unwrap_or(line.len()));
    format!("{}{rest}", program.to_lowercase())
}

/// An allow rule is the whole line, or a listed start and ` *`. The `*` never covers an option
/// before `--`, where the tool itself would read it (`npm test --script-shell=x`).
fn covers(pattern: &str, argv: &[String], shell: ShellKind) -> bool {
    let line = fold_program(&argv.join(" "), shell);
    let pattern = fold_program(pattern, shell);
    let Some(start) = pattern.strip_suffix(" *") else {
        return line == pattern;
    };
    let count = start.split(' ').count();
    if argv.len() <= count || fold_program(&argv[..count].join(" "), shell) != start {
        return false;
    }
    // MSBuild reads `/p:…` and `@file` as it reads `-p:…`.
    let marks: &[char] = match start.starts_with("dotnet ") {
        true => &['-', '/', '@'],
        false => &['-'],
    };
    let mut before_dashes = argv[count..].iter().take_while(|w| *w != "--");
    !before_dashes.any(|w| w.starts_with(marks))
}

/// Runs of spaces become one, as the matched command line has them.
pub fn tidy(rule: Rule) -> Rule {
    match rule {
        Rule::Command(text) => {
            let words: Vec<&str> = text.split(' ').filter(|w| !w.is_empty()).collect();
            Rule::Command(words.join(" "))
        }
        path => path,
    }
}

/// The first word, or the quoted text the line starts with.
fn program_of(pattern: &str) -> &str {
    let pattern = pattern.trim_start();
    match pattern.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next().unwrap_or_default(),
        None => pattern.split_whitespace().next().unwrap_or_default(),
    }
}

fn check_allow(rule: &Rule) -> Result<(), RuleError> {
    let (Rule::Path(text) | Rule::Command(text)) = rule;
    if text.chars().any(is_hidden_char) {
        return Err(RuleError {
            code: "hidden_characters",
            message: messages::ALLOW_RULE_HIDDEN.into(),
        });
    }
    match rule {
        Rule::Path(p) => {
            // Spaces count: a folder's name may hold them, so they are never collapsed away.
            if p.chars().count() > MAX_PATH_CHARS {
                return Err(RuleError {
                    code: "too_long",
                    message: messages::allow_rule_too_long(MAX_PATH_CHARS),
                });
            }
            if protected_class(p).is_some() {
                return Err(RuleError {
                    code: "protected_path",
                    message: messages::allow_rule_protected(p),
                });
            }
            if p.trim().is_empty() || is_wipe_root(p) || p.contains('*') {
                return Err(RuleError {
                    code: "too_broad",
                    message: messages::allow_rule_too_broad(p),
                });
            }
            Ok(())
        }
        Rule::Command(pattern) => {
            let Rule::Command(tidied) = tidy(rule.clone()) else {
                unreachable!("tidy keeps the kind");
            };
            if tidied.chars().count() > MAX_RULE_CHARS {
                return Err(RuleError {
                    code: "too_long",
                    message: messages::allow_rule_too_long(MAX_RULE_CHARS),
                });
            }
            let literal = pattern.replace('*', "");
            if literal.trim().is_empty() || pattern.trim_start().starts_with('*') {
                return Err(RuleError {
                    code: "too_broad",
                    message: messages::allow_rule_too_broad(pattern),
                });
            }
            let a = analyze(&literal);
            if let Some((category, _)) = a.hard_deny {
                return Err(RuleError {
                    code: "hard_denied",
                    message: messages::allow_rule_hard_denied(pattern, category.label()),
                });
            }
            if a.protected_write.is_some() {
                return Err(RuleError {
                    code: "protected_path",
                    message: messages::allow_rule_protected(pattern),
                });
            }
            if a.always_ask {
                return Err(RuleError {
                    code: "history_destroying",
                    message: messages::allow_rule_history_destroying(pattern),
                });
            }
            // Judged as written and as `cmd` finds the program (`cmd/c`, `@cmd`).
            let started = as_cmd_starts(&tidied, Slash::Switch);
            let readings = [tidied.as_str(), started.trim()];
            let is_any_program = |text: &&str| {
                let program = program_of(text);
                program.contains(['*', '?']) || runs_anything(program)
            };
            if readings.iter().any(is_any_program) {
                return Err(RuleError {
                    code: "too_broad",
                    message: messages::allow_rule_any_program(pattern),
                });
            }
            let is_listed = tidied.strip_suffix(" *").is_some_and(is_open_start);
            let stars = tidied.matches('*').count();
            if stars > 0 && !(stars == 1 && is_listed) {
                return Err(RuleError {
                    code: "too_broad",
                    message: messages::allow_rule_wildcard(pattern),
                });
            }
            Ok(())
        }
    }
}

fn under(path: &str, root: &str) -> bool {
    let (path, root) = (normalize(path), normalize(root));
    let relative = !path.starts_with("..")
        && !path.starts_with('/')
        && !path.starts_with('~')
        && !path.contains(':');
    path == root || (root == "." && relative) || path.starts_with(&format!("{root}/"))
}

/// `*` matches any run of characters; everything else is literal.
fn glob(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    let (first, rest) = parts.split_first().expect("split yields at least one part");
    let Some(mut remaining) = text.strip_prefix(first) else {
        return false;
    };
    for (i, part) in rest.iter().enumerate() {
        let last = i == rest.len() - 1;
        if last {
            return remaining.ends_with(part);
        }
        match remaining.find(part) {
            Some(pos) => remaining = &remaining[pos + part.len()..],
            None => return false,
        }
    }
    remaining.is_empty()
}
