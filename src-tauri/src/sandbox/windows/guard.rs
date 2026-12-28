//! What is checked before anything runs with administrator rights, and what is said when it does
//! not work out (D169).
use super::acl::{MODIFY, READ_EXECUTE};
use super::{account, acl, ffi, token};
use std::io;
use std::path::{Path, PathBuf};

const TRUSTED_INSTALLER: &str = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";
/// Changing it: add, append, attributes, delete, its permissions, its owner.
const WRITE: u32 = 0x2 | 0x4 | 0x10 | 0x100 | REPLACE;
/// Putting another in its place: delete (it or a child), its permissions, its owner, or all.
const REPLACE: u32 = 0x40 | 0x1_0000 | 0x4_0000 | 0x8_0000 | 0x1000_0000 | 0x4000_0000;
/// ERROR_CANCELLED: the UAC window was closed or answered no.
const CANCELLED: i32 = 1223;

fn read_sddl(path: &Path) -> Option<String> {
    let info = ffi::OWNER_SECURITY_INFORMATION | ffi::DACL_SECURITY_INFORMATION;
    acl::sddl(path, info).ok()
}

/// The owner and the entries of an SDDL with those two parts.
fn parts(sddl: &str) -> Option<(&str, &str)> {
    let (owner, dacl) = sddl.strip_prefix("O:")?.split_once("D:")?;
    let owner = owner.split_once("G:").map_or(owner, |(owner, _)| owner);
    Some((owner, dacl))
}

/// Whether someone else holds any of `rights`: the owner can give themselves all of them.
fn lets_others(sddl: &str, user: &str, rights: u32) -> bool {
    let Some((owner, dacl)) = parts(sddl) else {
        return true;
    };
    // `OW` is the owner, who is looked at here; `LA` is how SDDL writes the built-in account.
    let is_trusted = |sid: &str| {
        let own = sid == user || (sid == "LA" && user.ends_with("-500"));
        let system = [
            "SY",
            "BA",
            "OW",
            "S-1-5-18",
            "S-1-5-32-544",
            TRUSTED_INSTALLER,
        ];
        own || system.contains(&sid)
    };
    let others_entry = |entry: &str| {
        let fields: Vec<&str> = entry.trim_end_matches(')').split(';').collect();
        let [kind, flags, mask, _, _, sid, ..] = fields.as_slice() else {
            return true;
        };
        // Deny entries only take away; inherit-only ones say nothing about this object.
        let is_inherit_only = flags.as_bytes().chunks(2).any(|flag| flag == b"IO");
        !kind.starts_with('D') && !is_inherit_only && !is_trusted(sid) && bits(mask) & rights != 0
    };
    dacl.contains("NO_ACCESS_CONTROL")
        || !is_trusted(owner)
        || dacl.split('(').skip(1).any(others_entry)
}

/// The rights of an SDDL entry, written as a number or as two-letter names; an unknown name
/// counts as every right.
fn bits(mask: &str) -> u32 {
    if let Some(hex) = mask.strip_prefix("0x") {
        return u32::from_str_radix(hex, 16).unwrap_or(u32::MAX);
    }
    let named = |name: &[u8]| match name {
        b"FA" => 0x001f_01ff,
        b"FR" => 0x0012_0089,
        b"FW" => 0x0012_0116,
        b"FX" => 0x0012_00a0,
        b"GA" => 0x1000_0000,
        b"GR" => 0x8000_0000,
        b"GW" => 0x4000_0000,
        b"GX" => 0x2000_0000,
        b"RC" => 0x0002_0000,
        b"SD" => 0x0001_0000,
        b"WD" => 0x0004_0000,
        b"WO" => 0x0008_0000,
        b"CC" => 0x1,
        b"DC" => 0x2,
        b"LC" => 0x4,
        b"SW" => 0x8,
        b"RP" => 0x10,
        b"WP" => 0x20,
        b"DT" => 0x40,
        b"LO" => 0x80,
        b"CR" => 0x100,
        _ => u32::MAX,
    };
    mask.as_bytes()
        .chunks(2)
        .fold(0, |all, name| all | named(name))
}

/// The first of the program, its folder and the folders above that someone other than this user
/// and Windows' own could change.
fn first_open(exe: &Path, user: &str, sddl: impl Fn(&Path) -> Option<String>) -> Option<PathBuf> {
    let found = exe.ancestors().enumerate().find(|(depth, path)| {
        let rights = if *depth < 2 { WRITE } else { REPLACE };
        // What cannot be read is not known to be safe.
        sddl(path).is_none_or(|sddl| lets_others(&sddl, user, rights))
    });
    found.map(|(_, path)| path.to_path_buf())
}

/// The program by its real path: the one that is judged, copied into commands and started. The
/// folders of a junction say nothing about the folders the file is in.
pub fn program() -> io::Result<PathBuf> {
    real_path(&std::env::current_exe()?)
}

fn real_path(path: &Path) -> io::Result<PathBuf> {
    Ok(crate::fs::plain(&path.canonicalize()?).into())
}

fn verb(step: &str) -> &'static str {
    match step {
        "uninstall" => "เลิกใช้",
        _ => "ตั้งค่า",
    }
}

/// A step that was refused before it began.
pub fn not_started(step: &str, cause: &str) -> String {
    format!("{}ไม่ได้ — {cause} · ยังไม่มีอะไรถูกเปลี่ยน", verb(step))
}

/// How to take the sandbox away when this copy may not: the page's second box says only this.
pub const UNINSTALL_WAY: &str = "รหัสผ่านที่เก็บไว้ยังอยู่ — ติดตั้ง Lite Code ด้วยตัวติดตั้ง แล้วเลิกใช้จากตัวที่ติดตั้งตามหัวข้อ “วิธีเลิกใช้” (รุ่นที่กำลังพัฒนา: build ใหม่ลงโฟลเดอร์ที่มีแต่ผู้ดูแลแก้ได้)";

fn unsafe_refusal(step: &str, open: &str) -> String {
    let remedy = match step {
        "uninstall" => format!(" · {UNINSTALL_WAY}"),
        _ => " — ติดตั้ง Lite Code ด้วยตัวติดตั้งแล้วเปิดจากที่ติดตั้ง (รุ่นที่กำลังพัฒนา: build ใหม่ลงโฟลเดอร์ที่มีแต่ผู้ดูแลแก้ได้)"
            .to_string(),
    };
    format!(
        "{}จากตัวโปรแกรมนี้ไม่ได้ เพราะผู้ใช้อื่นบนเครื่องนี้แก้ {open} ได้ จึงอาจมีไฟล์ถูกสลับก่อนได้สิทธิ์ผู้ดูแล · \
         ยังไม่มีอะไรถูกเปลี่ยน{remedy}",
        verb(step)
    )
}

/// Why this program must not be given administrator rights for `step`; `None` when it may.
pub fn unsafe_program(step: &str) -> Option<String> {
    let checked = program().and_then(|exe| Ok((exe, token::user_sid_text()?)));
    let open = match checked {
        Ok((exe, user)) => first_open(&exe, &user, read_sddl)?,
        Err(e) => {
            let cause = format!("ตรวจสิทธิ์ของตัวโปรแกรมไม่ได้ ({e})");
            return Some(not_started(step, &cause));
        }
    };
    Some(unsafe_refusal(step, &crate::fs::plain(&open)))
}

/// Nothing is removed, the password neither, by a step that will be refused.
pub fn in_order(
    check: impl FnOnce() -> io::Result<()>,
    forget: impl FnOnce(),
    remove: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    check()?;
    forget();
    remove()
}

/// The two folders setup makes, with Administrators named as owner: without it an elevated run
/// under an account of its own (a CI runner) owns them, and the next step refuses them.
pub fn shared_folders(owner: &str) -> [(PathBuf, String); 2] {
    let sandbox = account::shared_folder();
    let parent = sandbox.parent().unwrap_or(&sandbox).to_path_buf();
    let dacl = format!(
        "D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;{MODIFY:#x};;;{owner})(A;OICI;{READ_EXECUTE:#x};;;BU)"
    );
    [(parent, "O:BA".into()), (sandbox, format!("O:BA{dacl}"))]
}

/// DLLs loaded from here on come from System32 only, those Windows' own DLLs ask for later too.
pub fn system_dlls_only() -> io::Result<()> {
    const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
    // SAFETY: plain call with a documented flag.
    match unsafe { ffi::SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

fn is_admin_owned(sddl: &str) -> bool {
    let owner = parts(sddl).map(|(owner, _)| owner);
    owner.is_some_and(|o| ["SY", "BA", "S-1-5-18", "S-1-5-32-544"].contains(&o))
}

/// `%ProgramData%\LiteCode` and `sandbox` in it: anyone may make them before setup does, and
/// whoever owns one rewrites what the admin step reads there.
pub fn refuse_foreign_shared() -> io::Result<()> {
    let sandbox = account::shared_folder();
    for folder in sandbox.ancestors().take(2) {
        let found = match folder.symlink_metadata() {
            Ok(found) => found,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let owned = read_sddl(folder).is_some_and(|sddl| is_admin_owned(&sddl));
        if found.is_symlink() || !owned {
            return Err(io::Error::other(format!(
                "โฟลเดอร์ {} มีอยู่แล้วแต่เจ้าของไม่ใช่ Administrators หรือ SYSTEM (หรือเป็นลิงก์) \
                 จึงหยุดก่อนอ่านหรือเขียน — ตรวจแล้วลบโฟลเดอร์นี้ด้วยสิทธิ์ผู้ดูแล แล้วลองใหม่",
                folder.display()
            )));
        }
    }
    Ok(())
}

/// The admin copy never started. Only uninstall has changed something by then: its password.
pub fn start_failure(error: &io::Error, step: &str) -> String {
    let why = match error.raw_os_error() {
        Some(CANCELLED) => "คุณหรือ Windows ไม่อนุญาตสิทธิ์ผู้ดูแล".to_string(),
        _ => format!("เปิดขั้นผู้ดูแลไม่ได้ ({error})"),
    };
    let state = match step {
        "uninstall" => "รหัสผ่านที่เก็บไว้ถูกลบแล้ว กล่องจึงไม่รันคำสั่งอีก ส่วนอื่นยังอยู่",
        _ => "ยังไม่มีอะไรถูกเปลี่ยน",
    };
    format!("{why} — {state}")
}

/// A step that had begun: how much of it was done is not known.
pub fn late_failure(cause: &str) -> String {
    format!("{cause} — บางส่วนอาจถูกสร้างหรือยังเหลืออยู่ ลบได้โดยเปิด Lite Code ที่ติดตั้งด้วยตัวติดตั้ง แล้วเลิกใช้ตามหัวข้อ “วิธีเลิกใช้”")
}

/// Whether running setup (again) mends this.
pub fn setup_helps(state: &account::Readiness) -> bool {
    use account::Readiness::{FiltersGone, NotSetUp};
    matches!(state, NotSetUp | FiltersGone)
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str = "S-1-5-21-1-2-3-1001";

    fn open_to_others(owner: &str, aces: &str) -> Option<PathBuf> {
        let sddl = format!("O:{owner}D:PAI{aces}");
        first_open(Path::new(r"C:\a\b\lite-code.exe"), USER, |_| {
            Some(sddl.clone())
        })
    }

    #[test]
    fn d55_only_this_user_and_windows_may_change_the_program() {
        let ours = format!("(A;;FA;;;SY)(A;;FA;;;BA)(A;;FA;;;{USER})(A;;0x1200a9;;;BU)");
        let inherited_only = "(A;OICIIO;0x1301bf;;;AU)";
        let denied = "(D;;FA;;;WD)";

        assert_eq!(
            open_to_others(USER, &format!("{ours}{inherited_only}{denied}")),
            None
        );
        assert_eq!(open_to_others(TRUSTED_INSTALLER, &ours), None);
        for other in [
            "(A;ID;0x1301bf;;;AU)",
            "(A;;FW;;;BU)",
            "(A;;GA;;;WD)",
            "(A;;WD;;;S-1-5-21-9)",
        ] {
            let found = open_to_others(USER, &format!("{ours}{other}"));
            assert!(found.is_some(), "{other}");
        }
        assert!(
            open_to_others("S-1-5-21-9-9-9-1002", &ours).is_some(),
            "another's"
        );
        assert!(first_open(Path::new(r"C:\x.exe"), USER, |_| None).is_some());
        assert!(open_to_others(USER, "NO_ACCESS_CONTROL").is_some());
    }

    #[test]
    fn d55_a_folder_above_that_others_could_swap_counts_and_adding_beside_it_does_not() {
        let open_at = |folder: &str, ace: &str| {
            first_open(Path::new(r"C:\a\b\lite-code.exe"), USER, |path| {
                let extra = if path == Path::new(folder) { ace } else { "" };
                Some(format!("O:SYD:(A;;FA;;;SY){extra}"))
            })
        };

        assert!(open_at(r"C:\a", "(A;;SD;;;AU)").is_some());
        assert!(open_at(r"C:\", "(A;;DT;;;AU)").is_some());
        assert!(open_at(r"C:\", "(A;;LC;;;AU)").is_none(), "add a folder");
        assert!(open_at(r"C:\a\b", "(A;;LC;;;AU)").is_some());
    }

    #[test]
    fn d55_the_development_build_in_an_open_folder_is_refused_here() {
        let exe = std::env::current_exe().unwrap();
        let user = crate::sandbox::windows::token::user_sid_text().unwrap();
        let opened = std::env::temp_dir().join(format!("lite-code-d55-{}", std::process::id()));
        std::fs::create_dir_all(&opened).unwrap();
        let program = opened.join("lite-code.exe");
        std::fs::write(&program, b"MZ").unwrap();
        let everyone = format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;BU)");
        crate::sandbox::windows::acl::set_protected(&opened, &everyone).unwrap();

        let found = first_open(&program, &user, super::read_sddl);
        std::fs::remove_dir_all(&opened).unwrap();

        assert!(found.is_some(), "{}", exe.display());
    }

    /// What this machine's own build folder gets; it depends on the folder, so run it by name.
    #[test]
    #[ignore = "reads the permissions of this checkout"]
    fn d55_this_development_build_is_refused() {
        let refusal = unsafe_program("setup");

        println!("{refusal:?}");
        assert!(refusal.is_some());
        // And what an installer's folder gets: Windows' own, and one only this account may change.
        let user = token::user_sid_text().unwrap();
        let windows = Path::new(r"C:\Windows\System32\notepad.exe");
        let local = std::env::var("LOCALAPPDATA").unwrap();
        let installed = Path::new(&local).join("lite-code-d55-installed.exe");
        std::fs::write(&installed, b"MZ").unwrap();
        let found = [windows, &installed].map(|exe| first_open(exe, &user, read_sddl));
        std::fs::remove_file(&installed).unwrap();
        assert_eq!(found, [None, None]);
    }

    #[test]
    fn d169_the_shared_folder_is_used_only_when_an_administrator_owns_it() {
        for sddl in ["O:BAD:(A;;FA;;;SY)", "O:SYD:", "O:S-1-5-32-544D:"] {
            assert!(is_admin_owned(sddl), "{sddl}");
        }
        let users = format!("O:{USER}D:(A;;FA;;;BA)");
        assert!(!is_admin_owned(&users));
        assert!(!is_admin_owned("D:(A;;FA;;;BA)"));
    }

    #[test]
    fn d58_refused_is_said_only_when_windows_says_cancelled() {
        let cancelled = start_failure(&io::Error::from_raw_os_error(1223), "setup");
        let other = start_failure(&io::Error::from_raw_os_error(2), "setup");
        let undo = start_failure(&io::Error::from_raw_os_error(1223), "uninstall");

        assert!(
            cancelled.contains("ไม่อนุญาต") && cancelled.contains("ยังไม่มีอะไรถูกเปลี่ยน"),
            "{cancelled}"
        );
        assert!(
            !other.contains("ไม่อนุญาต") && other.contains("ยังไม่มีอะไรถูกเปลี่ยน"),
            "{other}"
        );
        assert!(
            !undo.contains("ยังไม่มีอะไรถูกเปลี่ยน") && undo.contains("รหัสผ่านที่เก็บไว้ถูกลบแล้ว"),
            "{undo}"
        );
        let late = late_failure("ไม่สำเร็จ: x");
        assert!(
            late.contains("บางส่วนอาจ") && late.contains("เลิกใช้"),
            "{late}"
        );
    }

    #[test]
    fn d58_setup_is_offered_only_for_what_it_mends() {
        use account::Readiness::*;

        assert!(setup_helps(&NotSetUp) && setup_helps(&FiltersGone));
        assert!(!setup_helps(&SecondaryLogonOff));
    }
}

#[cfg(test)]
mod round_two {
    use super::*;

    #[test]
    fn r2_a_refused_uninstall_removes_nothing_not_even_the_password() {
        let done = std::cell::RefCell::new(Vec::new());
        let note = |what| done.borrow_mut().push(what);
        let remove = || {
            note("remove");
            Ok(())
        };

        let refused = in_order(|| Err(io::Error::other("no")), || note("forget"), remove);
        assert!(refused.is_err() && done.borrow().is_empty());

        in_order(|| Ok(()), || note("forget"), remove).unwrap();
        assert_eq!(*done.borrow(), ["forget", "remove"]);
    }

    /// The advice must not send an unsafe copy, or a name not on PATH, into an administrator shell.
    #[test]
    fn d169_no_advice_names_a_program_that_is_not_on_path_or_runs_this_copy_elevated() {
        let late = late_failure("x");

        for text in [UNINSTALL_WAY, late.as_str()] {
            assert!(
                !text.contains("lite-code") && !text.contains("PowerShell"),
                "{text}"
            );
            assert!(text.contains("วิธีเลิกใช้"), "{text}");
        }
        // A copy of the folder would bring a swapped file along.
        let setup = unsafe_refusal("setup", r"C:\x");
        for text in [UNINSTALL_WAY, late.as_str(), setup.as_str()] {
            assert!(text.contains("ตัวติดตั้ง"), "{text}");
            assert!(!text.contains("คัดลอก") && !text.contains("ย้าย"), "{text}");
        }
        assert!(UNINSTALL_WAY.contains("build ใหม่ลงโฟลเดอร์ที่มีแต่ผู้ดูแลแก้ได้"));
        assert!(!UNINSTALL_WAY.contains("ผู้ใช้อื่น"), "the remedy only");
    }

    #[test]
    fn r2_every_refusal_speaks_of_its_own_step_and_says_nothing_changed() {
        let setup = unsafe_refusal("setup", r"C:\x");
        let undo = unsafe_refusal("uninstall", r"C:\x");

        assert!(setup.starts_with("ตั้งค่าจากตัวโปรแกรมนี้ไม่ได้"), "{setup}");
        assert!(
            undo.starts_with("เลิกใช้จากตัวโปรแกรมนี้ไม่ได้") && !undo.contains("ตั้งค่า"),
            "{undo}"
        );
        assert!(undo.ends_with(UNINSTALL_WAY), "{undo}");
        for text in [&setup, &undo] {
            assert!(
                text.contains("ยังไม่มีอะไรถูกเปลี่ยน") && text.contains(r"C:\x"),
                "{text}"
            );
        }
        let folder = not_started("uninstall", "โฟลเดอร์ x");
        assert!(
            folder.starts_with("เลิกใช้ไม่ได้") && folder.ends_with("ยังไม่มีอะไรถูกเปลี่ยน"),
            "{folder}"
        );
    }

    /// Security 60: the folders of a junction say nothing about the folders the file is in.
    #[test]
    fn r2_the_program_is_judged_and_started_by_its_real_path() {
        let temp = crate::store::tests::TempDir::new("junction");
        let (real, junction) = (temp.0.join("real"), temp.0.join("junction"));
        std::fs::create_dir(&real).unwrap();
        std::fs::write(real.join("lite-code.exe"), b"x").unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([&junction, &real])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");

        let through = real_path(&junction.join("lite-code.exe")).unwrap();

        std::fs::remove_dir(&junction).unwrap();
        assert_eq!(through, real_path(&real.join("lite-code.exe")).unwrap());
        assert!(
            !through.to_string_lossy().starts_with(r"\\?\"),
            "{through:?}"
        );
    }

    #[test]
    fn r2_setup_names_administrators_as_owner_of_the_folders_it_makes() {
        let made = shared_folders(USER_SID);

        assert_eq!(made[0].0, account::shared_folder().parent().unwrap());
        assert_eq!(made[1].0, account::shared_folder());
        assert!(
            made.iter().all(|(_, sddl)| sddl.starts_with("O:BA")),
            "{made:?}"
        );
        assert!(made[1].1.contains("D:P(") && made[1].1.contains(USER_SID));
    }

    const USER_SID: &str = "S-1-5-21-1-2-3-1001";

    /// An owner can only be named at creation by someone who may hold it, so the test names itself.
    #[test]
    fn r2_a_folder_is_made_with_the_owner_its_descriptor_names() {
        let temp = crate::store::tests::TempDir::new("owned");
        let folder = temp.0.join("made");
        let user = token::user_sid_text().unwrap();

        acl::create_folder(&folder, &format!("O:{user}")).unwrap();
        acl::create_folder(&folder, &format!("O:{user}")).unwrap();

        let sddl = read_sddl(&folder).unwrap();
        let (owner, dacl) = parts(&sddl).unwrap();
        assert!(owner == user || owner == "LA", "{sddl}");
        assert!(dacl.contains("(A;"), "it still inherits: {sddl}");
    }

    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut std::ffi::c_void;
        fn FreeLibrary(module: *mut std::ffi::c_void) -> i32;
    }

    /// In a process of its own: the limit it sets cannot be taken back.
    #[test]
    fn r2_the_admin_step_loads_dlls_from_system32_only() {
        let temp = crate::store::tests::TempDir::new("dlls");
        let system = std::env::var("SystemRoot").unwrap() + r"\System32\version.dll";
        std::fs::copy(system, temp.0.join("lc-probe.dll")).unwrap();

        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "--nocapture"])
            .arg("sandbox::windows::guard::round_two::r2_dll_probe")
            .current_dir(&temp.0)
            .output()
            .unwrap();

        let said = String::from_utf8_lossy(&child.stdout);
        assert!(said.contains("before true after false"), "{said}");
    }

    #[test]
    #[ignore = "run by the test above, in its own process"]
    fn r2_dll_probe() {
        let loads = || {
            let name = ffi::wide("lc-probe.dll");
            // SAFETY: the name is null-terminated; the module is freed at once.
            unsafe {
                let module = LoadLibraryW(name.as_ptr());
                !module.is_null() && FreeLibrary(module) != 0
            }
        };
        let before = loads();
        system_dlls_only().unwrap();
        println!("before {before} after {}", loads());
    }
}
