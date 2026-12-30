//! The four-layer check (FR-EXEC-03, BR-EXEC-020): (1) caller capability, (2) structural analysis
//! against the deny list, protected paths and user rules, (3) Mini Brain advice that can only
//! raise, (4) approval by the highest level of 1–3. A pure function: same request and config,
//! same decision (NFR-SEC-07). The OS sandbox stays the real boundary (CON-11).
use super::analyze::{analyze_file, analyze_in, Analysis};
use super::denylist::HardDeny;
use super::messages;
use super::origin::{ExternalSource, TurnTaint, UserText};
use super::paths::ProtectedClass;
use super::risk::RiskLevel;
use super::rules::{CautionLevel, PolicyConfig};
use super::shell::{
    as_cmd_reads, as_cmd_starts, cmd_commands, is_plain_cmd_line, ShellKind, Slash,
};
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorType {
    User,
    Agent,
    Skill,
    Hook,
    Mcp,
    ExternalAgent,
    System,
}

impl ActorType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Agent => "agent",
            Self::Skill => "skill",
            Self::Hook => "hook",
            Self::Mcp => "mcp",
            Self::ExternalAgent => "external_agent",
            Self::System => "system",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    Shell,
    FileRead,
    FileWrite,
}

/// Who asks. Fields are private: the actor is set where the request enters the core, never by the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    actor: ActorType,
    id: Option<String>,
    tools: Vec<Tool>,
}

impl Caller {
    /// `None` for `ActorType::User`: a user caller comes only from [`Request::typed_by_user`],
    /// which needs text the core labelled as typed by the user (NFR-SEC-09).
    pub fn new(actor: ActorType, id: &str, tools: &[Tool]) -> Option<Self> {
        (actor != ActorType::User).then(|| Self {
            actor,
            id: Some(id.to_string()),
            tools: tools.to_vec(),
        })
    }

    pub fn actor(&self) -> ActorType {
        self.actor
    }

    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    fn user() -> Self {
        Self {
            actor: ActorType::User,
            id: None,
            tools: vec![Tool::Shell, Tool::FileRead, Tool::FileWrite],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileOp {
    Read(String),
    Write(String),
    Delete(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Shell(String),
    File(FileOp),
}

impl Action {
    fn tool(&self) -> Tool {
        match self {
            Self::Shell(_) => Tool::Shell,
            Self::File(FileOp::Read(_)) => Tool::FileRead,
            Self::File(_) => Tool::FileWrite,
        }
    }

    /// The full command, or the file operation, as the audit log records it (FR-EXEC-15).
    pub fn describe(&self) -> String {
        match self {
            Self::Shell(line) => line.clone(),
            Self::File(FileOp::Read(p)) => format!("read {p}"),
            Self::File(FileOp::Write(p)) => format!("write {p}"),
            Self::File(FileOp::Delete(p)) => format!("delete {p}"),
        }
    }
}

/// What a pre-tool hook answered (FR-HOOK). `Allow` counts like an allow rule and so can never
/// open a protected path or lift a deny (FR-EXEC-18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HookVerdict {
    Allow,
    Block,
}

#[derive(Debug, Clone)]
pub struct Request {
    action: Action,
    caller: Caller,
    turn: TurnTaint,
    shell: ShellKind,
    /// A program the code tool hands to its interpreter: longer than a typed line may be.
    is_program: bool,
    /// Layer 3: Mini Brain's advisory level, `None` when it is off. No usable answer
    /// comes as the top level.
    brain_risk: Option<RiskLevel>,
    /// Why, as a code; for the record only.
    brain_reason: Option<&'static str>,
    hook: Option<HookVerdict>,
}

impl Request {
    pub fn from_caller(caller: Caller, action: Action, turn: TurnTaint) -> Self {
        Self {
            action,
            caller,
            turn,
            shell: ShellKind::default(),
            is_program: false,
            brain_risk: None,
            brain_reason: None,
            hook: None,
        }
    }

    /// A command the user typed themselves; still checked, never escalated by origin.
    pub fn typed_by_user(command: UserText) -> Self {
        let turn = TurnTaint::from_inputs(&command, &[]);
        Self::from_caller(
            Caller::user(),
            Action::Shell(command.as_str().to_string()),
            turn,
        )
    }

    pub fn in_shell(mut self, shell: ShellKind) -> Self {
        self.shell = shell;
        self
    }

    pub fn as_program(mut self) -> Self {
        self.is_program = true;
        self
    }

    pub fn with_brain_risk(mut self, risk: RiskLevel) -> Self {
        self.brain_risk = Some(risk);
        self
    }

    pub fn with_brain_reason(mut self, reason: &'static str) -> Self {
        self.brain_reason = Some(reason);
        self
    }

    pub fn with_hook(mut self, verdict: HookVerdict) -> Self {
        self.hook = Some(verdict);
        self
    }

    pub fn action(&self) -> &Action {
        &self.action
    }

    pub fn caller(&self) -> &Caller {
        &self.caller
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Allow,
    Ask,
    Deny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DenyReason {
    CapabilityMissing,
    HardDeny,
    ProtectedPath,
    UserRule,
    HookBlocked,
    TooManyCommands,
}

/// `command_requests.decided_by` (DATA-DICTIONARY 4.6.3). `User` means the user still has to answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DecidedBy {
    Policy,
    Allowlist,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerOutcome {
    Pass,
    Deny,
    Raise,
    Ignored,
    NoAdvice,
    Allow,
    Ask,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerVerdict {
    pub layer: u8,
    pub outcome: LayerOutcome,
    pub risk: Option<RiskLevel>,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Decision {
    pub verdict: Verdict,
    pub deny_reason: Option<DenyReason>,
    pub hard_deny: Option<HardDeny>,
    pub protected: Option<ProtectedClass>,
    pub rule_id: Option<String>,
    pub deterministic_risk: RiskLevel,
    pub brain_risk: Option<RiskLevel>,
    pub brain_reason: Option<&'static str>,
    pub final_risk: RiskLevel,
    pub origin_escalated: bool,
    pub origin_sources: Vec<ExternalSource>,
    pub decided_by: DecidedBy,
    pub deciding_layer: u8,
    pub layers: Vec<LayerVerdict>,
    pub message: Option<String>,
    pub parse_failed: bool,
    pub opaque: Vec<String>,
    pub commands: Vec<String>,
    /// Asked whatever was allowed for a run: destructive, admin, protected, history, or the
    /// user's ask-always level. Outside content is judged separately by the caller.
    #[serde(skip)]
    pub must_ask: bool,
}

/// Not public outside `policy`: anything that runs a command goes through `evaluate_and_record`, so
/// no decision skips the audit log (B4).
pub(super) fn evaluate(req: &Request, config: &PolicyConfig) -> Decision {
    if !req.caller.tools.contains(&req.action.tool()) {
        let mut d = Decision::start(req);
        d.layer(
            1,
            LayerOutcome::Deny,
            None,
            "caller is not allowed this tool",
        );
        return d.deny(
            DenyReason::CapabilityMissing,
            1,
            messages::CAPABILITY_MISSING.into(),
        );
    }
    if is_overlong(req) {
        return too_many(req);
    }
    let (readings, refusals) = (readings(req), refusal_readings(req));
    if readings.iter().chain(&refusals).any(|a| a.too_deep) {
        return too_many(req);
    }
    let judged = readings
        .iter()
        .map(|a| decide(req, config, a))
        .reduce(stricter)
        .expect("every request has at least one reading");
    refusals.iter().fold(judged, |judged, a| {
        let read = decide(req, config, a);
        let is_stricter = read.verdict == Verdict::Deny || read.must_ask && !judged.must_ask;
        match judged.verdict != Verdict::Deny && is_stricter {
            true => read,
            false => judged,
        }
    })
}

/// What the parser found out about a command, for a second opinion (FR-EXEC-05). It carries no verdict, so
/// nothing can be allowed with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandFacts {
    pub risk: RiskLevel,
    pub writes: Vec<String>,
    pub uses_network: bool,
    /// How many commands the line runs, one after another or through pipes.
    pub commands: usize,
    /// Parts of the line could not be followed.
    pub is_unclear: bool,
}

/// `None` when a second opinion could change nothing: the line is refused or at the top level already.
pub fn facts_of(req: &Request, config: &PolicyConfig) -> Option<CommandFacts> {
    let decision = evaluate(req, config);
    if decision.verdict == Verdict::Deny || decision.deterministic_risk == RiskLevel::Destructive {
        return None;
    }
    let read = readings(req).into_iter().max_by_key(|a| a.risk)?;
    Some(CommandFacts {
        risk: decision.deterministic_risk,
        uses_network: read.segments.iter().any(|segment| segment.network),
        commands: read.segments.len(),
        is_unclear: read.parse_failed || !read.opaque.is_empty(),
        writes: read.writes,
    })
}

fn too_many(req: &Request) -> Decision {
    let mut d = Decision::start(req);
    d.layer(1, LayerOutcome::Pass, None, "caller may use this tool");
    let note = "too many commands on one line to read";
    d.layer(2, LayerOutcome::Deny, None, note);
    d.deny(
        DenyReason::TooManyCommands,
        2,
        messages::TOO_MANY_COMMANDS.into(),
    )
}

/// What `cmd.exe` itself takes on one line; the other shells get no more.
pub const MAX_COMMAND_CHARS: usize = 8191;
/// The code tool's 8 KiB of code with every quote escaped, and the interpreter before it.
pub const MAX_PROGRAM_CHARS: usize = 16 * 1024 + 32;

/// Each command of a `cmd` line is read several ways, so a huge or deeply nested line holds the app
/// up. Separators are counted even when quoted: simpler, and far above what a person writes.
fn is_overlong(req: &Request) -> bool {
    const MAX_SEPARATORS: usize = 200;
    /// Each `cmd /c` inside another is one more line to read.
    const MAX_SHELLS: usize = 8;
    let Action::Shell(line) = &req.action else {
        return false;
    };
    let cap = match req.is_program {
        true => MAX_PROGRAM_CHARS,
        false => MAX_COMMAND_CHARS,
    };
    if line.chars().count() > cap {
        return true;
    }
    req.shell == ShellKind::Cmd
        && (line.matches(['&', '|', '\n']).count() > MAX_SEPARATORS
            || line.to_lowercase().matches("cmd").count() > MAX_SHELLS
            || [Slash::Switch, Slash::Space]
                .into_iter()
                .any(|slash| cmd_commands(line, slash).is_none()))
}

/// How `cmd` finds each program. These may refuse a line or insist on asking; a rule's match is
/// judged on the other readings only, so `--format=x` still matches the rule typed that way.
fn refusal_readings(req: &Request) -> Vec<Analysis> {
    let Action::Shell(line) = &req.action else {
        return Vec::new();
    };
    if req.shell != ShellKind::Cmd {
        return Vec::new();
    }
    let readings: BTreeSet<String> = [Slash::Switch, Slash::Space]
        .into_iter()
        .flat_map(|slash| {
            // A line too deep to read was refused before this.
            let mut read = cmd_commands(line, slash).unwrap_or_default();
            read.push(as_cmd_starts(line, slash));
            read
        })
        .filter(|read| read != line)
        .collect();
    readings
        .iter()
        .map(|read| analyze_in(&as_cmd_reads(read), ShellKind::Cmd))
        .collect()
}

/// Every way the line can be read. Under bash an unquoted `\` is an escape, but the same text run
/// by PowerShell or cmd keeps it as a path separator; both are checked and the stricter wins.
fn readings(req: &Request) -> Vec<Analysis> {
    match &req.action {
        Action::File(op) => vec![analyze_file(op)],
        Action::Shell(line) if req.shell == ShellKind::Bash && line.contains('\\') => {
            vec![
                analyze_in(line, ShellKind::Bash),
                analyze_in(line, ShellKind::Pwsh),
            ]
        }
        Action::Shell(line) if req.shell == ShellKind::Cmd => {
            let mut readings = vec![analyze_in(line, ShellKind::Cmd)];
            let as_cmd = as_cmd_reads(line);
            if as_cmd != *line {
                readings.push(analyze_in(&as_cmd, ShellKind::Cmd));
            }
            readings
        }
        Action::Shell(line) => vec![analyze_in(line, req.shell)],
    }
}

fn stricter(a: Decision, b: Decision) -> Decision {
    let rank = |d: &Decision| {
        let verdict = match d.verdict {
            Verdict::Allow => 0,
            Verdict::Ask => 1,
            Verdict::Deny => 2,
        };
        (verdict, d.final_risk, d.deterministic_risk)
    };
    if rank(&b) > rank(&a) {
        b
    } else {
        a
    }
}

fn decide(req: &Request, config: &PolicyConfig, a: &Analysis) -> Decision {
    let mut d = Decision::start(req);
    d.layer(1, LayerOutcome::Pass, None, "caller may use this tool");
    d.apply_analysis(a);
    if let Some((reason, message)) = layer2_deny(&mut d, req, a, config) {
        d.layer(
            2,
            LayerOutcome::Deny,
            Some(d.deterministic_risk),
            "structural analysis denied it",
        );
        return d.deny(reason, 2, message);
    }
    d.layer(2, LayerOutcome::Pass, Some(a.risk), "structural risk");

    d.final_risk = a.risk;
    match req.brain_risk {
        Some(b) if b > a.risk => {
            d.final_risk = b;
            d.layer(
                3,
                LayerOutcome::Raise,
                Some(b),
                "Mini Brain raised the level",
            );
        }
        Some(b) => d.layer(
            3,
            LayerOutcome::Ignored,
            Some(b),
            "Mini Brain may raise, never lower",
        ),
        None => d.layer(3, LayerOutcome::NoAdvice, None, "no Mini Brain advice"),
    }
    if req.turn.is_tainted() {
        d.final_risk = d.final_risk.escalated();
        d.origin_escalated = true;
    }

    if req.hook == Some(HookVerdict::Block) {
        d.layer(
            4,
            LayerOutcome::Deny,
            Some(d.final_risk),
            "a hook blocked it",
        );
        return d.deny(DenyReason::HookBlocked, 4, messages::HOOK_BLOCKED.into());
    }
    let judged = a.risk.max(req.brain_risk.unwrap_or(a.risk));
    // A raise holds the command for the user, whatever they allowed before (FR-BRAIN-17).
    let is_held = judged > a.risk;
    d.must_ask = config.caution == CautionLevel::AskAlways || is_held || always_asks(a, judged);
    let (verdict, by, note) = approval(config, a, req, d.final_risk);
    d.verdict = verdict;
    d.decided_by = by;
    d.deciding_layer = if by == DecidedBy::Allowlist || verdict == Verdict::Ask {
        4
    } else {
        2
    };
    let outcome = if verdict == Verdict::Allow {
        LayerOutcome::Allow
    } else {
        LayerOutcome::Ask
    };
    d.layer(4, outcome, Some(d.final_risk), note);
    d.message = a.parse_failed.then(|| messages::UNPARSEABLE.to_string());
    d
}

fn layer2_deny(
    d: &mut Decision,
    req: &Request,
    a: &Analysis,
    config: &PolicyConfig,
) -> Option<(DenyReason, String)> {
    if let Some((category, _)) = a.hard_deny {
        return Some(hard(d, category));
    }
    // As typed, or where a link would carry it.
    let typed = a
        .protected_write
        .as_ref()
        .map(|(class, path)| (*class, path));
    if let Some((class, path)) = typed.or_else(|| config.carried_into_protected(&a.writes)) {
        // FR-EXEC-19: agents and skills never edit Lite Code's own security settings, by any tool.
        if class == ProtectedClass::LiteCodeConfig && req.caller.actor != ActorType::User {
            return Some(hard(d, HardDeny::SecurityConfig));
        }
        d.protected = Some(class);
        d.rule_id = Some(format!("protected.{}", serde_json_name(&class)));
        return Some((DenyReason::ProtectedPath, messages::protected_write(path)));
    }
    let rule = config.denied_by(a, req.shell)?;
    let pattern = match rule {
        super::rules::Rule::Path(p) | super::rules::Rule::Command(p) => p.clone(),
    };
    d.rule_id = Some(format!("user_deny.{pattern}"));
    Some((DenyReason::UserRule, messages::user_denied(&pattern)))
}

fn hard(d: &mut Decision, category: HardDeny) -> (DenyReason, String) {
    d.hard_deny = Some(category);
    d.rule_id = Some(category.rule_id().into());
    d.deterministic_risk = RiskLevel::Destructive;
    (DenyReason::HardDeny, messages::hard_deny(category.label()))
}

fn serde_json_name(class: &ProtectedClass) -> &'static str {
    match class {
        ProtectedClass::Vcs => "vcs",
        ProtectedClass::LiteCodeConfig => "lite_code_config",
        ProtectedClass::ShellConfig => "shell_config",
        ProtectedClass::PackageManagerConfig => "package_manager_config",
        ProtectedClass::KeyOrCert => "key_or_cert",
    }
}

/// Asked whatever the user allowed: destructive, admin, protected read or git history.
fn always_asks(a: &Analysis, level: RiskLevel) -> bool {
    level == RiskLevel::Destructive || a.elevated || a.protected_read.is_some() || a.always_ask
}

/// Layer 4 (FR-EXEC-17, BR-EXEC-130). Destructive, outside-content, admin, protected-read and
/// history-destroying (FR-VCS-04) requests always ask, and so does one Mini Brain raised. Only file reads skip the question by default; every command run and file
/// write asks unless an allow rule or hook matches in the AllowListed level. The SRS wins over
/// FSD EXEC-010-A6, which would let read-only commands run unasked.
fn approval(
    config: &PolicyConfig,
    a: &Analysis,
    req: &Request,
    level: RiskLevel,
) -> (Verdict, DecidedBy, &'static str) {
    let ask = (Verdict::Ask, DecidedBy::User, "the user decides");
    if req.turn.is_tainted() || always_asks(a, level) {
        return (
            Verdict::Ask,
            DecidedBy::User,
            "always asked: destructive, outside content, admin, protected path or git history",
        );
    }
    if req.brain_risk.is_some_and(|advised| advised > a.risk) {
        return (Verdict::Ask, DecidedBy::User, "Mini Brain raised the level");
    }
    match config.caution {
        CautionLevel::AskAlways => ask,
        _ if level == RiskLevel::ReadOnly && req.action.tool() == Tool::FileRead => (
            Verdict::Allow,
            DecidedBy::Policy,
            "file reads run without asking",
        ),
        CautionLevel::AllowListed
            if may_skip_by_rule(req) && config.allowed_by(a, req.shell).is_some()
                || req.hook == Some(HookVerdict::Allow) =>
        {
            (
                Verdict::Allow,
                DecidedBy::Allowlist,
                "matches the user's allow list",
            )
        }
        _ => ask,
    }
}

fn may_skip_by_rule(req: &Request) -> bool {
    match &req.action {
        Action::Shell(line) if req.shell == ShellKind::Cmd => is_plain_cmd_line(line),
        _ => true,
    }
}

impl Decision {
    fn start(req: &Request) -> Self {
        Self {
            verdict: Verdict::Ask,
            deny_reason: None,
            hard_deny: None,
            protected: None,
            rule_id: None,
            deterministic_risk: RiskLevel::ReadOnly,
            brain_risk: req.brain_risk,
            brain_reason: req.brain_reason,
            final_risk: RiskLevel::ReadOnly,
            origin_escalated: false,
            origin_sources: req.turn.sources().to_vec(),
            decided_by: DecidedBy::User,
            deciding_layer: 0,
            layers: Vec::new(),
            message: None,
            parse_failed: false,
            opaque: Vec::new(),
            commands: Vec::new(),
            must_ask: false,
        }
    }

    fn apply_analysis(&mut self, a: &Analysis) {
        self.deterministic_risk = a.risk;
        self.parse_failed = a.parse_failed;
        self.opaque = a.opaque.clone();
        self.commands = a.segments.iter().map(|s| s.argv.join(" ")).collect();
    }

    fn layer(&mut self, layer: u8, outcome: LayerOutcome, risk: Option<RiskLevel>, note: &str) {
        self.layers.push(LayerVerdict {
            layer,
            outcome,
            risk,
            note: note.to_string(),
        });
    }

    fn deny(mut self, reason: DenyReason, layer: u8, message: String) -> Self {
        for skipped in layer + 1..=4 {
            self.layer(skipped, LayerOutcome::Skipped, None, "not reached");
        }
        self.verdict = Verdict::Deny;
        self.deny_reason = Some(reason);
        self.decided_by = DecidedBy::Policy;
        self.deciding_layer = layer;
        self.final_risk = self.final_risk.max(self.deterministic_risk);
        self.message = Some(message);
        self
    }
}
