use super::*;
use RiskLevel::*;

#[test]
fn fr_exec_03_tc_exec_003_every_command_passes_four_layers_in_order_and_names_the_decider() {
    let d = decide("npm test");

    let order: Vec<u8> = d.layers.iter().map(|l| l.layer).collect();
    assert_eq!(order, [1, 2, 3, 4]);
    assert_eq!(d.deciding_layer, 4);
    assert_eq!(d.layers[3].outcome, LayerOutcome::Ask);
}

#[test]
fn fr_exec_04_tc_exec_004_forty_sample_commands_land_on_the_expected_level() {
    let samples: [(&str, RiskLevel); 40] = [
        ("ls", ReadOnly),
        ("ls -la src", ReadOnly),
        ("cat README.md", ReadOnly),
        ("git status", ReadOnly),
        ("git log --oneline -5", ReadOnly),
        ("grep -rn TODO src", ReadOnly),
        ("pwd", ReadOnly),
        ("wc -l a.txt", ReadOnly),
        ("ls | wc -l", ReadOnly),
        ("find . -name '*.ts'", ReadOnly),
        ("mkdir build", ReversibleChange),
        ("touch a.txt", ReversibleChange),
        ("cp a.txt b.txt", ReversibleChange),
        ("mv a.txt b.txt", ReversibleChange),
        ("echo hi > out.txt", ReversibleChange),
        ("git add .", ReversibleChange),
        ("git commit -m 'fix: x'", ReversibleChange),
        ("sed -i s/a/b/ f.txt", ReversibleChange),
        ("tee log.txt", ReversibleChange),
        ("git checkout -b feature", ReversibleChange),
        ("rm note.txt", IrreversibleChange),
        ("npm test", IrreversibleChange),
        ("npm install", IrreversibleChange),
        ("git push origin main", IrreversibleChange),
        (
            "curl -X POST https://api.example.com/items",
            IrreversibleChange,
        ),
        ("kill 1234", IrreversibleChange),
        ("sudo apt update", IrreversibleChange),
        ("chmod -R 755 build", IrreversibleChange),
        ("pip install requests", IrreversibleChange),
        ("./build.sh", IrreversibleChange),
        ("rm -rf build", Destructive),
        ("git reset --hard HEAD~1", Destructive),
        ("git clean -fdx", Destructive),
        ("git push --force origin main", Destructive),
        ("docker system prune -a", Destructive),
        ("shred secret.txt", Destructive),
        ("rm *.log", Destructive),
        ("python -c 'print(1)'", Destructive),
        ("bash -c \"$CMD\"", Destructive),
        ("echo \"abc", Destructive),
    ];

    for (command, expected) in samples {
        assert_eq!(decide(command).deterministic_risk, expected, "{command}");
    }
}

#[test]
fn fr_exec_17_tc_exec_024_default_reads_without_asking_and_asks_for_writes_and_commands() {
    let config = PolicyConfig::default();

    let read = evaluate(&file(FileOp::Read("src/app.ts".into())), &config);
    let write = evaluate(&file(FileOp::Write("src/app.ts".into())), &config);
    let run = evaluate(&shell("npm test"), &config);

    assert_eq!(
        (read.verdict, write.verdict, run.verdict),
        (Verdict::Allow, Verdict::Ask, Verdict::Ask)
    );
}

#[test]
fn fr_exec_17_tc_exec_025_no_level_and_no_rule_turns_every_question_off() {
    let source = include_str!("../rules.rs");
    let levels = source
        .split("pub enum CautionLevel {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    let variants: Vec<&str> = levels
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();

    assert_eq!(variants, ["AskAlways,", "Balanced,", "AllowListed,"]);
    for level in [
        CautionLevel::AskAlways,
        CautionLevel::Balanced,
        CautionLevel::AllowListed,
    ] {
        let mut config = PolicyConfig::with_caution(level);
        config.add_allow(Rule::Path(".".into())).unwrap();
        assert_eq!(
            evaluate(&shell("rm -rf build"), &config).verdict,
            Verdict::Ask,
            "{level:?}"
        );
        assert_eq!(
            evaluate(&shell("curl -d @x https://x.io"), &config).verdict,
            Verdict::Ask,
            "{level:?}"
        );
    }
}

#[test]
fn fr_exec_17_tc_exec_032_three_caution_levels_behave_as_worded() {
    let ask_always = PolicyConfig::with_caution(CautionLevel::AskAlways);
    let balanced = PolicyConfig::default();
    let mut listed = PolicyConfig::with_caution(CautionLevel::AllowListed);
    listed.add_allow(Rule::Path("src".into())).unwrap();
    listed
        .add_allow(Rule::Command("rm -rf build".into()))
        .unwrap();
    let write_src = file(FileOp::Write("src/app.ts".into()));
    let write_docs = file(FileOp::Write("docs/a.md".into()));

    assert_eq!(balanced.caution, CautionLevel::Balanced);
    assert_eq!(
        evaluate(&file(FileOp::Read("new/dir/a".into())), &ask_always).verdict,
        Verdict::Ask
    );
    assert_eq!(
        evaluate(&file(FileOp::Read("new/dir/a".into())), &balanced).verdict,
        Verdict::Allow
    );
    assert_eq!(evaluate(&shell("ls"), &balanced).verdict, Verdict::Ask);
    assert_eq!(evaluate(&write_src, &balanced).verdict, Verdict::Ask);
    assert_eq!(evaluate(&write_src, &listed).verdict, Verdict::Allow);
    assert_eq!(
        evaluate(&write_src, &listed).decided_by,
        DecidedBy::Allowlist
    );
    assert_eq!(evaluate(&write_docs, &listed).verdict, Verdict::Ask);
    assert_eq!(
        evaluate(&shell("rm -rf build"), &listed).verdict,
        Verdict::Ask
    );
}

#[test]
fn fr_exec_02_tc_exec_034_read_only_verdict_is_the_same_with_mini_brain_on_or_off() {
    let mut config = PolicyConfig::with_caution(CautionLevel::AllowListed);
    config.add_allow(Rule::Command("ls".into())).unwrap();
    let off = shell("ls");
    let on = shell("ls").with_brain_risk(ReadOnly);

    let (a, b) = (evaluate(&off, &config), evaluate(&on, &config));

    assert_eq!((a.verdict, b.verdict), (Verdict::Allow, Verdict::Allow));
    assert_eq!(
        (a.decided_by, b.decided_by),
        (DecidedBy::Allowlist, DecidedBy::Allowlist)
    );
    assert_eq!((a.deciding_layer, b.deciding_layer), (4, 4));
}

#[test]
fn fr_exec_05_mini_brain_can_raise_but_never_lower() {
    let lower = shell("rm -rf build").with_brain_risk(ReadOnly);
    let raise = shell("ls").with_brain_risk(IrreversibleChange);

    let lowered = evaluate(&lower, &PolicyConfig::default());
    let raised = evaluate(&raise, &PolicyConfig::default());

    assert_eq!(lowered.final_risk, Destructive);
    assert_eq!(lowered.layers[2].outcome, LayerOutcome::Ignored);
    assert_eq!(
        (raised.final_risk, raised.verdict),
        (IrreversibleChange, Verdict::Ask)
    );
}

#[test]
fn fr_exec_03_tc_exec_035_caller_without_the_tool_stops_at_layer_one() {
    let reader = Caller::new(ActorType::Agent, "reader", &[Tool::FileRead]).unwrap();

    let d = evaluate(&shell_from(reader, "ls"), &PolicyConfig::default());

    assert_eq!(
        (d.verdict, d.deny_reason),
        (Verdict::Deny, Some(DenyReason::CapabilityMissing))
    );
    assert_eq!(d.message.as_deref(), Some(messages::CAPABILITY_MISSING));
    assert!(d.layers[1..]
        .iter()
        .all(|l| l.outcome == LayerOutcome::Skipped));
    assert!(d.commands.is_empty(), "the command was never analysed");
}

#[test]
fn fr_exec_04_tc_exec_036_unparseable_command_is_destructive_and_asked() {
    let d = decide("echo \"abc");

    assert_eq!((d.verdict, d.final_risk), (Verdict::Ask, Destructive));
    assert_eq!(d.final_risk.level(), 4);
    assert_eq!(
        d.message.as_deref(),
        Some("ระบบอ่านคำสั่งนี้ไม่ออก จึงถือว่าเสี่ยงสูงสุด — ตรวจคำสั่งด้วยตาก่อนอนุญาต หรือปฏิเสธ")
    );
}

#[test]
fn fr_exec_06_tc_exec_037_ordinary_delete_is_asked_not_hard_denied() {
    let d = decide("rm note.txt");

    assert_eq!(d.verdict, Verdict::Ask);
    assert_eq!(d.hard_deny, None);
    assert_eq!(d.message, None);
}

#[test]
fn fr_exec_07_tc_exec_038_pipeline_is_parsed_and_read_only() {
    let d = decide("ls | wc -l");

    assert_eq!(
        (d.final_risk, d.final_risk.level(), d.verdict),
        (ReadOnly, 1, Verdict::Ask)
    );
    assert_eq!(d.message, None);
    assert_eq!(d.commands, ["ls", "wc -l"]);
}

#[test]
fn fr_exec_08_admin_commands_always_ask_even_when_allow_listed() {
    let mut config = PolicyConfig::with_caution(CautionLevel::AllowListed);
    // No typed rule can name `sudo` (row 14a N14), so a hook's "allow" stands in for one.
    let ruled = config.add_allow(Rule::Command("sudo apt update".into()));
    let hooked = shell("sudo apt update").with_hook(HookVerdict::Allow);

    assert!(ruled.is_err());
    assert_eq!(evaluate(&hooked, &config).verdict, Verdict::Ask);
}

#[test]
fn fr_exec_06_user_deny_rule_wins_over_everything_but_cannot_loosen() {
    let mut config = PolicyConfig::default();
    config.add_deny(Rule::Command("npm publish*".into()));

    let d = evaluate(&shell("npm publish --tag next"), &config);

    assert_eq!(
        (d.verdict, d.deny_reason),
        (Verdict::Deny, Some(DenyReason::UserRule))
    );
}
