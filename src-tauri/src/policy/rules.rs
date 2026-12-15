//! The user's own rules (FR-EXEC-17, 18). Allow rules are reachable only through `add_allow`, which
//! refuses protected paths, deny-listed commands and catch-all patterns, so no stored config can
//! ever switch questions off wholesale.
use super::analyze::{analyze, Analysis, Segment};
use super::messages;
use super::paths::{is_wipe_root, normalize, protected_class};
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
    /// A command line with `*` wildcards, e.g. `npm test*`.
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

    pub fn add_allow(&mut self, rule: Rule) -> Result<(), RuleError> {
        check_allow(&rule)?;
        if !self.allow.contains(&rule) {
            self.allow.push(rule);
        }
        Ok(())
    }

    /// Deny rules only ever make the policy stricter, so any non-empty one is accepted.
    pub fn add_deny(&mut self, rule: Rule) {
        if !self.deny.contains(&rule) {
            self.deny.push(rule);
        }
    }

    pub(crate) fn denied_by(&self, a: &Analysis) -> Option<&Rule> {
        self.deny.iter().find(|rule| match rule {
            Rule::Command(p) => a.segments.iter().any(|s| glob(p, &s.argv.join(" "))),
            Rule::Path(p) => a.writes.iter().any(|w| under(w, p)),
        })
    }

    /// FR-EXEC-17 "only the path or pattern the user listed": every simple command on the line needs
    /// its own rule, and one uncovered command makes the whole line ask. A command rule covers what
    /// the command runs but not where its redirects write; a folder rule covers a command only by
    /// its writes, only when it is a plain file tool, and never one that uses the network. A wrapper
    /// (`timeout 5 …`) is judged by the command it starts.
    pub(crate) fn allowed_by(&self, a: &Analysis) -> Option<&Rule> {
        if a.segments.is_empty() && a.loose_writes.is_empty() {
            return None;
        }
        let mut first = None;
        for seg in &a.segments {
            let rule = self.command_rule(seg).or_else(|| self.folder_rule(seg));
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

    fn command_rule(&self, seg: &Segment) -> Option<&Rule> {
        let line = seg.argv.join(" ");
        let rule = self
            .allow
            .iter()
            .find(|r| matches!(r, Rule::Command(p) if glob(p, &line)))?;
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
        self.allow
            .iter()
            .find(|r| matches!(r, Rule::Path(p) if under(write, p)))
    }
}

fn check_allow(rule: &Rule) -> Result<(), RuleError> {
    match rule {
        Rule::Path(p) => {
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
