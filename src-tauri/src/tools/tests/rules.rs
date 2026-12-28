//! The rules the user typed.
use super::*;
use crate::policy::command::preview;
use crate::policy::CautionLevel;
use crate::policy::{ShellKind, UserInput, UserText};
use crate::tools::command::{add_rule, delete_rule, listed, on_a_copy};
use crate::tools::exec::Raw;
use crate::tools::messages;
use std::path::PathBuf;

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
    for dir in [&first, &second] {
        std::fs::create_dir_all(dir.join("not").join("yet")).unwrap();
    }
    let typed = Rule::Path(link.join("not").join("yet").display().to_string());
    let mut shown = String::new();
    add_rule(rig.host(), typed.clone(), |text| {
        shown = text.into();
        true
    })
    .unwrap();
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

/// A rule keeps the real path; the temp folder may come by its short name (`RUNNER~1`).
fn real_folder(rig: &Rig) -> PathBuf {
    PathBuf::from(crate::fs::plain(&rig.ws.0.canonicalize().unwrap()))
}

/// Kinds of path no rule may name, with the words adding one is refused in.
fn refused_paths(rig: &Rig) -> Vec<(String, String)> {
    let exe = std::env::current_exe().unwrap().canonicalize().unwrap();
    let own = PathBuf::from(crate::fs::plain(exe.parent().unwrap()));
    let text = |path: &Path| path.display().to_string();
    let gone = text(&real_folder(rig).join("gone"));
    let relative = |p: &str| (p.to_string(), messages::NOT_ABSOLUTE.to_string());
    let program = |p: &Path| (text(p), messages::RULE_ADD_HOLDS_APP.to_string());
    vec![
        relative(r"reports\a"),
        relative(r"\\127.0.0.1\x"),
        relative("//127.0.0.1/x"),
        relative(r"\\?\UNC\127.0.0.1\x"),
        program(&own),
        program(own.parent().unwrap()),
        (gone.clone(), crate::fs::messages::path_not_found(&gone)),
    ]
}

#[cfg(windows)]
#[test]
fn fr_exec_17_d12_d14_a_path_rule_is_refused_before_the_question_in_its_own_words() {
    let rig = Rig::new("d12add");

    for (path, words) in refused_paths(&rig) {
        let mut asked = false;
        let added = add_rule(rig.host(), Rule::Path(path.clone()), |_| {
            asked = true;
            true
        });

        assert_eq!((added, asked), (Err(words), false), "{path}");
    }
    assert!(rig.policy.lock().unwrap().allow_rules().is_empty());
}

#[test]
fn d14_no_refusal_of_a_path_rule_or_a_grant_shows_an_internal_code() {
    for words in [
        messages::RULE_ADD_HOLDS_APP.to_string(),
        messages::RULE_ADD_PROTECTED.to_string(),
        crate::fs::messages::PROTECTED_GRANT.to_string(),
        crate::fs::messages::protected_write("a"),
        crate::fs::messages::secret_file("a"),
        crate::policy::messages::protected_write("a"),
    ] {
        assert!(!words.contains("BR-") && !words.contains("FR-"), "{words}");
    }
}

/// Put straight into the rules, as one stored by an older build would be.
#[cfg(windows)]
#[test]
fn fr_exec_17_d12_a_stored_rule_of_a_refused_kind_never_lets_a_write_through() {
    let rig = Rig::new("d12use");
    let good = real_folder(&rig).join("free");
    std::fs::create_dir(&good).unwrap();
    let good = Rule::Path(good.display().to_string());
    {
        let mut config = rig.policy.lock().unwrap();
        config.caution = CautionLevel::AllowListed;
        config.add_allow(good.clone()).unwrap();
        for (path, _) in refused_paths(&rig) {
            config.add_allow(Rule::Path(path)).unwrap();
        }
    }

    let used = rig.host().rules().allow_rules().to_vec();
    let written = rig.call("r", Func::Shell, shell(r"mkdir reports\a\new"));

    assert_eq!(used, [good]);
    assert!(is_question(&written), "{written:?}");
}

/// The command has run by the time the chat is marked, so the answer must not read as not done.
#[cfg(windows)]
#[test]
fn d151_a_command_whose_result_cannot_be_kept_reads_as_unfinished() {
    let rig = Rig::new("lost");
    rig.rule(Rule::Command("git status *".into()), true)
        .unwrap();
    rig.store
        .lock()
        .unwrap()
        .conn()
        .execute_batch(
            "CREATE TRIGGER no_mark BEFORE UPDATE ON conversations BEGIN SELECT RAISE(ABORT, 'x'); END;",
        )
        .unwrap();

    let result = done(rig.call("r", Func::Shell, shell("git status \"a\"")));

    assert!(result.unfinished && result.is_error);
    assert!(result.content.contains("อาจทำไปแล้ว"), "{}", result.content);
    assert!(!result.content.contains("ไม่ทำงาน"), "{}", result.content);
}

/// Masking is the other step that can fail once a command has run.
#[test]
fn d151_a_command_whose_result_cannot_be_masked_reads_as_unfinished_and_a_read_as_not_done() {
    let rig = Rig::new("unmasked");
    let finish = |name: &str, func| {
        let call = Call {
            conversation_id: rig.chat.clone(),
            run_id: "r".into(),
            call_id: name.into(),
            name: name.into(),
            args: json!({}),
        };
        let raw = Raw::tool(func, "printed".into());
        rig.tools
            .finish_with(rig.host(), &call, raw, |_| panic!("masker broke"))
    };

    let ran = done(finish(Func::Shell.name(), Func::Shell));
    let fetched = done(finish(Func::Web.name(), Func::Web));
    assert!(fetched.unfinished && fetched.is_error, "{fetched:?}");
    let read = finish(Func::Read.name(), Func::Read);

    assert!(
        ran.unfinished && !ran.content.contains("printed"),
        "{ran:?}"
    );
    assert!(matches!(read, Outcome::Denied { .. }), "{read:?}");
}

/// A shell that only echoes: every line here is judged, none does anything.
#[cfg(windows)]
fn asks(rig: &Rig, line: &str) -> bool {
    let chat = new_conversation(&rig.store.lock().unwrap(), line);
    is_question(&rig.call_in(&chat, "r", Func::Shell, shell(line)))
}

#[cfg(windows)]
#[test]
fn fr_exec_17_s63_a_write_is_matched_where_it_would_really_land() {
    let rig = Rig::new("lands");
    let (free, other) = (rig.ws.0.join("free"), rig.ws.0.join("other"));
    std::fs::create_dir(&free).unwrap();
    std::fs::create_dir(&other).unwrap();
    rig.rule(Rule::Path(free.display().to_string()), true)
        .unwrap();
    let into = |path: &Path| format!("mkdir {}", path.display());

    assert!(!asks(&rig, &into(&free.join("plain").join("deeper"))));
    junction(&free.join("inner"), &other);
    assert!(asks(&rig, &into(&free.join("inner").join("x"))));
    assert!(asks(&rig, &into(&free.join("inner"))));
    assert!(asks(&rig, &into(&free.join("*").join("x"))));
}

#[cfg(windows)]
#[test]
fn fr_exec_17_s63_a_rule_whose_folder_became_a_junction_is_not_used() {
    let rig = Rig::new("swapped");
    let (free, other) = (rig.ws.0.join("free"), rig.ws.0.join("other"));
    std::fs::create_dir(&free).unwrap();
    std::fs::create_dir(&other).unwrap();
    rig.rule(Rule::Path(free.display().to_string()), true)
        .unwrap();

    junction(&free, &other);

    assert!(rig.host().rules().allow_rules().is_empty());
    assert!(asks(&rig, &format!("mkdir {}", free.join("x").display())));
}

/// The list and the simulator read the rules as the engine does.
#[cfg(windows)]
#[test]
fn fr_exec_09_a_rule_that_no_longer_works_is_listed_with_why_and_the_simulator_agrees() {
    let rig = Rig::new("gone");
    let free = rig.ws.0.join("free");
    std::fs::create_dir(&free).unwrap();
    rig.rule(Rule::Path(free.display().to_string()), true)
        .unwrap();
    let line = format!("mkdir {}", free.join("x").display());
    let typed = UserText::typed(line, UserInput::from_ui());
    let try_it = || preview(&typed, ShellKind::Cmd, rig.policy.lock().unwrap().clone());
    let why = || listed(&rig.policy.lock().unwrap()).remove(0).unusable;
    let (asked_before, why_before) = (try_it().would_ask, why());

    std::fs::remove_dir(&free).unwrap();

    assert_eq!((asked_before, why_before), (false, None));
    assert!(try_it().would_ask);
    assert_eq!(why().as_deref(), Some(messages::RULE_FOLDER_GONE));
}

/// Each reason in the list's own words, with what to do, and no code or "cannot add".
#[cfg(windows)]
#[test]
fn fr_exec_09_a_listed_rule_says_why_in_its_own_words() {
    let rig = Rig::new("reasons");
    let (git, was) = (rig.ws.0.join(".git"), rig.ws.0.join("was"));
    let other = rig.ws.0.join("other");
    for dir in [&git, &was, &other] {
        std::fs::create_dir(dir).unwrap();
    }
    junction(&was, &other);
    let exe = std::env::current_exe().unwrap().canonicalize().unwrap();
    let own = crate::fs::plain(exe.parent().unwrap().parent().unwrap());
    let rules = [
        (git.display().to_string(), messages::RULE_PROTECTED),
        (r"\\127.0.0.1\x".into(), messages::RULE_NOT_LOCAL),
        (
            rig.ws.0.join("gone").display().to_string(),
            messages::RULE_FOLDER_GONE,
        ),
        (was.display().to_string(), messages::RULE_POINTS_ELSEWHERE),
        (own, messages::RULE_HOLDS_APP),
    ];
    let mut config = PolicyConfig::default();
    for (path, _) in &rules {
        // A protected path cannot be added today; it is one an older build could have stored.
        config.push_stored(Rule::Path(path.clone()));
    }

    let told: Vec<_> = listed(&config).into_iter().map(|r| r.unusable).collect();

    for ((path, why), told) in rules.iter().zip(told) {
        assert_eq!(told.as_deref(), Some(*why), "{path}");
        assert!(why.ends_with("ลบรายการนี้"), "{why}");
        assert!(!why.contains("BR-") && !why.contains("เพิ่ม"), "{why}");
    }
}

/// Listing looks at the disk, so it works on a copy, off the main thread.
#[test]
fn fr_exec_09_the_list_is_read_without_holding_the_policy_lock() {
    let rig = Rig::new("nolock");

    let is_free = on_a_copy(&rig.policy, |_| rig.policy.try_lock().is_ok());

    let source = include_str!("../command.rs").replace('\r', "");
    assert!(is_free);
    assert!(source.contains("#[tauri::command(async)]\npub fn policy_rule_list"));
}

/// Finding 65: a link inside the rule's folder must not carry a write into a protected place.
#[cfg(windows)]
#[test]
fn fr_exec_18_s65_a_write_a_link_carries_into_a_protected_place_is_denied() {
    let rig = Rig::new("carried");
    let free = rig.ws.0.join("free");
    let (hooks, cargo) = (free.join(".git").join("hooks"), free.join(".cargo"));
    let plain = free.join("plain");
    for dir in [&hooks, &cargo, &plain] {
        std::fs::create_dir_all(dir).unwrap();
    }
    rig.rule(Rule::Path(free.display().to_string()), true)
        .unwrap();
    let write_through = |name: &str, target: &Path, file: &str| {
        junction(&free.join(name), target);
        let line = format!("mkdir {}", free.join(name).join(file).display());
        let chat = new_conversation(&rig.store.lock().unwrap(), name);
        rig.call_in(&chat, "r", Func::Shell, shell(&line))
    };

    // `.cargo` guards its config and credentials, not every file, typed or linked.
    for (name, target, file) in [
        ("a", &hooks, "x"),
        ("b", &free.join(".git"), "x"),
        ("c", &cargo, "config.toml"),
    ] {
        let outcome = write_through(name, target, file);
        assert!(
            matches!(outcome, Outcome::Denied { .. }),
            "{name}: {outcome:?}"
        );
    }
    done(write_through("d", &plain, "x"));
}
