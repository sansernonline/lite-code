//! FR-SBX-06 for git: a repository's own `.git/config` can name programs git runs by itself
//! (`core.fsmonitor` on every `status`, filter drivers on every read of a file with `filter=`,
//! `gpg.program` on a signed commit, `core.sshCommand` on a fetch), and a cloned or vendored
//! repository's config is written by someone else (Beltdown pattern). Every git command Lite Code
//! starts gets these settings switched off on its command line, which outranks every config file.
//! A nested repository reached through a gitlink in the index has its own config, so git never
//! looks inside one; diffs never run an external program; the inherited environment cannot point
//! git at another repository, config, object store or program folder.
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Set on every git Lite Code starts: no system-wide attributes file, no replace refs.
pub const GIT_ENV: [(&str, &str); 2] =
    [("GIT_ATTR_NOSYSTEM", "1"), ("GIT_NO_REPLACE_OBJECTS", "1")];

/// Removed from every git Lite Code starts. `GIT_CONFIG_KEY_<n>` count only with `GIT_CONFIG_COUNT`.
/// The program variables outrank the `-c` settings in `OFF` (`GIT_EDITOR` beats `core.editor`).
pub const GIT_ENV_REMOVED: [&str; 22] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CONFIG",
    "GIT_CONFIG_PARAMETERS",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
    "GIT_EXEC_PATH",
    "GIT_SSH",
    "GIT_SSH_COMMAND",
    "GIT_ASKPASS",
    "SSH_ASKPASS",
    "GIT_EDITOR",
    "GIT_SEQUENCE_EDITOR",
    "GIT_PROXY_COMMAND",
    "GIT_TEMPLATE_DIR",
    "GIT_EXTERNAL_DIFF",
    "GIT_PAGER",
    "PAGER",
];

/// The environment every git Lite Code starts needs, backends included.
pub fn harden_git_env(cmd: &mut Command) -> &mut Command {
    GIT_ENV_REMOVED.iter().for_each(|name| {
        cmd.env_remove(name);
    });
    cmd.envs(GIT_ENV.iter().copied())
}

#[cfg(windows)]
const NULL_FILE: &str = "NUL";
#[cfg(not(windows))]
const NULL_FILE: &str = "/dev/null";

/// Fixed settings that start a program or let git use a repository it only found (G2, G4, G5).
/// `:` is git's own "no editor"; `ssh` is what git runs when nothing is set. git keeps the first
/// `core.gitProxy` it reads and reads `-c` last, so no setting can undo a planted one: the `git://`
/// transport that runs it is refused instead.
const OFF: [&str; 22] = [
    "core.fsmonitor=false",
    "safe.bareRepository=explicit",
    "core.sshCommand=ssh",
    "core.editor=:",
    "sequence.editor=:",
    "core.askPass=",
    "core.alternateRefsCommand=",
    "credential.helper=",
    "gpg.program=",
    "gpg.openpgp.program=",
    "gpg.x509.program=",
    "gpg.ssh.program=",
    "gpg.ssh.defaultKeyCommand=",
    "commit.gpgSign=false",
    "tag.gpgSign=false",
    "protocol.ext.allow=never",
    "protocol.file.allow=never",
    "protocol.git.allow=never",
    "uploadpack.packObjectsHook=",
    "diff.ignoreSubmodules=all",
    "submodule.recurse=false",
    "status.submoduleSummary=false",
];

/// Put right after these subcommands, where the caller's own arguments cannot come first.
const DIFF_SWITCHES: [&str; 3] = ["--no-ext-diff", "--no-textconv", "--ignore-submodules=all"];
const DIFF_COMMANDS: [&str; 3] = ["diff", "log", "show"];

/// Settings with a name of the user's choosing (`merge.<driver>.driver`, `alias.<name>`), found in
/// the config and set empty one by one.
const NAMED_RUNNABLE: &str = r"^(alias\..+|(filter|merge|diff|credential|remote|submodule)\..+\.(clean|smudge|process|driver|command|textconv|helper|uploadpack|receivepack|update))$";

/// The full argv for `git <args>` in `repo` with the repository's runnable settings off. `args`
/// must start with the subcommand: an option before it (`-c`, `--exec-path`) could undo them.
/// Reading the config to find the named settings runs nothing.
/// Rows 6a–6c: `argv[0]` stays `git` here; the backend replaces it with git's absolute path found
/// outside every write root, so a planted `git.exe` in the working folder is never the one run.
pub fn git_without_project_config(repo: &Path, args: &[&str]) -> io::Result<Vec<String>> {
    if args.first().is_some_and(|a| a.starts_with('-')) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut argv = ["git", "--no-pager", "--no-replace-objects"]
        .map(String::from)
        .to_vec();
    let mut set = |setting: String| argv.extend(["-c".to_string(), setting]);
    OFF.iter().for_each(|s| set(s.to_string()));
    set(format!("core.hooksPath={}", no_hooks_dir()?.display()));
    set(format!("core.attributesFile={NULL_FILE}"));
    for key in named_runnable_keys(repo)? {
        if let Some((filter, _)) = key.strip_prefix("filter.").and_then(|k| k.rsplit_once('.')) {
            set(format!("filter.{filter}.required=false"));
        }
        set(format!("{key}="));
    }
    if let Some((sub, rest)) = args.split_first() {
        let switches = subcommand_switches(sub).iter();
        argv.extend(
            std::iter::once(sub)
                .chain(switches)
                .chain(rest)
                .map(|a| a.to_string()),
        );
    }
    Ok(argv)
}

fn subcommand_switches(subcommand: &str) -> &'static [&'static str] {
    match subcommand {
        "status" => &DIFF_SWITCHES[2..],
        sub if DIFF_COMMANDS.contains(&sub) => &DIFF_SWITCHES,
        _ => &[],
    }
}

/// G7: `NUL` reads as a folder name inside the repository, and a shared empty folder can be filled
/// between a check and git's start. A path under Lite Code's own program file can never be a
/// folder, so git finds no hook there and there is nothing to check.
fn no_hooks_dir() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.join("no-hooks"))
}

/// `git <args>` in `repo` that only reads: no config program runs for `config` or `rev-parse`.
fn git_read(repo: &Path, args: &[&str]) -> io::Result<std::process::Output> {
    #[cfg(test)]
    GIT_SPAWNS.with(|n| n.set(n.get() + 1));
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(repo)
        .args(["-c", "safe.bareRepository=explicit"])
        .args(args);
    harden_git_env(&mut cmd).output()
}

#[cfg(test)]
thread_local! {
    static GIT_SPAWNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many times this thread started git to read config (tests run one per thread).
#[cfg(test)]
pub fn git_spawns() -> usize {
    GIT_SPAWNS.with(std::cell::Cell::get)
}

/// G6: the effective `core.hooksPath` from every config scope, includes followed.
pub(super) fn hooks_setting(repo: &Path) -> Option<String> {
    let out = git_read(repo, &["config", "--type=path", "--get", "core.hooksPath"]).ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string()).filter(|v| !v.is_empty())
}

/// The top folder of the work tree `repo` is in, where git runs hooks from.
pub(super) fn work_tree_top(repo: &Path) -> Option<PathBuf> {
    let out = git_read(repo, &["rev-parse", "--show-toplevel"]).ok()?;
    let top = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!top.is_empty()).then(|| PathBuf::from(top))
}

fn named_runnable_keys(repo: &Path) -> io::Result<Vec<String>> {
    let out = git_read(
        repo,
        &[
            "config",
            "--name-only",
            "-z",
            "--get-regexp",
            NAMED_RUNNABLE,
        ],
    )?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut keys: Vec<String> = text
        .split('\0')
        .filter(|k| !k.is_empty())
        .map(str::to_string)
        .collect();
    // `-c` splits at the first `=`, so such a setting could not be switched off: refuse to run git.
    if keys.iter().any(|k| k.contains('=')) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    keys.sort();
    keys.dedup();
    Ok(keys)
}
