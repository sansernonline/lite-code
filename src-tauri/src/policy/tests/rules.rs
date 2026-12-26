//! What a typed rule may name and what it covers (row 14a, N17 and N21). Lines are judged only.
use super::*;
use crate::policy::{ShellKind, UserInput, UserText};

fn judged(line: &str, shell: ShellKind, rule: &str) -> Verdict {
    let mut config = PolicyConfig::with_caution(CautionLevel::AllowListed);
    config.add_allow(Rule::Command(rule.into())).unwrap();
    let caller = Caller::new(ActorType::Agent, "t", &[Tool::Shell]).unwrap();
    let action = Action::Shell(line.to_string());
    let request = Request::from_caller(caller, action, TurnTaint::after(Vec::new()));
    evaluate(&request.in_shell(shell), &config).verdict
}

fn added(rule: Rule) -> Result<(), RuleError> {
    PolicyConfig::default().add_allow(rule)
}

#[test]
fn fr_exec_17_n17_a_star_is_accepted_only_after_a_listed_start() {
    for pattern in [
        "npm test *",
        "pnpm test *",
        "yarn test *",
        "NPM test *",
        "npm run build *",
        "pnpm run lint:fix *",
        "cargo test *",
        "cargo check *",
        "cargo build *",
        "cargo clippy *",
        "go test *",
        "dotnet test *",
        "git status *",
        "git add *",
        "uv run pytest",
        "npm test",
    ] {
        let rule = Rule::Command(pattern.into());
        added(rule).unwrap_or_else(|e| panic!("{pattern}: {}", e.message));
    }
    for pattern in [
        "npm test*",
        "npm *",
        "npm run *",
        "npm run -x *",
        "npm run a b *",
        "npm test * x",
        "npm * test",
        "npm TEST *",
        "cargo run *",
        "go run *",
        "dotnet run *",
        "echo *",
        "whoami *",
        "uv *",
        "uv run *",
        "pipx *",
        "podman *",
        "find . *",
        "tar *",
        "corepack *",
        "npm explore *",
        "npm init *",
        "pnpm create *",
        "git status*",
        "git log *",
        r"C:\x\npm test *",
    ] {
        assert!(added(Rule::Command(pattern.into())).is_err(), "{pattern}");
    }
    let told = added(Rule::Command("npm test*".into())).unwrap_err();
    assert!(told.message.contains("“npm test *”"), "{}", told.message);
}

#[test]
fn fr_exec_17_n17_the_star_covers_plain_words_and_whatever_follows_two_dashes() {
    for line in [
        "npm test -- quotation.spec.ts",
        "npm test a b",
        "NPM test a",
        "npm test -- --script-shell=x",
    ] {
        let verdict = judged(line, ShellKind::Cmd, "npm test *");
        assert_eq!(verdict, Verdict::Allow, "{line}");
    }
    for (line, rule) in [
        ("npm test --script-shell=x", "npm test *"),
        ("npm test a --script-shell=x -- b", "npm test *"),
        ("npm test \"--script-shell=x\"", "npm test *"),
        ("npm TEST a", "npm test *"),
        ("npm testx", "npm test *"),
        ("go test -exec x ./...", "go test *"),
        ("cargo test --config x", "cargo test *"),
        ("dotnet test /p:PreBuildEvent=x", "dotnet test *"),
        ("dotnet test @args.rsp", "dotnet test *"),
    ] {
        assert_eq!(judged(line, ShellKind::Cmd, rule), Verdict::Ask, "{line}");
    }
}

#[test]
fn fr_exec_17_n17_an_exact_rule_covers_only_its_line() {
    let cmd = |line| judged(line, ShellKind::Cmd, "echo Hello");

    assert_eq!(cmd("echo Hello"), Verdict::Allow);
    assert_eq!(cmd("ECHO Hello"), Verdict::Allow);
    assert_eq!(cmd("echo hello"), Verdict::Ask);
    assert_eq!(cmd("echo Hello there"), Verdict::Ask);
    let bash = judged("ECHO Hello", ShellKind::Bash, "echo Hello");
    assert_eq!(bash, Verdict::Ask);
}

#[test]
fn fr_exec_17_n21_a_path_rule_is_no_longer_than_a_screen_can_warn_about() {
    let path = |length: usize| Rule::Path(format!("C:\\{}", "a".repeat(length - 3)));
    let padded = Rule::Path(format!("C:\\work{}x", " ".repeat(9000)));

    assert_eq!(added(path(260)), Ok(()));
    assert_eq!(added(path(261)).map_err(|e| e.code), Err("too_long"));
    assert_eq!(added(padded).map_err(|e| e.code), Err("too_long"));
}

/// D5: the level table's examples are what core itself says of them.
#[test]
fn d5_each_example_of_the_level_table_is_rated_its_level() {
    let page = include_str!("../../../../src/ui/tools/PolicyChecks.tsx");
    let table = page.split_once("const LEVELS = [").unwrap().1;
    let table = table.split_once("];").unwrap().0;
    let rows: Vec<Vec<&str>> = table
        .lines()
        .filter(|line| line.trim_start().starts_with('['))
        .map(|line| line.split('"').skip(1).step_by(2).collect())
        .collect();
    assert_eq!(rows.len(), 4);

    for (level, row) in (1..).zip(rows) {
        let typed = UserText::typed(row[1].to_string(), UserInput::from_ui());
        let tried =
            crate::policy::command::simulate(&typed, ShellKind::Bash, &PolicyConfig::default());
        let rated = serde_json::to_value(tried.deterministic_risk).unwrap();
        let wanted = [
            "read_only",
            "reversible_change",
            "irreversible_change",
            "destructive",
        ];

        assert_eq!(rated, wanted[level - 1], "{}", row[1]);
    }
}
