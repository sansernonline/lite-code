pub(super) use super::gate::evaluate;
use super::*;

mod audit;
mod cpu_time;
mod deny_forms;
mod denylist;
mod gate;
mod origin;
mod parser;
mod paths;
mod perf;
mod trace;

mod regression;
mod row14b;
mod rules;
mod wrappers;

pub fn agent() -> Caller {
    Caller::new(
        ActorType::Agent,
        "coder",
        &[Tool::Shell, Tool::FileRead, Tool::FileWrite],
    )
    .unwrap()
}

/// What the user asked for at the start of the turn.
pub fn prompt() -> UserText {
    UserText::typed("do the task".into(), UserInput::from_ui())
}

/// A turn that read nothing from outside.
pub fn clean_turn() -> TurnTaint {
    TurnTaint::from_inputs(&prompt(), &[])
}

pub fn shell_from(caller: Caller, command: &str) -> Request {
    Request::from_caller(caller, Action::Shell(command.into()), clean_turn())
}

pub fn shell(command: &str) -> Request {
    shell_from(agent(), command)
}

pub fn file(op: FileOp) -> Request {
    Request::from_caller(agent(), Action::File(op), clean_turn())
}

pub fn decide(command: &str) -> Decision {
    evaluate(&shell(command), &PolicyConfig::default())
}

pub fn read_from(source: ExternalSource, text: &str) -> TurnTaint {
    TurnTaint::from_inputs(
        &prompt(),
        &[TurnInput::External(ExternalText::new(source, text.into()))],
    )
}

pub fn typed(command: &str) -> Request {
    Request::typed_by_user(UserText::typed(command.into(), UserInput::from_ui()))
}
