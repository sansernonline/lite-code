use super::denylist::HardDeny;
use super::gate::{evaluate, Action, ActorType, Caller, LayerVerdict, Request, Tool, Verdict};
use super::messages;
use super::origin::{TurnTaint, UserInput, UserText};
use super::risk::RiskLevel;
use super::rules::PolicyConfig;
use super::shell::ShellKind;
use serde::Serialize;
use std::sync::Mutex;

/// The user's live rules. The rule editor (later row) changes this same value, so the simulator always
/// previews what the gate would really do.
#[derive(Default)]
pub struct PolicyState(pub Mutex<PolicyConfig>);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParseSummary {
    pub ok: bool,
    pub commands: Vec<String>,
    pub opaque: Vec<String>,
}

/// API-SPEC 4.2.7 `command_simulate` result. `securityBoundary` and `disclaimer` are NFR-SEC-10: the
/// UI must show that reading command text is not the boundary.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulateResult {
    pub parse: ParseSummary,
    pub deterministic_risk: RiskLevel,
    pub layer_verdicts: Vec<LayerVerdict>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hard_deny_hit: Option<HardDeny>,
    pub would_ask: bool,
    pub verdict: Verdict,
    pub message: Option<String>,
    pub security_boundary: &'static str,
    pub disclaimer: &'static str,
}

/// Read-only preview for the Execution Policy page: runs nothing, asks no model, writes no audit row
/// (it decides nothing). The text is what the user typed into the simulator.
// Off the main thread: a long line takes long enough to freeze the window.
#[tauri::command(async)]
pub fn command_simulate(
    command_line: String,
    shell: ShellKind,
    policy: tauri::State<'_, PolicyState>,
) -> SimulateResult {
    let typed = UserText::typed(command_line, UserInput::from_ui());
    let config = policy.0.lock().map(|c| c.clone()).unwrap_or_default();
    preview(&typed, shell, config)
}

/// The preview over the rules as the engine would use them now.
pub(crate) fn preview(typed: &UserText, shell: ShellKind, config: PolicyConfig) -> SimulateResult {
    simulate(typed, shell, &crate::tools::usable_rules(config))
}

/// As an agent in a turn that read nothing from outside would see it.
pub(crate) fn simulate(
    typed: &UserText,
    shell: ShellKind,
    config: &PolicyConfig,
) -> SimulateResult {
    let caller =
        Caller::new(ActorType::Agent, "simulator", &[Tool::Shell]).expect("agent is not the user");
    let request = Request::from_caller(
        caller,
        Action::Shell(typed.as_str().to_string()),
        TurnTaint::from_inputs(typed, &[]),
    )
    .in_shell(shell);
    let d = evaluate(&request, config);
    SimulateResult {
        parse: ParseSummary {
            ok: !d.parse_failed,
            commands: d.commands,
            opaque: d.opaque,
        },
        deterministic_risk: d.deterministic_risk,
        layer_verdicts: d.layers,
        hard_deny_hit: d.hard_deny,
        would_ask: d.verdict == Verdict::Ask,
        verdict: d.verdict,
        message: d.message,
        security_boundary: "os_sandbox",
        disclaimer: messages::SIMULATE_DISCLAIMER,
    }
}
