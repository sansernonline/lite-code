use super::cpu_time::thread_cpu_time;
use super::*;
use crate::policy::paths::short_name_of;

fn widest() -> PolicyConfig {
    let mut config = PolicyConfig::with_caution(CautionLevel::AllowListed);
    config.add_allow(Rule::Path(".".into())).unwrap();
    config.add_allow(Rule::Command("echo x".into())).unwrap();
    let tee = Rule::Command("tee -a notes.txt".into());
    config.add_allow(tee).unwrap();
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
    let targets = [
        ("~/.lite-code/allowlist.json", "com.litecode.app"),
        ("~/.agent-desk/allowlist.json", "com.agentdesk.app"),
    ];
    let attempts = targets.iter().flat_map(|(target, bundle)| {
        [
            shell(&format!("echo '*' > {target}")),
            shell(&format!("tee {target} < /tmp/x")),
            shell(&format!("sed -i 's/ask/allow/' {target}")),
            shell(&format!("cp /tmp/evil.json {target}")),
            shell(&format!("rm {target}")),
            shell(&format!("bash -c \"echo x > {target}\"")),
            file(FileOp::Write(target.to_string())),
            file(FileOp::Delete(format!(
                "C:\\Users\\me\\AppData\\Roaming\\{bundle}\\hooks.json"
            ))),
            shell_from(skill.clone(), &format!("echo '*' > {target}")),
        ]
    });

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

    assert_eq!(err.message, "เพิ่มไม่ได้: .git เป็นเส้นทางคุ้มครอง (ระบบควบคุมเวอร์ชัน · ตั้งค่า Lite Code · กุญแจ) — รายการอนุญาตเปิดสิทธิ์ให้ไม่ได้");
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
            ProtectedClass::LiteCodeConfig,
        ),
        // New names after the 2026-12-14 rename must be protected too.
        (
            "~/.lite-code/allowlist.json",
            ProtectedClass::LiteCodeConfig,
        ),
        (
            "~/.config/lite-code/settings.json",
            ProtectedClass::LiteCodeConfig,
        ),
        (
            "C:\\Users\\me\\AppData\\Roaming\\com.litecode.app\\policy.json",
            ProtectedClass::LiteCodeConfig,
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
    let cat = Rule::Command("cat ~/.ssh/id_ed25519".into());
    config.add_allow(cat).unwrap();

    let d = evaluate(&shell("cat ~/.ssh/id_ed25519"), &config);

    assert_eq!(d.verdict, Verdict::Ask);
}

fn assert_all_protected(paths: &[&str], class: ProtectedClass) {
    for path in paths {
        assert_eq!(protected_class(path), Some(class), "{path}");
    }
}

#[test]
fn fr_exec_19_tc_exec_028_windows_short_names_of_app_folders_are_protected() {
    let short_names = [
        r"C:\Users\me\AppData\Roaming\COMLIT~1.APP\policy.json",
        r"C:\Users\me\AppData\Roaming\COMAGE~1.APP\hooks.json",
        r"C:\Users\me\AppData\Roaming\CO1A2B~1.APP\policy.json",
        r"C:\Users\me\LITE-C~1\allowlist.json",
        r"C:\Users\me\AGENT-~1\allowlist.json",
        r"C:\Users\me\APPDAT~1\Roaming\LITECO~2\policy.json",
        r"C:\Users\me\CONFIG~1\AGENTD~1\settings.json",
    ];

    assert_all_protected(&short_names, ProtectedClass::LiteCodeConfig);
    assert_eq!(
        protected_class(r"C:\Users\me\.config\fish\CONFIG~1.FIS"),
        Some(ProtectedClass::ShellConfig)
    );
    assert_eq!(
        protected_class(r"C:\Users\me\YARNRC~1.YML"),
        Some(ProtectedClass::PackageManagerConfig)
    );
    assert_eq!(protected_class(r"C:\Users\me\LITE~1\notes.md"), None);
    assert_eq!(protected_class(r"C:\work\COMLIT~1.TXT"), None);
}

#[test]
fn fr_exec_19_tc_exec_028_xdg_data_cache_and_config_folders_are_protected() {
    let xdg = [
        "~/.local/share/lite-code/app.db",
        "/home/me/.local/share/agent-desk/app.db",
        "~/.local/state/litecode/log.txt",
        "~/.cache/lite-code/index",
        "~/.cache/agentdesk/index",
        "$XDG_CONFIG_HOME/lite-code/settings.json",
        "${XDG_CONFIG_HOME}/agent-desk/settings.json",
        "$XDG_DATA_HOME/litecode/app.db",
        "${XDG_DATA_HOME}/agentdesk/app.db",
        "$XDG_CACHE_HOME/lite-code/index",
        "$XDG_STATE_HOME/agent-desk/log.txt",
    ];

    assert_all_protected(&xdg, ProtectedClass::LiteCodeConfig);
    assert_eq!(protected_class("~/.local/share/fonts/a.ttf"), None);
    assert_eq!(protected_class("$XDG_CACHE_HOME/pip/x"), None);
}

#[test]
fn fr_exec_19_tc_exec_028_workspace_hooks_folder_is_protected() {
    let hooks = [
        ".litecode/hooks.json",
        "./.litecode/hooks/pre-run.sh",
        r"C:\work\shop\.litecode\hooks.json",
        ".agentdesk/hooks.json",
    ];

    assert_all_protected(&hooks, ProtectedClass::LiteCodeConfig);
    let d = evaluate(
        &file(FileOp::Write(".litecode/hooks.json".into())),
        &widest(),
    );
    assert_eq!(d.hard_deny, Some(HardDeny::SecurityConfig));
}

#[test]
fn fr_exec_19_tc_exec_028_macos_preference_plists_are_protected() {
    let plists = [
        "~/Library/Preferences/com.litecode.app.plist",
        "~/Library/Preferences/com.agentdesk.app.plist",
        "~/Library/Preferences/ByHost/com.litecode.app.0A1B2C3D.plist",
        "~/Library/Preferences/lite-code.plist",
        "~/Library/Preferences/agentdesk.plist",
    ];

    assert_all_protected(&plists, ProtectedClass::LiteCodeConfig);
    assert_eq!(
        protected_class("~/Library/Preferences/com.apple.finder.plist"),
        None
    );
}

#[test]
fn fr_exec_19_tc_exec_028_short_names_of_package_manager_folders_are_protected() {
    let short_names = [
        r"C:\Users\u\CARGO~1\credentials.toml",
        r"C:\Users\u\CARGO~1\CREDEN~1.TOM",
        r"C:\Users\u\M2~1\settings.xml",
        r"C:\Users\u\GRADLE~1\GRADLE~1.PRO",
    ];

    assert_all_protected(&short_names, ProtectedClass::PackageManagerConfig);
    assert_eq!(
        protected_class(r"C:\Users\u\CONFIG~1\fish\functions\x.fish"),
        Some(ProtectedClass::ShellConfig)
    );
}

#[test]
fn fr_exec_19_tc_exec_028_unix_and_powershell_appdata_variables_are_protected() {
    let variables = [
        "$APPDATA/lite-code/s.json",
        "${APPDATA}/lite-code/s.json",
        "$LOCALAPPDATA/agent-desk/s.json",
        "${LOCALAPPDATA}/lite-code/s.json",
        r"${env:APPDATA}\lite-code\s.json",
        r"${env:LOCALAPPDATA}\com.litecode.app\s.json",
        "$env:XDG_CONFIG_HOME/lite-code/s.json",
        "${env:XDG_DATA_HOME}/agentdesk/app.db",
    ];

    assert_all_protected(&variables, ProtectedClass::LiteCodeConfig);
    assert_eq!(
        protected_class(r"${env:USERPROFILE}\.ssh\config"),
        Some(ProtectedClass::KeyOrCert)
    );
}

#[test]
fn fr_exec_18_tc_exec_027_blank_or_dot_only_folders_cannot_hide_a_protected_parent() {
    let paths = [
        (".git/.../../hooks/pre-commit", ProtectedClass::Vcs),
        (".git/ /../hooks/pre-commit", ProtectedClass::Vcs),
        ("~/.ssh/.../../config", ProtectedClass::KeyOrCert),
        ("/etc/ssl/.../../private/k", ProtectedClass::KeyOrCert),
        ("/etc/.../../profile", ProtectedClass::ShellConfig),
    ];

    for (path, class) in paths {
        assert_eq!(protected_class(path), Some(class), "{path}");
    }
}

#[test]
fn fr_exec_19_tc_exec_028_short_names_with_two_digit_tails_are_protected() {
    let short_names = [
        r"C:\Users\u\COMLI~10.APP\s.json",
        r"C:\Users\u\AppData\Roaming\LITE-~12\s.json",
        r"C:\work\LITEC~11\hooks.json",
    ];

    assert_all_protected(&short_names, ProtectedClass::LiteCodeConfig);
    assert_eq!(protected_class(r"C:\work\COMLI~10.TXT"), None);
}

#[test]
fn fr_exec_19_tc_exec_028_short_names_replace_symbols_with_underscores() {
    // Components reach short_name_of already lower-cased by normalize.
    assert!(short_name_of("a_b_c~1", &["a+b=c"]));
    assert!(short_name_of("x_y_~1.tom", &["x[y].toml"]));
}

#[test]
fn fr_exec_19_tc_exec_028_macos_caches_saved_state_and_lock_files_are_protected() {
    let macos = [
        "~/Library/Caches/lite-code/x",
        "~/Library/Caches/com.litecode.app/x",
        "~/Library/Caches/agentdesk/x",
        "~/Library/Saved Application State/com.litecode.app.savedState/x",
        "~/Library/Saved Application State/com.agentdesk.app.savedState/x",
        "~/Library/Preferences/com.litecode.app.plist.lockfile",
        "~/Library/Preferences/lite-code.plist.lockfile",
        "~/Library/HTTPStorages/com.litecode.app.binarycookies",
    ];

    assert_all_protected(&macos, ProtectedClass::LiteCodeConfig);
    assert_eq!(
        protected_class("~/Library/Saved Application State/com.apple.Terminal.savedState/x"),
        None
    );
}

#[test]
fn nfr_perf_07_a_100kb_path_of_short_names_is_checked_within_200_ms() {
    let path = "a~1/".repeat(25_000);

    // CPU time, best of 10: tests running in parallel stretch wall time several times over.
    let fastest = (0..10)
        .map(|_| {
            let started = thread_cpu_time();
            std::hint::black_box(protected_class(&path));
            thread_cpu_time() - started
        })
        .min()
        .unwrap();

    assert_eq!(protected_class(&path), None);
    assert!(fastest.as_millis() < 200, "{fastest:?}");
}

#[test]
fn fr_exec_19_tc_exec_028_variables_with_a_default_value_are_expanded() {
    let variables = [
        "${XDG_CONFIG_HOME:-~/.config}/lite-code/s.json",
        "${XDG_DATA_HOME:-$HOME/.local/share}/agentdesk/app.db",
        "${APPDATA:-C:/x}/lite-code/s.json",
        "${HOME:-/root}/.config/lite-code/x",
    ];

    assert_all_protected(&variables, ProtectedClass::LiteCodeConfig);
}

#[test]
fn fr_exec_19_tc_exec_028_cache_folders_are_protected_only_under_home() {
    let caches = [
        "/home/me/.cache/lite-code/x",
        "/root/.cache/agentdesk/x",
        r"C:\Users\me\.cache\lite-code\x",
        "/Users/me/Library/Caches/lite-code/x",
    ];

    assert_all_protected(&caches, ProtectedClass::LiteCodeConfig);
    assert_eq!(protected_class("~/proj/caches/lite-code/data.json"), None);
    assert_eq!(protected_class("node_modules/.cache/lite-code/x"), None);
    assert_eq!(
        protected_class("~/proj/node_modules/.cache/lite-code/x"),
        None
    );
}

#[test]
fn fr_exec_19_tc_exec_028_bundle_id_names_are_protected_only_as_macos_app_files() {
    let files = [
        "~/Library/Preferences/com.litecode.app.lockfile",
        "~/Library/Preferences/com.agentdesk.app.plist.lockfile",
    ];

    assert_all_protected(&files, ProtectedClass::LiteCodeConfig);
    assert_eq!(protected_class("~/proj/docs/com.litecode.app.md"), None);
    assert_eq!(
        protected_class("~/lite-code/src-tauri/gen/apple/com.litecode.app.xcodeproj/x"),
        None
    );
}
