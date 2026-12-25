//! Network paths, hidden streams and a folder that moved.
use super::*;
use crate::fs::stays_local;
use crate::tools::input::real_with;
use crate::tools::messages;

/// The host is loopback, so even the code without the check stays on this machine.
#[cfg(windows)]
#[test]
fn nfr_sec_s1_no_spelling_of_a_network_path_is_touched() {
    let rig = Rig::new("s1");

    for path in [
        r"\\127.0.0.1\nosuch\x",
        r"/\127.0.0.1\nosuch\x",
        r"\/127.0.0.1\nosuch\x",
        "//127.0.0.1/nosuch/x",
        r"\\?\UNC\127.0.0.1\nosuch\x",
        r"\\.\pipe\x",
    ] {
        let told = done(rig.call("r", Func::Read, json!({ "path": path })));
        assert_eq!(told.content, messages::NOT_ABSOLUTE, "{path}");
    }
}

#[cfg(windows)]
#[test]
fn nfr_sec_s2_a_command_or_code_naming_a_network_path_is_refused_before_asking() {
    let rig = Rig::new("s2");

    for line in [
        r"dir \\127.0.0.1\nosuch\x",
        r"dir /\127.0.0.1\nosuch\x",
        r#"type "\"\127.0.0.1\nosuch\x""#,
        r"dir ^\^\127.0.0.1\nosuch\x",
    ] {
        let outcome = rig.call("r", Func::Shell, shell(line));
        assert_eq!(refusal(outcome), messages::NETWORK_PATH, "{line}");
    }
    let code = json!({ "code": r"open(r'\\127.0.0.1\nosuch\x').read()" });
    assert_eq!(
        refusal(rig.call("r", Func::Code, code)),
        messages::NETWORK_PATH
    );
    assert!(rig.tools.pending(None).is_empty());
}

#[cfg(windows)]
#[test]
fn nfr_sec_s11_a_hidden_stream_is_refused_before_asking() {
    let rig = Rig::new("stream");
    let path = rig.file("a.txt", "x");
    let stream = format!("{}:hidden", path.display());

    let told = done(rig.call("r", Func::Write, json!({ "path": stream, "content": "y" })));

    assert_eq!(told.content, messages::STREAM_NAME);
    assert!(rig.tools.pending(None).is_empty());
}

#[test]
fn nfr_sec_d134_a_command_whose_folder_moved_since_is_not_run() {
    let rig = Rig::new("cwdmoved");
    // Inside the grant, so only the comparison with the approved folder can tell.
    let other = rig.ws.0.join("other");
    let folder = rig.ws.0.join("sub");
    std::fs::create_dir(&other).unwrap();
    std::fs::create_dir(&folder).unwrap();
    let args = json!({ "command": "echo x>out.txt", "cwd": folder });
    let id = pending_id(rig.call("r", Func::Shell, args));

    super::safety::swap(&folder, &other);
    let ran = rig.decide(&id, Answer::Approve, Scope::ThisCall).unwrap();

    assert_eq!(refusal(ran), messages::FOLDER_MOVED);
    assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
}

/// The links are made up: nothing is created or opened, so no name reaches the network.
#[cfg(windows)]
#[test]
fn nfr_sec_n16_a_link_chain_that_leaves_this_disk_is_refused_before_it_is_opened() {
    let links = |path: &Path| {
        let target = match path.to_str()? {
            r"C:\w\far" => r"\\127.0.0.1\nosuch",
            r"C:\w\hop" => "far",
            r"C:\w\near" => r"D:\data",
            r"C:\w\loop" => r"C:\w\loop",
            _ => return None,
        };
        Some(PathBuf::from(target))
    };
    let local = |path: &str| stays_local(Path::new(path), links);

    assert!(!local(r"C:\w\far\a.txt"));
    assert!(!local(r"C:\w\hop\a.txt"));
    assert!(!local(r"C:\w\loop"));
    assert!(local(r"C:\w\near\a.txt"));
    assert!(local(r"C:\w\plain.txt"));
}

#[cfg(windows)]
#[test]
fn nfr_sec_n20_dots_are_resolved_before_a_link_is_followed() {
    let links = |path: &Path| match path.to_str()? {
        r"C:\w\near" => Some(PathBuf::from(r"D:\data")),
        r"C:\w\far" => Some(PathBuf::from(r"\\127.0.0.1\nosuch")),
        _ => None,
    };

    assert!(!stays_local(Path::new(r"C:\w\near\..\far\a"), links));
}

/// Nothing on the disk is looked at: the links and the canonical form are made up.
#[cfg(windows)]
#[test]
fn nfr_sec_n20_a_link_that_leaves_the_machine_is_never_canonicalized() {
    let links = |path: &Path| match path.to_str()? {
        r"C:\w\near" => Some(PathBuf::from(r"D:\data")),
        r"C:\w\far" => Some(PathBuf::from(r"\\127.0.0.1\nosuch")),
        _ => None,
    };
    let asked = std::cell::RefCell::new(Vec::new());
    let canonicalize = |path: &Path| {
        asked.borrow_mut().push(path.to_path_buf());
        Ok(path.to_path_buf())
    };

    for path in [r"C:\w\far\a", r"C:\w\near\..\far\a"] {
        let told = real_with(path, links, canonicalize);
        assert_eq!(told.unwrap_err(), messages::NOT_ABSOLUTE, "{path}");
    }
    assert!(asked.borrow().is_empty(), "{:?}", asked.borrow());

    let local = real_with(r"C:\w\plain\a", links, canonicalize).unwrap();
    assert_eq!(local, PathBuf::from(r"C:\w\plain\a"));
}

#[cfg(windows)]
#[test]
fn nfr_sec_n20_a_mounted_volume_is_this_machine() {
    const VOLUME: &str = r"\\?\Volume{11111111-2222-3333-4444-555555555555}\";
    let links = |path: &Path| (path == Path::new(r"C:\w\mount")).then(|| PathBuf::from(VOLUME));
    let on_volume = PathBuf::from(format!("{VOLUME}a"));

    let real = real_with(r"C:\w\mount\a", links, |_| Ok(on_volume.clone()));

    assert_eq!(real, Ok(on_volume.clone()));
}
