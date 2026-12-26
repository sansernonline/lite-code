//! Layer 2 structural analysis (FR-EXEC-03, 04, 07): walks the parsed command, follows wrappers,
//! nested shells, substitutions and pipes, and reports the highest risk plus any deny-list or
//! protected-path hit. Deterministic: ordered collections only, no clocks, no randomness.
//!
//! Where a command is classified: `command.rs` wrappers, shells, interpreters, `find`, `xargs`,
//! `ssh`, `cd` · `vcs.rs` git · `tools.rs` file, network, package and cloud tools plus the shared
//! lists (`DELETERS`, PowerShell read cmdlets) · `system.rs` boot, services, firewall, registry,
//! PowerShell text · `expand.rs` variables, substitutions and decoders.
mod args;
mod command;
mod expand;
mod system;
mod tools;
mod vcs;

use super::denylist::HardDeny;
use super::gate::FileOp;
use super::paths::{
    is_absolute, is_block_device, is_boot_critical, is_wipe_root, normalize, protected_class,
    ProtectedClass,
};
use super::risk::RiskLevel;
use super::shell::{
    self, ParseError, Part, Pipeline, RedirOp, Redirect, Script, ShellKind, Simple, Stage, Word,
};
use expand::{default_env, expand, Env, Field, SubstInfo, VarVal};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Analysis {
    pub risk: RiskLevel,
    pub hard_deny: Option<(HardDeny, String)>,
    pub protected_write: Option<(ProtectedClass, String)>,
    pub protected_read: Option<(ProtectedClass, String)>,
    pub parse_failed: bool,
    /// Why parts of the command could not be followed (forces a question at the top level).
    pub opaque: Vec<String>,
    /// Every simple command, in order, including those inside wrappers and nested shells.
    pub segments: Vec<Segment>,
    pub writes: Vec<String>,
    /// Writes no command made: file tools and redirects on a whole `( … )` group.
    pub loose_writes: Vec<String>,
    pub elevated: bool,
    pub homoglyph: bool,
    /// FR-VCS-04: history-destroying git (force push, hard reset, branch delete) — asked every time.
    pub always_ask: bool,
    /// Wrappers deeper than [`MAX_WRAPPERS`] or text longer than [`MAX_READ`] or
    /// [`MAX_PATHS`]: the rest of the line was not read.
    pub too_deep: bool,
}

/// Commands inside one another (`sudo env nice …`). Each level reads the rest of the line again.
const MAX_WRAPPERS: usize = 16;

/// Text all words of a line may become together, variables filled in: four times the longest
/// program a tool sends.
const MAX_READ: usize = 64 * 1024;
/// What one word costs on top of its letters, so that many short ones are too many as well.
const WORD_COST: usize = 8;

/// Text of all paths of a line together: the folder of a `cd` goes in front of every one of them,
/// and each wrapper keeps its own copy of what is written.
const MAX_PATHS: usize = 4 * 1024 * 1024;

/// Longest folder a `cd` is followed into; the same as `PATH_MAX`.
const MAX_CWD: usize = 4096;

/// One simple command with what it writes (its own redirects included) and whether it uses the network.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Segment {
    pub argv: Vec<String>,
    /// Everything this command writes, including commands it wraps.
    pub writes: Vec<String>,
    /// Targets of its own `>`/`>>` redirects.
    pub redirects: Vec<String>,
    pub network: bool,
    /// Only reads, writes, moves or deletes files: the kind of command a folder rule can cover.
    pub file_tool: bool,
    /// Only starts the command after it (`timeout`, `env`, `nohup` …), which is judged on its own.
    pub wrapper: bool,
}

impl Default for Analysis {
    fn default() -> Self {
        Self {
            risk: RiskLevel::ReadOnly,
            hard_deny: None,
            protected_write: None,
            protected_read: None,
            parse_failed: false,
            opaque: Vec::new(),
            segments: Vec::new(),
            writes: Vec::new(),
            loose_writes: Vec::new(),
            elevated: false,
            homoglyph: false,
            always_ask: false,
            too_deep: false,
        }
    }
}

pub fn analyze(command: &str) -> Analysis {
    analyze_in(command, ShellKind::Bash)
}

pub fn analyze_in(command: &str, shell: ShellKind) -> Analysis {
    let mut ctx = Ctx::new(0, shell);
    ctx.text(command);
    ctx.a
}

/// File tools take the same path checks as shell redirects and `rm` (FR-EXEC-19 "by any tool").
pub fn analyze_file(op: &FileOp) -> Analysis {
    let mut ctx = Ctx::new(0, ShellKind::Bash);
    match op {
        FileOp::Read(path) => ctx.read(&Field::lit(path)),
        FileOp::Write(path) => {
            ctx.raise(RiskLevel::ReversibleChange);
            ctx.write(&Field::lit(path));
        }
        FileOp::Delete(path) => {
            ctx.raise(RiskLevel::IrreversibleChange);
            if is_wipe_root(path) {
                ctx.deny(HardDeny::FsWipe, path);
            }
            ctx.write(&Field::lit(path));
        }
    }
    ctx.a
}

#[derive(Debug, Clone, Default)]
struct Stdin {
    piped: bool,
    network: bool,
    text: Option<String>,
    /// An earlier stage named a whole-system path (`find / | xargs rm`).
    wipe_root: bool,
}

#[derive(Default)]
struct StageOut {
    network: bool,
    output: Option<String>,
    wipe_root: bool,
}

struct Ctx {
    a: Analysis,
    env: Env,
    depth: usize,
    downloaded: BTreeSet<String>,
    /// Network tools seen so far; a stage or substitution that raised it is a download source.
    net_count: usize,
    /// Commands that send to another machine without being a download source (`git push`, `npm publish`).
    egress_count: usize,
    shell: ShellKind,
    /// Segments being analysed, innermost last; a write counts for all of them.
    open: Vec<usize>,
    /// Commands already open around the text this context reads.
    wrappers: usize,
    /// Text read so far, see [`MAX_READ`].
    text_read: usize,
    /// Path text built so far, see [`MAX_PATHS`].
    paths: usize,
    /// Working directory relative to the start, `None` once a `cd` cannot be followed.
    cwd: Option<String>,
}

impl Ctx {
    fn new(depth: usize, shell: ShellKind) -> Self {
        Self {
            a: Analysis::default(),
            env: default_env(),
            depth,
            downloaded: BTreeSet::new(),
            net_count: 0,
            egress_count: 0,
            shell,
            open: Vec::new(),
            wrappers: 0,
            text_read: 0,
            paths: 0,
            cwd: Some(".".into()),
        }
    }

    /// Marks the segment being analysed.
    fn mark(&mut self, set: impl FnOnce(&mut Segment)) {
        if let Some(&i) = self.open.last() {
            set(&mut self.a.segments[i]);
        }
    }

    fn sends(&self) -> usize {
        self.net_count + self.egress_count
    }

    /// A relative path as seen from the start of the line, after any `cd` before it.
    fn resolve(&mut self, f: &Field) -> Field {
        let folder = self.cwd.as_ref().map_or(0, String::len);
        self.count_paths(folder + f.text.len());
        if self.a.too_deep {
            return Field {
                dynamic: true,
                ..Field::default()
            };
        }
        if f.dynamic || f.text.is_empty() || is_absolute(&f.text) {
            return f.clone();
        }
        match self.cwd.as_deref() {
            Some(".") => f.clone(),
            Some(dir) => Field {
                text: format!("{dir}/{}", f.text),
                ..f.clone()
            },
            None => Field {
                dynamic: true,
                ..f.clone()
            },
        }
    }

    fn count_paths(&mut self, bytes: usize) {
        self.paths += bytes;
        self.a.too_deep |= self.paths > MAX_PATHS;
    }

    fn is_wipe_target(&mut self, f: &Field) -> bool {
        let f = self.resolve(f);
        !f.dynamic && is_wipe_root(&f.text)
    }

    /// `cd DIR`, `pushd DIR`, `Set-Location DIR`.
    pub(super) fn change_dir(&mut self, target: Option<&Field>) {
        let Some(t) = target else {
            self.cwd = Some("~".into());
            return;
        };
        self.read(t);
        let next = self.resolve(t);
        self.cwd = (!next.dynamic && next.text != "-")
            .then(|| normalize(&next.text))
            .filter(|dir| dir.len() <= MAX_CWD);
    }

    /// Runs `f` in a child scope (subshell, nested code). A `cd` inside that changed the directory
    /// leaves it unknown afterwards: `eval` and `{ … }` keep it, `( … )` does not.
    fn scoped(&mut self, f: impl FnOnce(&mut Self)) {
        let before = self.cwd.clone();
        f(self);
        if self.cwd != before {
            self.cwd = None;
        }
    }

    fn raise(&mut self, level: RiskLevel) {
        self.a.risk = self.a.risk.max(level);
    }

    fn deny(&mut self, category: HardDeny, evidence: &str) {
        self.raise(RiskLevel::Destructive);
        if self.a.hard_deny.is_none() {
            self.a.hard_deny = Some((category, evidence.to_string()));
        }
    }

    fn opaque(&mut self, reason: &str) {
        self.raise(RiskLevel::Destructive);
        if !self.a.opaque.iter().any(|r| r == reason) {
            self.a.opaque.push(reason.to_string());
        }
    }

    fn write(&mut self, target: &Field) {
        let target = &self.resolve(target);
        if target.dynamic {
            self.raise(RiskLevel::IrreversibleChange);
        }
        let text = &target.text;
        if is_block_device(text) {
            self.deny(HardDeny::BlockDevice, text);
        } else if is_boot_critical(text) {
            self.deny(HardDeny::BootConfig, text);
        }
        if let Some(class) = protected_class(text) {
            self.a.protected_write.get_or_insert((class, text.clone()));
        }
        if text.is_empty() {
            return;
        }
        self.count_paths(text.len() * self.open.len());
        if self.a.too_deep {
            return;
        }
        self.a.writes.push(text.clone());
        for &i in &self.open {
            self.a.segments[i].writes.push(text.clone());
        }
        if self.open.is_empty() {
            self.a.loose_writes.push(text.clone());
        }
    }

    fn read(&mut self, target: &Field) {
        let target = &self.resolve(target);
        if let Some(class) = protected_class(&target.text) {
            self.a
                .protected_read
                .get_or_insert((class, target.text.clone()));
        }
    }

    /// Parse and analyse code found inside the command (`bash -c`, `eval`, decoded payloads).
    fn text(&mut self, code: &str) {
        if self.a.too_deep {
            return;
        }
        match shell::parse_at(code, self.depth, self.shell) {
            Ok(script) => self.script(&script),
            Err(error) => {
                self.a.too_deep |= error == ParseError::TooDeep;
                self.a.parse_failed |= self.depth == 0;
                self.opaque("unparseable code");
            }
        }
    }

    fn nested_text(&mut self, code: &str) {
        let saved = self.env.clone();
        self.depth += 1;
        self.scoped(|ctx| ctx.text(code));
        self.depth -= 1;
        self.env = saved;
    }

    fn script(&mut self, script: &Script) {
        for pipeline in &script.pipelines {
            self.pipeline(pipeline);
        }
    }

    fn pipeline(&mut self, pipeline: &Pipeline) {
        let mut stdin = Stdin::default();
        for stage in &pipeline.stages {
            let out = self.stage(stage, &stdin);
            stdin = Stdin {
                piped: true,
                network: stdin.network || out.network,
                text: out.output,
                wipe_root: stdin.wipe_root || out.wipe_root,
            };
        }
    }

    fn stage(&mut self, stage: &Stage, stdin: &Stdin) -> StageOut {
        match stage {
            Stage::Simple(sc) => self.simple(sc, stdin),
            Stage::Group(script, redirects) => {
                let before = self.net_count;
                self.scoped(|ctx| ctx.script(script));
                self.redirects(redirects);
                StageOut {
                    network: self.net_count > before,
                    ..StageOut::default()
                }
            }
            Stage::Loop { var, items } => {
                let value = match items.as_deref() {
                    Some([single]) => self.single_value(single),
                    _ => VarVal::Many,
                };
                self.env.insert(var.clone(), value);
                StageOut::default()
            }
            Stage::FuncDef(_) => {
                self.opaque("function definition");
                StageOut::default()
            }
            Stage::Opaque(reason) => {
                self.opaque(reason);
                StageOut::default()
            }
            // Only bash counts in `((…))`; elsewhere the brackets are groups round a command.
            Stage::Arith(text) if self.shell != ShellKind::Bash => {
                let before = self.net_count;
                self.nested_text(&format!("({text})"));
                StageOut {
                    network: self.net_count > before,
                    ..StageOut::default()
                }
            }
            Stage::Arith(text) => {
                if text.contains("$(") || text.contains('`') {
                    self.opaque("arithmetic with substitution");
                }
                StageOut::default()
            }
        }
    }

    fn single_value(&mut self, word: &Word) -> VarVal {
        match self.expand(word).as_slice() {
            [f] if !f.dynamic && !f.glob => VarVal::Known(f.text.clone()),
            _ => VarVal::Many,
        }
    }

    /// Once a line is refused for its size, no more of it is filled in.
    fn expand(&mut self, word: &Word) -> Vec<Field> {
        let unread = Field {
            dynamic: true,
            ..Field::default()
        };
        if self.a.too_deep {
            return vec![unread];
        }
        let env = self.env.clone();
        let fields = expand(word, &env, &mut |script| self.substitution(script));
        self.text_read += fields
            .iter()
            .map(|f| f.text.len() + WORD_COST)
            .sum::<usize>();
        if self.text_read > MAX_READ || fields.iter().any(|f| f.too_long) {
            self.a.too_deep = true;
            return vec![unread];
        }
        fields
    }

    /// A substitution runs, so it is analysed in full; its output is used only if static.
    fn substitution(&mut self, script: &Script) -> SubstInfo {
        let before = self.net_count;
        self.depth += 1;
        self.scoped(|ctx| ctx.script(script));
        self.depth -= 1;
        SubstInfo {
            output: expand::static_output(script, &self.env),
            network: self.net_count > before,
        }
    }

    fn simple(&mut self, sc: &Simple, upstream: &Stdin) -> StageOut {
        let saved = (!sc.words.is_empty()).then(|| self.env.clone());
        for (name, value) in &sc.assigns {
            let value = self.single_value(value);
            self.env.insert(name.clone(), value);
        }
        let argv: Vec<Field> = sc.words.iter().flat_map(|w| self.expand(w)).collect();
        let mut stdin = upstream.clone();
        if let Some(text) = expand::here_input(sc, &self.env) {
            stdin = Stdin {
                piped: true,
                text: Some(text),
                ..Stdin::default()
            };
        }
        let redirect_net = self.here_network(sc);
        stdin.network |= redirect_net;
        let before = self.net_count;
        if let Some(input) = self.input_file(&sc.redirects) {
            stdin.piped = true;
            stdin.text = None;
            stdin.network |= self.downloaded.contains(&normalize(&input));
        }
        let segment = self.a.segments.len();
        if !argv.is_empty() {
            self.command(&argv, &stdin);
        }
        self.own_redirects(segment, &sc.redirects);
        let network = self.net_count > before;
        if network {
            self.record_downloads(&sc.redirects);
        }
        let output = expand::stage_output(&argv, stdin.text.as_deref())
            .filter(|_| argv.iter().all(|f| !f.dynamic));
        if let Some(env) = saved {
            self.env = env;
        }
        let wipe_root = argv.iter().skip(1).any(|f| is_wipe_root(&f.text));
        StageOut {
            network,
            output,
            wipe_root,
        }
    }

    /// A command's redirects are its own writes: an allow rule for the command does not cover them.
    fn own_redirects(&mut self, segment: usize, redirects: &[Redirect]) {
        let owned = self.a.segments.len() > segment;
        if owned {
            self.open.push(segment);
        }
        let start = self.a.writes.len();
        self.redirects(redirects);
        if owned {
            self.open.pop();
            let targets = self.a.writes[start..].to_vec();
            self.a.segments[segment].redirects.extend(targets);
        }
    }

    fn here_network(&mut self, sc: &Simple) -> bool {
        let mut net = false;
        for r in &sc.redirects {
            let body = match r.op {
                RedirOp::HereDoc => r.body.as_ref(),
                RedirOp::HereString => Some(&r.target),
                _ => None,
            };
            if let Some(body) = body {
                net |= self.expand(body).iter().any(|f| f.net);
            }
        }
        net
    }

    fn input_file(&mut self, redirects: &[Redirect]) -> Option<String> {
        let r = redirects.iter().rev().find(|r| r.op == RedirOp::In)?;
        let fields = self.expand(&r.target);
        fields.first().map(|f| f.text.clone())
    }

    fn redirects(&mut self, redirects: &[Redirect]) {
        for r in redirects {
            match r.op {
                RedirOp::Out | RedirOp::Append | RedirOp::OutErr | RedirOp::ReadWrite => {
                    if is_powershell_null(&r.target) {
                        continue;
                    }
                    for target in self.expand(&r.target) {
                        if !is_harmless_device(&target.text) {
                            self.raise(RiskLevel::ReversibleChange);
                            self.write(&target);
                        }
                    }
                }
                RedirOp::In => {
                    for target in self.expand(&r.target) {
                        self.read(&target);
                    }
                }
                RedirOp::Dup | RedirOp::HereDoc | RedirOp::HereString => {}
            }
        }
    }

    fn record_downloads(&mut self, redirects: &[Redirect]) {
        for r in redirects {
            if matches!(r.op, RedirOp::Out | RedirOp::Append | RedirOp::OutErr) {
                for target in self.expand(&r.target) {
                    self.downloaded.insert(normalize(&target.text));
                }
            }
        }
    }
}

/// `> $null` discards output in PowerShell; in bash it is an "ambiguous redirect" error, so no write.
fn is_powershell_null(target: &Word) -> bool {
    matches!(target.parts.as_slice(), [Part::Var { name, quoted: false, modified: false, .. }] if name.eq_ignore_ascii_case("null"))
}

fn is_harmless_device(path: &str) -> bool {
    matches!(
        path,
        "/dev/null" | "/dev/stdout" | "/dev/stderr" | "/dev/tty" | "nul" | "NUL"
    ) || path.starts_with("/dev/fd/")
}
