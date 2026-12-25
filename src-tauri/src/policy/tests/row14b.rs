//! Findings 22-25 of the row 14a security gate. Lines are judged only, never run.
use super::*;

fn config(allow: &[&str], deny: &[&str]) -> PolicyConfig {
    let mut config = PolicyConfig::with_caution(CautionLevel::AllowListed);
    for rule in allow {
        config.add_allow(Rule::Command((*rule).into())).unwrap();
    }
    for rule in deny {
        config.add_deny(Rule::Command((*rule).into()));
    }
    config
}

fn judged(line: &str, config: &PolicyConfig) -> Decision {
    evaluate(&shell(line).in_shell(ShellKind::Cmd), config)
}

#[test]
fn fr_exec_17_n22_a_deny_rule_ignores_case_under_cmd() {
    for rule in ["*Prod*", "npm*Prod", "npm test PROD"] {
        let config = config(&["npm test *"], &[rule]);

        for line in ["npm test Prod", "npm test prod", "NPM test PROD"] {
            assert_eq!(
                judged(line, &config).verdict,
                Verdict::Deny,
                "{rule}: {line}"
            );
        }
    }
}

#[test]
fn fr_exec_06_n23_a_deny_rule_sees_what_start_for_f_and_cmd_c_run() {
    let config = config(&[], &["echo INJ*"]);

    for line in [
        "start echo INJ",
        "start /b echo INJ",
        "start \"a title\" /min /d C:\\x echo INJ",
        "start/b echo INJ",
        "for /f %i in ('echo INJ') do @rem",
        "for /f \"tokens=1\" %i in ( 'echo INJ' ) do @rem",
        "for /f \"usebackq\" %i in (`echo INJ`) do @rem",
        "cmd /c if 1==1 echo INJ",
        "cmd /c echo INJ",
        "cmd /d /c start /b echo INJ",
    ] {
        assert_eq!(judged(line, &config).verdict, Verdict::Deny, "{line}");
    }
    for line in [
        "start /b notepad",
        "for %i in (echo INJ) do @rem",
        "cmd /c dir",
    ] {
        assert_eq!(judged(line, &config).verdict, Verdict::Ask, "{line}");
    }
}

#[test]
fn fr_exec_17_n24_a_star_after_run_never_names_an_interpreter() {
    for pattern in [
        "yarn run node *",
        "npm run python *",
        "pnpm run bash *",
        "npm run Python3.12 *",
    ] {
        let added = PolicyConfig::default().add_allow(Rule::Command(pattern.into()));
        assert!(added.is_err(), "{pattern}");
    }
}

#[test]
fn fr_exec_06_n25_a_line_of_too_many_commands_is_refused_unread() {
    let fits = vec!["echo x"; 100].join(" & ");
    let over = vec!["echo x"; 2500].join(" & ");

    assert_eq!(judged(&fits, &config(&[], &[])).verdict, Verdict::Ask);
    let refused = judged(&over, &config(&[], &[]));

    assert_eq!(refused.deny_reason, Some(DenyReason::TooManyCommands));
    assert!(refused.commands.is_empty(), "nothing was analysed");
    assert!(refused.message.unwrap().contains("แบ่ง"));
}

/// S26: every shape that makes one reading contain the next.
#[test]
fn fr_exec_06_s26_nesting_is_refused_quickly_whatever_its_shape() {
    let nested = |unit: &str, tail: &str| format!("{}{tail}", unit.repeat(400));
    let lines = [
        nested("('", " for /f echo x')"),
        nested("(`", " for /f usebackq echo x`)"),
        nested("for /f %i in ('", "echo x')"),
        nested("('cmd /c ", "for /f echo x')"),
        nested("cmd /c for /f ('", "echo x')"),
        nested("cmd /c ", "echo x"),
        nested("CMD/C", "echo x"),
    ];
    for line in lines {
        let started = std::time::Instant::now();

        let decision = judged(&line, &config(&[], &[]));

        let taken = started.elapsed().as_secs_f32();
        let shape: String = line.chars().take(30).collect();
        assert!(taken < 2.0, "{shape}: {taken}s");
        assert_eq!(
            decision.deny_reason,
            Some(DenyReason::TooManyCommands),
            "{shape}"
        );
    }
    // The time grows with depth times length, so the depth that is still read is small.
    let shells = |n: usize| format!("{}echo x", "cmd /c ".repeat(n));
    let refused = |n| judged(&shells(n), &config(&[], &[])).deny_reason;
    assert_ne!(refused(8), Some(DenyReason::TooManyCommands));
    assert_eq!(refused(9), Some(DenyReason::TooManyCommands));
    // Nesting a person writes is still read.
    let few = "for /f %i in ('echo INJ') do @cmd /c echo %i";
    let denied = config(&[], &["echo INJ*"]);
    assert_eq!(judged(few, &denied).verdict, Verdict::Deny);
}

#[test]
fn fr_exec_06_s26_a_line_longer_than_cmd_runs_is_refused_unread() {
    let line = format!("echo {}", "x".repeat(8200));

    let decision = judged(&line, &config(&[], &[]));

    assert_eq!(decision.deny_reason, Some(DenyReason::TooManyCommands));
}
