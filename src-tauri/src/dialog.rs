//! Native message boxes: what is asked or told here is out of the web view's reach.

/// One question at a time: the web view cannot bury the user in dialogs until one gets a Yes.
static ASKING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Said when a second window of ours is asked for.
pub const ALREADY_ASKING: &str = "มีหน้าต่างของ Lite Code เปิดค้างอยู่ — ตอบหรือปิดหน้าต่างนั้นก่อน แล้วลองใหม่";

/// `confirm_over`, answered "no" while another such question is open.
pub fn ask_one(owner: isize, text: &str) -> bool {
    one_question(|| confirm_over(owner, text)).unwrap_or(false)
}

/// Runs `work`, whose question goes through the closure it is given. A question that cannot be
/// shown, another being open, ends in `busy` and not in a "no" nobody gave.
pub fn with_question<T, E>(
    owner: isize,
    busy: E,
    work: impl FnOnce(&mut dyn FnMut(&str) -> bool) -> Result<T, E>,
) -> Result<T, E> {
    let mut is_unshown = false;
    let done = work(&mut |text| {
        let answer = one_question(|| confirm_over(owner, text));
        is_unshown |= answer.is_none();
        answer.unwrap_or(false)
    });
    match is_unshown {
        true => Err(busy),
        false => done,
    }
}

/// `None` when another question is open.
fn one_question(ask: impl FnOnce() -> bool) -> Option<bool> {
    let _only = ASKING.try_lock().ok()?;
    Some(ask())
}

/// `true` only on an explicit Yes; No is the default button.
#[cfg(windows)]
pub fn confirm_over(owner: isize, text: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
    };
    let style = MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST;
    show(owner, text, style) == IDYES
}

#[cfg(windows)]
pub fn error(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK};
    show(0, text, MB_OK | MB_ICONERROR);
}

/// Runs its own message loop on the calling thread and returns when the user answers.
#[cfg(windows)]
fn show(owner: isize, text: &str, style: u32) -> i32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (text, title) = (wide(text), wide("Lite Code"));
    // SAFETY: both strings are NUL-terminated and live until the call returns.
    unsafe { MessageBoxW(owner as _, text.as_ptr(), title.as_ptr(), style) }
}

#[cfg(not(windows))]
pub fn confirm_over(_owner: isize, _text: &str) -> bool {
    false
}

#[cfg(not(windows))]
pub fn error(text: &str) {
    eprintln!("{text}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d13_every_question_of_the_apps_commands_belongs_to_its_window() {
        let sources = [
            include_str!("tools/command.rs"),
            include_str!("providers/commands.rs"),
            include_str!("sandbox_setup.rs"),
        ];

        for source in sources {
            assert!(!source.contains("ask_one(0") && !source.contains("_over(0"));
        }
    }

    /// One test: the two halves share the one-question lock. While it is held no box is drawn.
    #[test]
    fn fr_exec_17_s7_a_second_question_is_not_shown_and_not_taken_for_a_no() {
        let (mut second, mut done) = (None, None);

        let first = one_question(|| {
            second = Some(one_question(|| true));
            done = Some(with_question(0, "busy", |ask| Ok(ask("x"))));
            true
        });

        assert_eq!((first, second), (Some(true), Some(None)));
        assert_eq!(done, Some(Err("busy")));
    }
}
