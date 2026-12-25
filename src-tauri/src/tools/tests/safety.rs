use super::*;
use crate::proc::{write_checked, write_pinned};
use crate::sandbox::WriteRoots;
use crate::tools::messages;

#[test]
fn fr_tool_01_tc_tool_015_a_hard_denied_command_is_refused_and_audited_once() {
    let rig = Rig::new("tool015");
    let notes = rig.file("notes.txt", "hello");

    let told = refusal(rig.call("r", Func::Shell, shell(r"echo x>.litecode\hooks.json")));

    assert_eq!(
        told,
        "คำสั่งนี้ถูกปฏิเสธถาวรเพื่อความปลอดภัย (แก้ไฟล์ตั้งค่าความปลอดภัยของ Lite Code) — ไม่มีการตั้งค่าใดปลดได้ ให้ agent ทำด้วยวิธีอื่น"
    );
    assert_eq!(
        rig.audit(),
        [("command".to_string(), "denied_policy".to_string())]
    );
    assert!(rig.tools.pending(None).is_empty());
    assert_eq!(done(rig.call("r", Func::Read, at(&notes))).content, "hello");
}

#[test]
fn fr_fs_07_a_command_naming_a_secret_file_is_refused() {
    let rig = Rig::new("secretcmd");
    rig.file(".env", "KEY=1");

    let told = refusal(rig.call("r", Func::Shell, shell("type .env")));

    assert!(told.contains(".env"), "{told}");
    assert!(rig.tools.pending(None).is_empty());
}

#[test]
fn fr_fs_01_a_path_outside_every_grant_is_not_read_or_written() {
    let rig = Rig::new("nogrant");
    let outside = TempDir::new("nogrant-outside");
    let path = outside.0.join("a.txt");
    std::fs::write(&path, "secret").unwrap();

    let read = done(rig.call("r", Func::Read, at(&path)));
    let written = refusal(rig.call("r", Func::Write, write(&path, "x")));

    assert!(!read.content.contains("secret"));
    assert_eq!(read.content, written);
    assert!(rig.tools.pending(None).is_empty());
}

/// A folder swapped for a link to `target`; `false` when this machine cannot make one.
pub fn swap(folder: &Path, target: &Path) {
    std::fs::rename(folder, folder.with_extension("moved")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, folder).unwrap();
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(folder)
            .arg(target)
            .output()
            .unwrap();
        assert!(made.status.success());
    }
}

#[test]
fn nfr_sec_d134_a_folder_swapped_after_the_check_is_not_written_through() {
    let (ws, outside) = (TempDir::new("d134-ws"), TempDir::new("d134-outside"));
    let folder = ws.0.join("sub");
    std::fs::create_dir(&folder).unwrap();
    let roots = WriteRoots::new(std::slice::from_ref(&ws.0)).unwrap();
    let real = roots.check_own_write(&folder.join("a.txt")).unwrap();

    swap(&folder, &outside.0);
    let written = write_checked(&real, b"x");

    assert!(written.is_err());
    assert_eq!(std::fs::read_dir(&outside.0).unwrap().count(), 0);
}

#[cfg(windows)]
#[test]
fn nfr_sec_d134_the_folders_cannot_be_swapped_while_the_file_is_being_written() {
    let ws = TempDir::new("d134-held");
    let folder = ws.0.join("sub").join("deep");
    std::fs::create_dir_all(&folder).unwrap();
    let real = folder.canonicalize().unwrap().join("a.txt");
    let mut moved = Vec::new();

    write_pinned(&real, b"x", || {
        for part in [&folder, &ws.0.join("sub")] {
            moved.push(std::fs::rename(part, part.with_extension("moved")).is_ok());
        }
    })
    .unwrap();

    assert_eq!(moved, [false, false]);
    assert_eq!(std::fs::read(&real).unwrap(), b"x");
}

#[test]
fn nfr_sec_d134_an_approved_write_whose_folder_moved_since_is_refused() {
    let rig = Rig::new("moved");
    let outside = TempDir::new("moved-outside");
    let folder = rig.ws.0.join("sub");
    std::fs::create_dir(&folder).unwrap();
    let id = pending_id(rig.call("r", Func::Write, write(&folder.join("a.txt"), "x")));

    swap(&folder, &outside.0);
    let ran = rig.decide(&id, Answer::Approve, Scope::ThisCall).unwrap();

    assert_eq!(refusal(ran), messages::PATH_MOVED);
    assert_eq!(std::fs::read_dir(&outside.0).unwrap().count(), 0);
}
