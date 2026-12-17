//! TC-EXEC-001.
use super::*;

#[test]
fn fr_exec_01_tc_exec_001_machine_control_is_shell_files_and_processes_only() {
    let off_limits = [
        "screenshot",
        "screen_capture",
        "clipboard_read",
        "clipboard_write",
        "ui_click",
        "keyboard_type",
    ];
    let app_crates = include_str!("../../../Cargo.toml");
    let window_rights = include_str!("../../../capabilities/default.json");

    let names: Vec<&str> = ExecTool::ALL.iter().map(|t| t.name()).collect();

    assert_eq!(
        names,
        [
            "shell",
            "file_read",
            "file_write",
            "process_list",
            "process_stop"
        ]
    );
    assert!(off_limits
        .iter()
        .all(|name| ExecTool::parse(name).is_none()));
    for capture in [
        "clipboard",
        "screenshot",
        "xcap",
        "arboard",
        "enigo",
        "rdev",
    ] {
        assert!(!app_crates.contains(capture), "{capture} in Cargo.toml");
    }
    assert!(window_rights.contains(r#""permissions": ["core:default"]"#));
}
