//! What the approval, switch and folder screens read from the core (row 14c).
use super::*;
use crate::fs::GrantStatus;

#[test]
fn fr_tool_06_a_request_names_the_resolved_target_and_outside_content() {
    let rig = Rig::new("screens-target");
    let file = rig.file("a.txt", "old");

    rig.call("r1", Func::Write, write(&file, "new"));
    done(rig.call("r1", Func::Read, at(&file)));
    rig.call("r1", Func::Write, write(&file, "new"));

    let open = rig.tools.pending(None);
    let target = super::super::input::real(file.to_str().unwrap()).unwrap();
    assert_eq!(open[0].target, target.display().to_string());
    assert_eq!((open[0].outside, open[1].outside), (false, true));
}

#[test]
fn fr_tool_10_the_request_is_reported_closed_before_the_call_runs() {
    let rig = Rig::new("screens-closed");
    let file = rig.file("a.txt", "old");
    let id = pending_id(rig.call("r1", Func::Write, write(&file, "new")));
    let mut seen = None;

    let taken = || {
        let open = rig.tools.pending(None).len();
        seen = Some((open, std::fs::read_to_string(&file).unwrap()));
    };
    rig.tools
        .decide_with(rig.host(), &id, Answer::Approve, Scope::ThisCall, taken)
        .unwrap();

    assert_eq!(seen, Some((0, "old".to_string())));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
}

#[test]
fn fr_fs_02_a_granted_folder_that_is_gone_is_listed_as_moved() {
    let rig = Rig::new("screens-moved");
    let folder = rig.ws.0.join("project");
    std::fs::create_dir(&folder).unwrap();
    let grant = NewGrant {
        path: &folder,
        level: GrantLevel::ReadOnly,
        expiry: GrantExpiry::UntilRevoked,
        conversation_id: None,
        local_only: false,
    };
    let id = rig.tools.files.grants().create(grant, 0).unwrap();
    let workspace = rig.host().db().conversation_workspace(&rig.chat).unwrap();
    let mut all = rig.tools.files.grants().list(1).into_iter();
    let mut held = all.find(|v| v.grant.id == id).unwrap().grant;
    held.workspace_id = workspace;
    rig.tools.files.grants().put(held);

    std::fs::rename(&folder, rig.ws.0.join("elsewhere")).unwrap();
    let listed = rig
        .tools
        .grant_list(rig.host(), None, Some(&rig.chat))
        .unwrap();

    let status = listed.iter().find(|v| v.grant.id == id).map(|v| v.status);
    assert_eq!(status, Some(GrantStatus::Moved));

    // FR-FS-11: revoked, it stays revoked when a folder comes back at that path.
    rig.tools.grant_revoke(rig.host(), &id).unwrap();
    std::fs::create_dir(&folder).unwrap();
    let listed = rig
        .tools
        .grant_list(rig.host(), None, Some(&rig.chat))
        .unwrap();
    let status = listed.iter().find(|v| v.grant.id == id).map(|v| v.status);
    assert_eq!(status, Some(GrantStatus::Revoked));
}

#[test]
fn fr_sbx_03_the_tool_list_says_why_the_sandbox_is_off() {
    let off = Rig::on(
        "screens-off",
        Box::new(FakeBackend::unavailable("no sandbox")),
    );
    let on = Rig::new("screens-on");

    let list = |rig: &Rig| rig.tools.list_tools(rig.host(), Some(&rig.chat)).unwrap();

    assert_eq!(list(&off)["sandbox"]["state"], "unavailable");
    assert_eq!(list(&off)["sandbox"]["reason"], "no sandbox");
    assert_eq!(list(&on)["sandbox"]["state"], "available");
}

#[test]
fn fr_agt_05_arguments_that_cannot_be_used_are_marked_an_error() {
    let rig = Rig::new("screens-bad");
    let file = rig.file("a.txt", "text");

    assert!(done(rig.call("r1", Func::Read, json!({}))).is_error);
    assert!(!done(rig.call("r1", Func::Read, at(&file))).is_error);
}

#[test]
fn fr_tool_06_an_argument_the_tool_does_not_use_is_refused_by_name() {
    let rig = Rig::new("screens-unused");
    let file = rig.file("a.txt", "text");
    let mut args = write(&file, "new");
    args["cwd"] = json!("C:\\");

    let refused = done(rig.call("r1", Func::Write, args));
    let ignored_null = rig.call("r1", Func::Read, json!({ "path": file, "content": null }));

    assert!(refused.is_error);
    assert!(refused.content.contains("cwd"));
    assert!(rig.tools.pending(None).is_empty());
    assert!(!done(ignored_null).is_error);
}

#[test]
fn fr_tool_06_the_card_gets_the_time_limit_that_will_be_used() {
    let rig = Rig::new("screens-timeout");

    rig.call(
        "r1",
        Func::Shell,
        json!({ "command": "echo ok", "timeoutSeconds": 999_999 }),
    );

    assert_eq!(rig.tools.pending(None)[0].args["timeoutSeconds"], 600);
}

#[test]
fn fr_tool_06_arguments_that_are_not_an_object_are_refused() {
    let given = serde_json::json!(["p", "c", "q", "whoami", null, 5, null, null, "python"]);

    let parsed = super::super::input::Input::parse(Func::Shell, &given);

    assert!(parsed.is_err());
}

/// N52: `*` in a program multiplies; it is no wildcard for `.env`.
#[test]
fn fr_fs_03_s52_code_that_multiplies_runs_and_code_that_names_a_secret_does_not() {
    use crate::fs::{command_reads_secret, program_reads_secret};
    let here = std::path::Path::new(".");
    for code in [
        "print(2 * 3)",
        "x = 2 ** 3",
        "def f(*args): pass",
        "/** doc */",
    ] {
        assert_eq!(program_reads_secret(code, here), None, "{code}");
    }
    assert!(program_reads_secret("name = '.env'", here).is_some());
    assert!(command_reads_secret("cat .e*", here).is_some());

    let rig = Rig::new("screens-star");
    rig.file("a.txt", "");
    let code = json!({ "code": "print(2 * 3)" });
    let ran = rig.approve(rig.call("r", Func::Code, code));
    assert_eq!(ran.content.trim(), "6");
}
