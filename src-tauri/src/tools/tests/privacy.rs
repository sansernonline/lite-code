//! Local-only content and masked results.
use super::web::serve;
use super::*;
use crate::tools::messages;

const FAKE_KEY: &str = concat!("sk", "-proj-", "FAKEfake1234FAKEfake5678abcd");

fn set_local_only_workspace(rig: &Rig) {
    rig.store
        .lock()
        .unwrap()
        .conn()
        .execute("UPDATE workspaces SET local_only = 1", [])
        .unwrap();
}

fn grant_local_only(rig: &Rig) -> PathBuf {
    let folder = rig.ws.0.join("private");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("a.txt"), "only here").unwrap();
    let grant = NewGrant {
        path: &folder,
        level: GrantLevel::ReadOnly,
        expiry: GrantExpiry::UntilRevoked,
        conversation_id: None,
        local_only: true,
    };
    rig.tools.files.grants().create(grant, 0).unwrap();
    folder
}

#[test]
fn fr_fs_13_s3_no_command_or_code_runs_while_a_local_only_folder_is_granted() {
    let rig = Rig::new("s3grant");
    let waiting = pending_id(rig.call("r", Func::Shell, shell("echo a")));
    let folder = grant_local_only(&rig);

    let read = done(rig.call("r", Func::Read, at(&folder.join("a.txt"))));
    let shell_no = refusal(rig.call("r", Func::Shell, shell("echo a")));
    let code_no = refusal(rig.call("r", Func::Code, json!({ "code": "print(1)" })));
    let approved = rig.decide(&waiting, Answer::Approve, Scope::ThisCall);

    assert!(!read.content.contains("only here"));
    assert_eq!(shell_no, messages::LOCAL_ONLY_GRANT);
    assert_eq!(code_no, messages::LOCAL_ONLY_GRANT);
    assert_eq!(refusal(approved.unwrap()), messages::LOCAL_ONLY_GRANT);
}

#[test]
fn fr_fs_15_s3_a_local_only_workspace_refuses_web_commands_and_cloud_bound_reads() {
    let rig = Rig::new("s3mode");
    let notes = rig.file("notes.txt", "hello");
    set_local_only_workspace(&rig);

    let web = json!({ "url": "http://example.invalid/" });
    let web_no = refusal(rig.call("r", Func::Web, web));
    let shell_no = refusal(rig.call("r", Func::Shell, shell("echo a")));
    let read = done(rig.call("r", Func::Read, at(&notes)));

    assert_eq!(web_no, crate::fs::messages::NETWORK_TOOL_LOCKED);
    assert_eq!(shell_no, messages::LOCAL_ONLY_RUN);
    assert!(!read.content.contains("hello"), "{}", read.content);
    assert!(rig.tools.pending(None).is_empty());
}

#[test]
fn fr_fs_04_a_command_and_a_page_come_back_masked() {
    let rig = Rig::new("maskrun");
    let secrets = format!("someone@example.com {FAKE_KEY}");
    let (url, address) = serve(vec![format!("200 OK\r\n\r\n{secrets}")]);
    *rig.tools.web.allow.lock().unwrap() = Some(address);
    rig.file("s.txt", &secrets);

    let line = if cfg!(windows) {
        "type s.txt"
    } else {
        "cat s.txt"
    };
    let ran = rig.approve(rig.call("r", Func::Shell, shell(line)));
    // The command's output is outside content, so the page asks as well.
    let page = rig.approve(rig.call("r", Func::Web, json!({ "url": url })));

    for content in [ran.content, page.content] {
        assert!(content.contains("[email]"), "{content}");
        assert!(!content.contains("example.com"), "{content}");
        assert!(!content.contains("FAKEfake1234"), "{content}");
    }
}
