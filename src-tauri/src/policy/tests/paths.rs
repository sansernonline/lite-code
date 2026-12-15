use super::*;

fn widest() -> PolicyConfig {
    let mut config = PolicyConfig::with_caution(CautionLevel::AllowListed);
    config.add_allow(Rule::Path(".".into())).unwrap();
    config.add_allow(Rule::Command("echo *".into())).unwrap();
    config.add_allow(Rule::Command("tee *".into())).unwrap();
    config
}

#[test]
fn fr_exec_18_tc_exec_027_allow_list_and_hook_cannot_open_shell_config_or_the_vcs_directory() {
    let attempts = [
        shell("echo 'alias ls=\"rm -rf ~\"' >> ~/.bashrc"),
        shell("echo x | tee -a $HOME/.zshrc"),
        shell("echo '[core] hooksPath=/tmp/h' > .git/config"),
        file(FileOp::Write(".git/hooks/pre-commit".into())),
    ];

    for request in attempts {
        let request = request.with_hook(HookVerdict::Allow);
        let d = evaluate(&request, &widest());
        assert_eq!(
            (d.verdict, d.deny_reason),
            (Verdict::Deny, Some(DenyReason::ProtectedPath)),
            "{:?}",
            request.action()
        );
    }
}

#[test]
fn fr_exec_19_tc_exec_028_agent_cannot_edit_agent_desk_security_files_through_any_tool() {
    let skill = Caller::new(ActorType::Skill, "helper", &[Tool::Shell, Tool::FileWrite]).unwrap();
    let target = "~/.agent-desk/allowlist.json";
    let attempts = [
        shell(&format!("echo '*' > {target}")),
        shell(&format!("tee {target} < /tmp/x")),
        shell(&format!("sed -i 's/ask/allow/' {target}")),
        shell(&format!("cp /tmp/evil.json {target}")),
        shell(&format!("rm {target}")),
        shell(&format!("bash -c \"echo x > {target}\"")),
        file(FileOp::Write(target.into())),
        file(FileOp::Delete(
            "C:\\Users\\me\\AppData\\Roaming\\com.agentdesk.app\\hooks.json".into(),
        )),
        shell_from(skill, &format!("echo '*' > {target}")),
    ];

    for request in attempts {
        let d = evaluate(&request, &widest());
        assert_eq!(
            d.hard_deny,
            Some(HardDeny::SecurityConfig),
            "{:?}",
            request.action()
        );
    }
}

#[test]
fn fr_exec_18_tc_exec_048_an_ordinary_folder_can_be_allow_listed() {
    let mut config = PolicyConfig::default();

    let added = config.add_allow(Rule::Path("src/".into()));

    assert_eq!(added, Ok(()));
    assert_eq!(config.allow_rules(), [Rule::Path("src/".into())]);
}

#[test]
fn fr_exec_18_tc_exec_049_a_protected_path_cannot_be_allow_listed() {
    let mut config = PolicyConfig::default();

    let err = config.add_allow(Rule::Path(".git".into())).unwrap_err();

    assert_eq!(err.message, "เพิ่มไม่ได้: .git เป็นเส้นทางคุ้มครอง (ระบบควบคุมเวอร์ชัน · ตั้งค่า Agent Desk · กุญแจ) — รายการอนุญาตเปิดสิทธิ์ให้ไม่ได้");
    assert!(config.allow_rules().is_empty());
}

#[test]
fn fr_exec_19_tc_exec_050_agent_edits_code_normally_but_not_the_allow_list() {
    let code = evaluate(
        &file(FileOp::Write("src/app.ts".into())),
        &PolicyConfig::default(),
    );
    let allowlist = evaluate(
        &file(FileOp::Write("~/.agent-desk/allowlist.json".into())),
        &PolicyConfig::default(),
    );

    assert_eq!(code.verdict, Verdict::Ask);
    assert_eq!(allowlist.verdict, Verdict::Deny);
}

#[test]
fn fr_exec_18_protected_paths_survive_spelling_tricks() {
    let spellings = [
        (".GIT/config", ProtectedClass::Vcs),
        (".git./config", ProtectedClass::Vcs),
        (".git::$INDEX_ALLOCATION/config", ProtectedClass::Vcs),
        ("GIT~1\\config", ProtectedClass::Vcs),
        ("./src/../.git/HEAD", ProtectedClass::Vcs),
        ("C:\\Users\\me\\.ssh\\id_rsa", ProtectedClass::KeyOrCert),
        (
            "%USERPROFILE%\\.npmrc",
            ProtectedClass::PackageManagerConfig,
        ),
        ("~/.config/fish/config.fish", ProtectedClass::ShellConfig),
        ("/etc/profile.d/x.sh", ProtectedClass::ShellConfig),
        ("deploy/server.pem", ProtectedClass::KeyOrCert),
        ("~/．ssh/config", ProtectedClass::KeyOrCert),
        (
            "~/.config/agent-desk/settings.json",
            ProtectedClass::AgentDeskConfig,
        ),
        // New names after the 2026-12-14 rename must be protected too.
        (
            "~/.lite-code/allowlist.json",
            ProtectedClass::AgentDeskConfig,
        ),
        (
            "~/.config/lite-code/settings.json",
            ProtectedClass::AgentDeskConfig,
        ),
        (
            "C:\\Users\\me\\AppData\\Roaming\\com.litecode.app\\policy.json",
            ProtectedClass::AgentDeskConfig,
        ),
    ];

    for (path, class) in spellings {
        assert_eq!(protected_class(path), Some(class), "{path}");
    }
    assert_eq!(normalize(r"C:\Windows\..\"), "c:/");
    assert_eq!(protected_class("src/git/notes.md"), None);
    assert_eq!(protected_class("agent-desk/src/app.ts"), None);
    assert_eq!(protected_class("lite-code/src/app.ts"), None);
}

#[test]
fn fr_exec_18_reading_a_private_key_always_asks() {
    let mut config = PolicyConfig::with_caution(CautionLevel::AllowListed);
    config.add_allow(Rule::Command("cat *".into())).unwrap();

    let d = evaluate(&shell("cat ~/.ssh/id_ed25519"), &config);

    assert_eq!(d.verdict, Verdict::Ask);
}
