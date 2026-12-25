//! The rules the user typed.
use super::*;
use crate::tools::command::{add_rule, delete_rule};
use crate::tools::messages;

#[test]
fn fr_exec_17_s7_a_rule_for_a_shell_an_interpreter_or_with_hidden_text_is_refused() {
    let rig = Rig::new("s7");

    for pattern in [
        "cmd *",
        "p*",
        "npm* test",
        "powershell -c *",
        r"C:\Windows\System32\cmd.exe /c *",
        "\"cmd\" /c *",
        "python build.py",
        "node *",
        "bash *",
        "call *",
        "start *",
        "npm test\n\nrm x",
        "npm test \u{202e}x",
    ] {
        let added = rig.rule(Rule::Command(pattern.into()), true);
        assert!(added.is_err(), "{pattern:?}");
    }
    let hidden = Rule::Path("C:\\work\nfree".into());
    assert!(rig.rule(hidden, true).is_err());
    rig.rule(Rule::Command("npm test *".into()), true).unwrap();

    assert_eq!(rig.policy.lock().unwrap().allow_rules().len(), 1);
}

#[test]
fn fr_tool_07_a_removed_rule_asks_again_and_is_on_record() {
    let rig = Rig::new("unrule");
    std::fs::create_dir(rig.ws.0.join("free")).unwrap();
    let free = rig.ws.0.join("free").join("a.txt");
    let folder = Rule::Path(rig.ws.0.join("free").display().to_string());
    rig.rule(folder.clone(), true).unwrap();
    done(rig.call("r", Func::Write, write(&free, "1")));

    delete_rule(rig.host(), folder).unwrap();

    assert!(rig.policy.lock().unwrap().allow_rules().is_empty());
    assert!(is_question(&rig.call("r", Func::Write, write(&free, "2"))));
    assert!(rig
        .audit()
        .contains(&("policy_change".into(), "allow_rule_remove".into())));
}

/// Every line here only echoes or asks who the user is: the fake backend runs what gets through.
#[cfg(windows)]
#[test]
fn fr_exec_17_n12_a_command_rule_skips_the_question_only_for_a_plain_line() {
    let rig = Rig::new("n12");
    rig.rule(Rule::Command("git status *".into()), true)
        .unwrap();

    done(rig.call("plain", Func::Shell, shell("git status \"a b\"")));
    for line in [
        "git status & git status",
        "git status \"&\" echo INJ",
        "git status %OS%",
        "git status ^a",
        "git status a|git status",
        "git status <a>",
        "git status (a)",
        "git status !a!",
        "git status \"a",
    ] {
        // A chat of its own: output read in an earlier one would force the question by itself.
        let chat = new_conversation(&rig.store.lock().unwrap(), line);
        let outcome = rig.call_in(&chat, "r", Func::Shell, shell(line));
        assert!(is_question(&outcome), "{line}: {outcome:?}");
    }
}

#[cfg(windows)]
#[test]
fn nfr_sec_n12_a_percent_modifier_is_refused_outright() {
    let rig = Rig::new("n12mod");
    rig.rule(Rule::Command("whoami".into()), true).unwrap();

    for line in [
        "whoami %OS:\"=% & echo INJ \"",
        "echo %OS:~0,0%INJ",
        "echo %OS:Windows=%",
    ] {
        let told = refusal(rig.call("r", Func::Shell, shell(line)));
        assert_eq!(told, messages::PERCENT_MODIFIER, "{line}");
    }
    assert!(is_question(&rig.call(
        "r",
        Func::Shell,
        shell("echo %H:%M%")
    )));
}

#[test]
fn fr_exec_17_n14_a_rule_that_could_run_anything_is_refused() {
    let rig = Rig::new("n14");
    let long = format!("echo {}", "a".repeat(200));
    for pattern in [
        "cmd/c *",
        "@cmd *",
        "(cmd) *",
        "cmd,/c *",
        "bin/sh *",
        "env *",
        "xargs *",
        "sudo *",
        "ssh *",
        "rundll32 *",
        "wmic *",
        "busybox *",
        "mshta *",
        "regsvr32 *",
        "npx *",
        "npx -y *",
        "npx prettier*",
        "uvx *",
        "npm *",
        "npm -g *",
        "npm exec *",
        "npm x*",
        "npm e*",
        "pnpm dlx *",
        "yarn dlx *",
        "yarn *",
        "make *",
        "git *",
        "git -c *",
        "git co*",
        "git,-c *",
        "cargo *",
        "docker *",
        "docker run *",
        "docker exec *",
        "pip *",
        &long,
    ] {
        let added = rig.rule(Rule::Command(pattern.into()), true);
        assert!(added.is_err(), "{pattern:?}");
    }
    for pattern in [
        "npm test *",
        "npx prettier .",
        "git status *",
        "cargo build *",
        "docker ps",
        "pip list",
        "make test",
    ] {
        rig.rule(Rule::Command(pattern.into()), true)
            .unwrap_or_else(|e| panic!("{pattern}: {e}"));
    }
}

#[test]
fn fr_exec_17_n14_a_rule_is_kept_and_shown_with_its_spaces_collapsed() {
    let rig = Rig::new("n14space");
    let spaced = format!("npm{}test{}*", " ".repeat(9000), " ".repeat(9000));
    let shown = std::cell::RefCell::new(String::new());

    add_rule(rig.host(), Rule::Command(spaced), |text| {
        *shown.borrow_mut() = text.to_string();
        true
    })
    .unwrap();

    assert!(shown.borrow().contains("npm test *"), "{}", shown.borrow());
    let kept = rig.policy.lock().unwrap().allow_rules().to_vec();
    assert_eq!(kept, [Rule::Command("npm test *".into())]);
}

/// `link` becomes a junction to `target`; an earlier junction there goes first.
#[cfg(windows)]
fn junction(link: &Path, target: &Path) {
    let _ = std::fs::remove_dir(link);
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

/// The same difference as an 8.3 name: the typed spelling is not the real path.
#[cfg(windows)]
#[test]
fn fr_exec_17_a_typed_path_rule_is_kept_as_the_real_path() {
    let rig = Rig::new("realrule");
    let (first, second) = (rig.ws.0.join("first"), rig.ws.0.join("second"));
    std::fs::create_dir(&first).unwrap();
    std::fs::create_dir(&second).unwrap();
    let link = rig.ws.0.join("link");
    junction(&link, &first);
    let typed = Rule::Path(link.join("not").join("yet").display().to_string());
    let mut shown = String::new();
    add_rule(rig.host(), typed.clone(), |text| {
        shown = text.into();
        true
    })
    .unwrap();
    std::fs::create_dir_all(first.join("not").join("yet")).unwrap();
    std::fs::create_dir_all(second.join("not").join("yet")).unwrap();
    let file = |dir: &Path| dir.join("not").join("yet").join("a.txt");

    done(rig.call("r1", Func::Write, write(&file(&first), "1")));
    assert!(shown.contains(r"first\not\yet"), "{shown}");

    junction(&link, &second);
    let carried = rig.call("r2", Func::Write, write(&file(&link), "2"));
    assert!(is_question(&carried));

    delete_rule(rig.host(), typed).unwrap();
    let left = rig.policy.lock().unwrap().allow_rules().to_vec();
    assert_eq!(left.len(), 1, "the typed spelling now names another folder");
    delete_rule(rig.host(), left[0].clone()).unwrap();
    assert!(rig.policy.lock().unwrap().allow_rules().is_empty());
}

/// S28: core marks the chat itself, so a screen that never saves the result changes nothing.
#[test]
fn d151_s28_a_result_marks_the_chat_even_if_the_screen_never_saves_it() {
    let mut rig = Rig::new("marked");
    rig.rule(Rule::Command("git status *".into()), true)
        .unwrap();
    let file = rig.file("a.txt", "from a file");
    done(rig.call("r0", Func::Read, at(&file)));

    let checkpoints = rig._checkpoints.0.clone();
    rig.tools = Toolbox::new(Box::new(FakeBackend::default()), checkpoints);
    let grant = NewGrant {
        path: &rig.ws.0,
        level: GrantLevel::RwAsk,
        expiry: GrantExpiry::UntilRevoked,
        conversation_id: None,
        local_only: false,
    };
    rig.tools.files.grants().create(grant, 0).unwrap();

    let line = shell("git status x");
    let clean = new_conversation(&rig.store.lock().unwrap(), "clean");
    let untouched = rig.call_in(&clean, "r1", Func::Shell, line.clone());
    assert!(!is_question(&untouched), "{untouched:?}");
    assert!(is_question(&rig.call("r1", Func::Shell, line)));
}
