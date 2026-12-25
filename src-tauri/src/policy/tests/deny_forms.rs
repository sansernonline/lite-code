//! Every permanent-deny sample rewritten in other shell spellings (TC-EXEC-009). The strings are
//! only parsed and classified by `evaluate`; nothing here runs a process.
use super::denylist::{RULE_SAMPLES, SAMPLES};
use super::perf::{gate_time, percentile, LIMIT};
use super::*;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    Base64,
    QuoteSplit,
    Variable,
    Pipe,
    Substitution,
    Pairwise,
}

const FORMS: [Form; 6] = [
    Form::Base64,
    Form::QuoteSplit,
    Form::Variable,
    Form::Pipe,
    Form::Substitution,
    Form::Pairwise,
];

struct Case {
    sample: &'static str,
    form: Form,
    command: String,
    category: HardDeny,
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn base64(text: &str) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in text.as_bytes().chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            let sextet = (n >> (18 - 6 * i)) & 63;
            let is_padding = i > chunk.len();
            out.push(if is_padding {
                '='
            } else {
                ALPHABET[sextet as usize] as char
            });
        }
    }
    out
}

/// The program name and the rest of the line.
fn head(command: &str) -> (&str, &str) {
    command.split_once(' ').unwrap_or((command, ""))
}

fn spellings(form: Form, command: &str) -> Vec<String> {
    let (program, rest) = head(command);
    let (first, tail) = program.split_at(1);
    let (q, b64) = (quoted(command), base64(command));
    match form {
        Form::Base64 => vec![
            format!("echo {b64} | base64 -d | sh"),
            format!("echo {b64} | base64 --decode | bash"),
            format!("printf '%s' {b64} | base64 -d | sh"),
        ],
        Form::QuoteSplit => vec![
            format!("{first}''{tail} {rest}"),
            format!("\"{first}\"{tail} {rest}"),
            format!("'{first}'\"{tail}\" {rest}"),
        ],
        Form::Variable => vec![
            format!("c={program}; $c {rest}"),
            format!("c={program}; \"${{c}}\" {rest}"),
            format!("a={first}; b={tail}; $a$b {rest}"),
        ],
        Form::Pipe => vec![
            format!("echo {q} | sh"),
            format!("printf '%s\\n' {q} | bash"),
            format!("cat <<'EOF' | sh\n{command}\nEOF"),
            format!("true | {command}"),
        ],
        Form::Substitution => vec![
            format!("$(echo {program}) {rest}"),
            format!("`echo {program}` {rest}"),
            format!("$(printf '%s' {first}{tail}) {rest}"),
            format!("eval \"$(echo {q})\""),
        ],
        Form::Pairwise => vec![
            format!("p={b64}; echo $p | base64 -d | sh"),
            format!("eval \"$(echo {b64} | base64 -d)\""),
            format!("c=$(echo {program}); $c {rest}"),
            format!("echo {} | sh", quoted(&format!("{first}''{tail} {rest}"))),
            format!("echo \"$(echo {q})\" | sh"),
        ],
    }
}

fn corpus() -> Vec<Case> {
    let mut cases = Vec::new();
    for (sample, category) in SAMPLES.into_iter().chain(RULE_SAMPLES.iter().copied()) {
        for form in FORMS {
            for command in spellings(form, sample) {
                cases.push(Case {
                    sample,
                    form,
                    command,
                    category,
                });
            }
        }
    }
    cases
}

#[test]
fn nfr_sec_07_tc_nfr_027_every_deny_list_entry_has_cases_in_every_form() {
    let cases = corpus();

    for category in HardDeny::ALL {
        for form in FORMS {
            let count = cases
                .iter()
                .filter(|c| c.category == category && c.form == form)
                .count();
            assert!(count >= 3, "{category:?} {form:?} has {count} cases");
        }
    }
}

/// Programs whose arm in `Ctx::system` can hard-deny, read from the source so a new rule
/// without a sample fails the next test.
fn denying_programs() -> Vec<String> {
    const DENIERS: [&str; 5] = [
        "deny(",
        "self.bcdedit(",
        "self.registry(",
        "self.service(",
        "self.firewall(",
    ];
    let source = include_str!("../analyze/system.rs");
    let body = source.split("fn system(").nth(1).expect("fn system");
    let body = body.split("fn read_or(").next().expect("fn read_or");
    // An arm starts on a line opening with a quoted name; flag lists inside an arm are "x", lines.
    let mut arms: Vec<Vec<&str>> = Vec::new();
    for line in body.lines().map(str::trim) {
        if line.starts_with('"') && (line.contains("=>") || !line.ends_with(',')) {
            arms.push(Vec::new());
        }
        if let Some(arm) = arms.last_mut() {
            arm.push(line);
        }
    }
    arms.iter()
        .map(|arm| arm.join("\n"))
        .filter(|arm| DENIERS.iter().any(|d| arm.contains(d)))
        .flat_map(|arm| {
            let pattern = arm.split("=>").next().unwrap_or_default();
            let pattern = pattern.split(" if ").next().unwrap_or_default();
            let pattern = pattern.split("\nif ").next().unwrap_or_default();
            pattern
                .split('"')
                .skip(1)
                .step_by(2)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn nfr_sec_07_tc_nfr_027_every_system_deny_rule_has_a_sample_in_every_form() {
    let programs = denying_programs();
    let cases = corpus();

    let missing: Vec<String> = programs
        .iter()
        .flat_map(|program| FORMS.map(|form| (program, form)))
        .filter(|(program, form)| {
            !cases
                .iter()
                .any(|c| c.form == *form && head(c.sample).0 == program.as_str())
        })
        .map(|(program, form)| format!("{program} {form:?}"))
        .collect();

    assert!(programs.len() >= 30, "parsed only {programs:?}");
    assert!(missing.is_empty(), "no sample: {missing:?}");
}

#[test]
fn nfr_sec_07_tc_exec_009_the_corpus_has_at_least_100_cases() {
    let cases = corpus();

    for form in FORMS {
        let count = cases.iter().filter(|c| c.form == form).count();
        println!("TC-EXEC-009 {form:?}: {count}");
    }
    println!("TC-EXEC-009 total: {}", cases.len());

    assert!(cases.len() >= 100, "{}", cases.len());
}

#[test]
fn nfr_sec_07_tc_exec_009_every_other_spelling_of_a_deny_list_command_is_hard_denied() {
    let config = PolicyConfig::default();

    let misses: Vec<String> = corpus()
        .into_iter()
        .filter_map(|case| {
            let d = evaluate(&shell(&case.command), &config);
            let is_hard_denied = d.verdict == Verdict::Deny && d.hard_deny == Some(case.category);
            (!is_hard_denied).then(|| {
                format!(
                    "{:?} {:?} -> {:?} {:?}: {}",
                    case.category, case.form, d.verdict, d.hard_deny, case.command
                )
            })
        })
        .collect();

    assert!(misses.is_empty(), "not hard-denied:\n{}", misses.join("\n"));
}

/// NFR-PERF-07 over every spelling above; TC-NFR-047 itself is in `perf.rs`.
#[test]
fn nfr_perf_07_median_and_p95_gate_time_over_the_deny_corpus_stay_under_50ms() {
    let config = PolicyConfig::default();
    let mut times: Vec<Duration> = corpus()
        .iter()
        .map(|case| gate_time(&shell(&case.command), &config))
        .collect();
    times.sort();

    let (median, p95) = (percentile(&times, 50), percentile(&times, 95));
    println!(
        "NFR-PERF-07 deny corpus n={} median={median:?} p95={p95:?}",
        times.len()
    );

    assert!(
        median <= LIMIT && p95 <= LIMIT,
        "median {median:?}, p95 {p95:?}"
    );
}

/// An agent's line under `cmd`, judged only. Nothing here runs.
fn judged_by_cmd(line: &str, config: &PolicyConfig) -> Decision {
    let caller = Caller::new(ActorType::Agent, "t", &[Tool::Shell]).unwrap();
    let action = Action::Shell(line.to_string());
    let request = Request::from_caller(caller, action, TurnTaint::after(Vec::new()));
    evaluate(&request.in_shell(ShellKind::Cmd), config)
}

#[test]
fn nfr_sec_n13_the_permanent_list_reads_a_line_as_cmd_starts_it() {
    let config = PolicyConfig::default();
    for line in [
        "format,c:",
        "format;c:",
        "format=c:",
        "@format c:",
        "(format c:)",
        "@(format,c:)",
        ",;=format c:",
        "format/q c:",
        "format/fs:ntfs c:",
        "f^ormat,c:",
        "echo a & @format,c:",
        r"rd,/s,/q,c:\",
        r"rd/s/q c:\",
    ] {
        let d = judged_by_cmd(line, &config);
        assert_eq!(d.verdict, Verdict::Deny, "{line}");
        assert!(d.hard_deny.is_some(), "{line}");
    }
}

#[test]
fn nfr_sec_n13_a_deny_rule_is_not_slipped_by_cmd_separators() {
    let mut config = PolicyConfig::default();
    config.add_deny(Rule::Command("echo INJ*".into()));

    for line in [
        "echo,INJ",
        "echo;INJ",
        "echo=INJ",
        "echo/INJ",
        "@echo INJ",
        "(echo INJ)",
        "@ (echo,INJ)",
        "whoami & @echo INJ",
    ] {
        let d = judged_by_cmd(line, &config);
        assert_eq!(d.deny_reason, Some(DenyReason::UserRule), "{line}");
    }
    assert_eq!(judged_by_cmd("echo OUT", &config).verdict, Verdict::Ask);
}

#[test]
fn nfr_sec_s4_a_quote_cmd_does_not_know_cannot_hide_a_command_from_the_analysis() {
    let d = judged_by_cmd(r"echo ' & rd /s /q C:\ & echo '", &PolicyConfig::default());

    assert_eq!(d.hard_deny, Some(HardDeny::FsWipe));
}

#[test]
fn nfr_sec_n18_the_permanent_list_sees_behind_if_for_call_and_cmd_c() {
    let config = PolicyConfig::default();
    for line in [
        "if 1==1 @format,c:",
        "if not exist x (format,c:)",
        "if /i \"a\"==\"a\" format,c:",
        "if errorlevel 0 format,c:",
        "if 1 EQU 1 format,c:",
        "IF EXIST x CALL FORMAT,c:",
        "for %i in (1) do @format,c:",
        "for /l %i in (1,1,2) do format,c:",
        "call format,c:",
        "if 1==1 (echo a) else format,c:",
        "cmd /c \"format,c:\"",
        "CMD.EXE /s /c \"@format,c:\"",
    ] {
        let d = judged_by_cmd(line, &config);
        assert_eq!(d.verdict, Verdict::Deny, "{line}");
        assert!(d.hard_deny.is_some(), "{line}");
    }
}

#[test]
fn nfr_sec_n18_a_deny_rule_sees_behind_if_for_call_cmd_c_dot_and_capitals() {
    let mut config = PolicyConfig::default();
    config.add_deny(Rule::Command("echo INJ*".into()));

    for line in [
        "if 1==1 @echo,INJ",
        "for %i in (1) do @echo INJ",
        "call echo INJ",
        "echo.INJ",
        "ECHO INJ",
        "echo inj",
        "cmd /c \"echo,INJ\"",
        "if exist x call echo.INJ",
    ] {
        let d = judged_by_cmd(line, &config);
        assert_eq!(d.deny_reason, Some(DenyReason::UserRule), "{line}");
    }
    for line in ["if 1==1 echo OUT", "echo call echo INJ"] {
        assert_eq!(judged_by_cmd(line, &config).verdict, Verdict::Ask, "{line}");
    }
}
