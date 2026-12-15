//! git: risk by subcommand. git writing its own `.git` is normal use; direct writes there are not
//! (protected path). Settings that make git run a program (`-c core.sshCommand=…`) are opaque.
use super::args::{cluster_has, has, positionals};
use super::expand::Field;
use super::Ctx;
use crate::policy::risk::RiskLevel::{self, *};

const READ: &[&str] = &[
    "",
    "status",
    "log",
    "diff",
    "show",
    "rev-parse",
    "describe",
    "blame",
    "grep",
    "ls-files",
    "ls-tree",
    "ls-remote",
    "cat-file",
    "shortlog",
    "version",
    "help",
    "whatchanged",
    "count-objects",
    "rev-list",
    "name-rev",
    "show-ref",
    "for-each-ref",
    "merge-base",
    "var",
    "check-ignore",
    "show-branch",
];
const LOCAL_CHANGE: &[&str] = &[
    "add",
    "commit",
    "switch",
    "merge",
    "rebase",
    "cherry-pick",
    "revert",
    "mv",
    "rm",
    "init",
    "clone",
    "fetch",
    "pull",
    "am",
    "apply",
    "notes",
    "submodule",
    "bisect",
    "sparse-checkout",
    "lfs",
    "archive",
    "bundle",
    "format-patch",
];
/// Subcommands that talk to a remote.
const SENDS: &[&str] = &["push", "send-email", "fetch", "pull", "clone", "ls-remote"];
const RUNS_PROGRAM: &[&str] = &[
    "core.sshcommand",
    "core.hookspath",
    "core.fsmonitor",
    "core.pager",
    "core.editor",
    "core.gitproxy",
    "core.askpass",
    "diff.external",
    "credential.helper",
    "sequence.editor",
    "gpg.program",
    "pager.",
    "uploadpack.packobjectshook",
    "protocol.ext.allow",
];

impl Ctx {
    pub(super) fn git(&mut self, args: &[Field]) {
        let mut i = 0;
        while let Some(a) = args.get(i) {
            match a.text.as_str() {
                "-C" | "--git-dir" | "--work-tree" | "--namespace" => i += 2,
                "-c" => {
                    if args.get(i + 1).is_some_and(|kv| runs_program(&kv.text)) {
                        self.opaque("git setting that runs a program");
                    }
                    i += 2;
                }
                t if t.starts_with("--exec-path") || t.starts_with("--config-env") => {
                    self.opaque("git setting that runs a program");
                    i += 1;
                }
                t if t.starts_with('-') => i += 1,
                _ => break,
            }
        }
        let sub = args
            .get(i)
            .map(|f| f.text.to_lowercase())
            .unwrap_or_default();
        let rest = args.get(i + 1..).unwrap_or(&[]);
        if SENDS.contains(&sub.as_str()) {
            self.egress_count += 1;
        }
        let level = self.git_level(&sub, rest);
        self.raise(level);
    }

    /// FR-VCS-04: asked every time and never allow-listable.
    fn destroys_history(&mut self, level: RiskLevel) -> RiskLevel {
        self.a.always_ask = true;
        level
    }

    fn git_level(&mut self, sub: &str, rest: &[Field]) -> RiskLevel {
        let pos = positionals(rest);
        let first = pos.first().map(|f| f.text.as_str()).unwrap_or("");
        match sub {
            s if READ.contains(&s) => ReadOnly,
            s if LOCAL_CHANGE.contains(&s) => ReversibleChange,
            "branch" if has(rest, &["-d", "-D", "--delete"]) => {
                self.destroys_history(IrreversibleChange)
            }
            "branch"
                if !pos.is_empty()
                    || has(
                        rest,
                        &[
                            "-m",
                            "-M",
                            "-c",
                            "-C",
                            "-f",
                            "--force",
                            "-u",
                            "--set-upstream-to",
                        ],
                    ) =>
            {
                ReversibleChange
            }
            "tag" if has(rest, &["-d", "--delete"]) => IrreversibleChange,
            "tag" if !pos.is_empty() && !has(rest, &["-l", "--list"]) => ReversibleChange,
            "branch" | "tag" => ReadOnly,
            "remote"
                if matches!(
                    first,
                    "add"
                        | "remove"
                        | "rm"
                        | "rename"
                        | "set-url"
                        | "prune"
                        | "set-head"
                        | "set-branches"
                ) =>
            {
                ReversibleChange
            }
            "remote" => ReadOnly,
            "stash" => match first {
                "list" | "show" => ReadOnly,
                "drop" | "clear" => IrreversibleChange,
                _ => ReversibleChange,
            },
            "config"
                if has(
                    rest,
                    &[
                        "--get",
                        "--get-all",
                        "--list",
                        "-l",
                        "--get-regexp",
                        "--show-origin",
                    ],
                ) =>
            {
                ReadOnly
            }
            "config" => {
                let setting = pos
                    .iter()
                    .map(|f| f.text.as_str())
                    .collect::<Vec<_>>()
                    .join("=");
                if runs_program(&setting) {
                    self.opaque("git setting that runs a program");
                }
                if let Some(code) = setting.split_once("=!").map(|(_, c)| c.to_string()) {
                    self.nested_text(&code);
                }
                ReversibleChange
            }
            "reset" if has(rest, &["--hard"]) => self.destroys_history(Destructive),
            "reset" if has(rest, &["--merge", "--keep"]) => Destructive,
            "reset" => ReversibleChange,
            "clean"
                if has(rest, &["--dry-run"]) || rest.iter().any(|a| cluster_has(&a.text, 'n')) =>
            {
                ReadOnly
            }
            "clean" | "filter-branch" | "filter-repo" | "prune" => Destructive,
            "push"
                if has(
                    rest,
                    &[
                        "-f",
                        "--force",
                        "--force-with-lease",
                        "--mirror",
                        "--delete",
                        "-d",
                        "--prune",
                    ],
                ) || pos
                    .iter()
                    .any(|a| a.text.starts_with('+') || a.text.starts_with(':')) =>
            {
                self.destroys_history(Destructive)
            }
            "push" | "send-email" | "gc" => IrreversibleChange,
            "checkout" | "restore"
                if has(rest, &["--", ".", "-f", "--force", "--worktree", "-W"]) =>
            {
                IrreversibleChange
            }
            "checkout" | "restore" => ReversibleChange,
            "reflog" if matches!(first, "expire" | "delete") => Destructive,
            "reflog" => ReadOnly,
            "worktree" if matches!(first, "remove" | "prune") => IrreversibleChange,
            "worktree" if first == "list" => ReadOnly,
            "worktree" => ReversibleChange,
            // Aliases and git-* extensions can run anything.
            _ => IrreversibleChange,
        }
    }
}

fn runs_program(setting: &str) -> bool {
    let lower = setting.to_lowercase();
    let (key, value) = lower.split_once('=').unwrap_or((&lower, ""));
    (key.starts_with("alias.") && value.trim_start().starts_with('!'))
        || RUNS_PROGRAM.iter().any(|k| key.starts_with(k))
}
