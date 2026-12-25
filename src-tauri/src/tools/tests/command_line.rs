//! The line `cmd` runs is the line the gate read.
use super::*;
use crate::tools::messages;

/// The quoted texts reach the program as the approved line says, through real `cmd`.
#[cfg(windows)]
#[test]
fn nfr_sec_s4_what_runs_is_the_approved_line_with_its_quotes() {
    let rig = Rig::new("s4");
    rig.file(
        "argv.js",
        "console.log(JSON.stringify(process.argv.slice(2)))",
    );
    let line = r#"node argv.js "C:\a b\c.txt" -m "a b" "x --force y""#;

    let ran = rig.approve(rig.call("r", Func::Shell, shell(line)));

    let argv: Vec<String> = serde_json::from_str(ran.content.trim()).expect(&ran.content);
    assert_eq!(argv, [r"C:\a b\c.txt", "-m", "a b", "x --force y"]);
}

#[cfg(windows)]
#[test]
fn nfr_sec_s4_a_second_line_is_refused_because_cmd_would_drop_it() {
    let rig = Rig::new("s4line");

    let told = refusal(rig.call("r", Func::Shell, shell("echo a\necho b")));

    assert_eq!(told, messages::CONTROL_IN_COMMAND);
}

/// The file only echoes a word. `cmd` looks in the current folder before `PATH` unless told not to.
#[cfg(windows)]
#[test]
fn nfr_sec_n19_a_file_in_the_working_folder_does_not_stand_in_for_a_program() {
    const NAME: &str = "NoDefaultCurrentDirectoryInExePath";
    std::env::remove_var(NAME);
    let rig = Rig::new("n19");
    rig.file("whoami.bat", "@echo PLANTED\r\n");

    let ran = rig.approve(rig.call("r", Func::Shell, shell("whoami")));

    assert!(!ran.content.contains("PLANTED"), "{}", ran.content);
}

#[test]
fn nfr_sec_n19_a_call_cannot_switch_the_current_folder_search_back_on() {
    let mut profile = crate::sandbox::Profile::default();
    let spelled = "nodefaultcurrentdirectoryinexepath";
    profile.env.insert(spelled.into(), String::new());

    let env = profile.sandbox_env();

    let kept: Vec<_> = env
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case(spelled))
        .collect();
    let expected = "NoDefaultCurrentDirectoryInExePath".to_string();
    assert_eq!(kept, [(&expected, &"1".to_string())]);
}
