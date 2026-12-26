//! The one-click form of `lite-code sandbox setup` (D167): the page asks, core confirms in its own
//! box, and Windows then asks for administrator rights.
use crate::dialog;
use crate::fs::plain;
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;

/// Everything setup and the first command in a folder change on this machine, from
/// `sandbox/windows/{setup,account,wfp,project,scan}.rs`: the page and the question show the same.
pub const CHANGES: [(&str, &str); 9] = [
    ("บัญชี", "สร้างผู้ใช้ Windows ชื่อ LiteCodeSandbox รหัสผ่านสุ่มไม่หมดอายุ ซ่อนจากหน้าลงชื่อเข้าใช้ และห้ามเข้าใช้ผ่านเครือข่าย รีโมต งานตามเวลา และบริการ"),
    ("โฟลเดอร์ของผู้ใช้นี้", "สร้างโปรไฟล์ของผู้ใช้นี้ และเพิ่มสิทธิ์เขียนเฉพาะของกล่องลงบนโฟลเดอร์โปรไฟล์ทั้งหมด"),
    ("ข้อมูลที่เก็บ", "สร้าง LiteCode\\sandbox ใน ProgramData (ผู้ดูแลแก้ได้ทั้งหมด คุณแก้ได้ ผู้ใช้อื่นอ่านได้) และเก็บรหัสผ่านที่เข้ารหัสไว้ในข้อมูลแอปของคุณ"),
    ("โปรแกรมและไฟร์วอลล์", "ให้ผู้ใช้นี้อ่านและเปิดตัว Lite Code ได้ และเพิ่มกฎที่ปิดการต่อและรับเครือข่ายทุกทางของผู้ใช้นี้ (คงอยู่หลังรีสตาร์ต)"),
    ("สิทธิ์ในโปรเจกต์", "ครั้งแรกที่รันคำสั่งในโฟลเดอร์โปรเจกต์ ผู้ใช้นี้จะอ่านและแก้ทุกไฟล์ในโฟลเดอร์นั้นได้ และการเป็นเจ้าของไฟล์ในนั้นจะไม่ให้สิทธิ์เปลี่ยนสิทธิ์ของไฟล์อีก Lite Code จึงเพิ่มสิทธิ์เต็มให้บัญชีของคุณ (ถ้ายังไม่มี)"),
    ("ที่ล็อกไว้ในโปรเจกต์", "ผู้ใช้นี้เขียนสิ่งเหล่านี้ไม่ได้: .git, โฟลเดอร์ hooks, ไฟล์ตั้งค่าที่ git อ่านเพิ่ม และไฟล์ป้องกันที่มีอยู่แล้ว (เช่น .npmrc, .ssh และไฟล์กุญแจ) ยกเว้นส่วนของ .git ที่ git ต้องเขียน แต่เปลี่ยนชื่อหรือลบโฟลเดอร์ส่วนนั้นไม่ได้"),
    (".git/objects", "เพิ่มไฟล์ใหม่ได้ แต่แก้ไฟล์เดิมหรือลบและเปลี่ยนชื่อโฟลเดอร์ไม่ได้ สร้าง objects/info ถ้ายังไม่มี และห้ามเพิ่มของใน objects/info หรือเพิ่มโฟลเดอร์ใน refs"),
    ("ระหว่างรันคำสั่ง", "ไฟล์หรือโฟลเดอร์ชื่อต้องห้ามที่เกิดขึ้นใหม่ รวมถึงโปรแกรมหรือโฟลเดอร์ใหม่ที่ชั้นบนสุดของโปรเจกต์ซึ่งชื่อเหมือนคำสั่งของระบบ (เช่น git.exe) จะถูกเปลี่ยนชื่อเป็น .lite-code-quarantine-… (ไม่ลบ)"),
    ("ของรุ่นเก่า", "ถอดป้ายระดับความเชื่อถือต่ำที่ Lite Code รุ่นเก่าติดไว้บนโฟลเดอร์โปรเจกต์ ถ้ายังมี"),
];

/// The question core asks in its own box before Windows asks for administrator rights. Short, so
/// it fits a small screen; the whole list (`CHANGES`) is on the page behind it.
fn warning() -> String {
    "ตั้งค่ากล่องจำกัดสิทธิ์ของ Windows หรือไม่\n\n\
     • บัญชี: สร้างผู้ใช้ Windows ชื่อ LiteCodeSandbox\n\
     • ไฟร์วอลล์: ปิดเครือข่ายทุกทางของผู้ใช้นั้น\n\
     • สิทธิ์ไฟล์: เพิ่มและล็อกสิทธิ์ในตัวโปรแกรม ProgramData และโฟลเดอร์โปรเจกต์\n\
     รายละเอียดครบอยู่ในหน้านี้\n\n\
     Windows จะขอสิทธิ์ผู้ดูแลในขั้นถัดไป ถ้าคุณไม่ได้กดปุ่มตั้งค่าเอง ให้ตอบ No"
        .to_string()
}

pub const BUSY: &str = "กำลังตั้งค่าอยู่แล้ว — ตอบหน้าต่างที่เปิดค้างไว้ก่อน";

/// Changes this machine, so tests only ever hold a stand-in.
pub trait SandboxSetup {
    fn run(&self) -> Result<(), String>;
}

struct Elevated;

impl SandboxSetup for Elevated {
    fn run(&self) -> Result<(), String> {
        crate::sandbox::run_setup().map_err(|e| format!("ตั้งค่าไม่สำเร็จ: {e}"))
    }
}

/// `false` when the user said no; nothing was changed then.
fn set_up(setup: &dyn SandboxSetup, ask: impl FnOnce(&str) -> bool) -> Result<bool, String> {
    static RUNNING: Mutex<()> = Mutex::new(());
    let _only = RUNNING.try_lock().map_err(|_| BUSY)?;
    if !ask(&warning()) {
        return Ok(false);
    }
    setup.run().map(|()| true)
}

#[derive(Debug, Serialize)]
pub struct CommandLines {
    setup: String,
    uninstall: String,
}

/// What the page needs to offer setup, or to say why it does not.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupInfo {
    helps: bool,
    /// Why this copy of the program may not be run as administrator: no button and no command.
    refusal: Option<String>,
    /// How to take it all away again when this copy may not.
    uninstall_refusal: Option<String>,
    commands: Option<CommandLines>,
    changes: [(&'static str, &'static str); CHANGES.len()],
}

/// As typed into PowerShell, the terminal Windows opens.
fn command_lines(exe: &Path) -> CommandLines {
    // PowerShell ends a quoted string at any of these.
    let mut quoted = plain(exe);
    for quote in ["'", "\u{2018}", "\u{2019}", "\u{201a}", "\u{201b}"] {
        quoted = quoted.replace(quote, &quote.repeat(2));
    }
    let exe = quoted;
    CommandLines {
        setup: format!("& '{exe}' sandbox setup"),
        uninstall: format!("& '{exe}' sandbox uninstall"),
    }
}

/// `None` where there is no setup to run (only Windows has one).
#[tauri::command(async)]
pub fn sandbox_setup_info() -> Option<SetupInfo> {
    let exe = crate::sandbox::program().ok()?;
    let refusal = crate::sandbox::refusal_of("setup");
    cfg!(windows).then(|| SetupInfo {
        helps: crate::sandbox::setup_helps(),
        commands: refusal.is_none().then(|| command_lines(&exe)),
        refusal,
        uninstall_refusal: crate::sandbox::uninstall_way(),
        changes: CHANGES,
    })
}

/// No argument: the web view chooses nothing about what runs with administrator rights.
#[tauri::command]
pub async fn sandbox_setup(app: tauri::AppHandle) -> Result<bool, String> {
    if let Some(refusal) = crate::sandbox::refusal_of("setup") {
        return Err(refusal);
    }
    let owner = crate::data::window_of(&app);
    let done = tauri::async_runtime::spawn_blocking(move || {
        dialog::with_question(owner, dialog::ALREADY_ASKING.into(), |ask| {
            set_up(&Elevated, |text| ask(text))
        })
    });
    done.await.map_err(|_| "tool_failed")?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct Fake(Cell<u32>);

    impl SandboxSetup for Fake {
        fn run(&self) -> Result<(), String> {
            self.0.set(self.0.get() + 1);
            Ok(())
        }
    }

    /// One test: the two halves share the one-at-a-time lock.
    #[test]
    fn d3_setup_runs_only_after_yes_and_one_at_a_time() {
        let fake = Fake::default();

        assert_eq!(set_up(&fake, |_| false), Ok(false));
        assert_eq!(fake.0.get(), 0);
        let mut second = None;
        let first = set_up(&fake, |_| {
            second = Some(set_up(&fake, |_| true));
            true
        });
        assert_eq!((first, second), (Ok(true), Some(Err(BUSY.to_string()))));
        assert_eq!(fake.0.get(), 1);
    }

    #[test]
    fn d3_the_command_names_the_running_program_and_quotes_it() {
        let lines = command_lines(Path::new(r"\\?\C:\Users\O'Brien\lite code.exe"));

        assert_eq!(
            lines.setup,
            r"& 'C:\Users\O''Brien\lite code.exe' sandbox setup"
        );
        assert!(lines.uninstall.ends_with("' sandbox uninstall"));
    }

    #[test]
    fn r2_the_question_is_short_and_names_the_account_the_firewall_and_permissions() {
        let asked = warning();

        let lines: Vec<&str> = asked.lines().collect();
        assert!(lines.len() <= 10, "{asked}");
        assert!(
            lines.iter().all(|line| line.chars().count() <= 110),
            "{asked}"
        );
        for part in [
            "บัญชี",
            "LiteCodeSandbox",
            "ไฟร์วอลล์",
            "สิทธิ์ไฟล์",
            "รายละเอียดครบอยู่ในหน้านี้",
            "No",
        ] {
            assert!(asked.contains(part), "{part}: {asked}");
        }
    }

    #[test]
    fn d169_the_list_names_every_change() {
        let all: String = CHANGES.iter().map(|c| c.1).collect();

        for part in [
            ".git",
            "objects",
            "refs",
            "hooks",
            "โปรไฟล์",
            "เจ้าของ",
            "quarantine",
            ".npmrc, .ssh",
            "git.exe",
        ] {
            assert!(all.contains(part), "{part}");
        }
    }

    #[test]
    fn s56_every_quote_powershell_knows_is_doubled() {
        let lines = command_lines(Path::new("C:\\a'b\u{2018}c\u{2019}d\u{201a}e\u{201b}f.exe"));

        assert_eq!(
            lines.setup,
            "& 'C:\\a''b\u{2018}\u{2018}c\u{2019}\u{2019}d\u{201a}\u{201a}e\u{201b}\u{201b}f.exe' sandbox setup"
        );
    }
}
