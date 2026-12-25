//! Native message boxes: what is asked or told here is out of the web view's reach.

/// One question at a time: the web view cannot bury the user in dialogs until one gets a Yes.
static ASKING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// `confirm_over`, answered "no" while another such question is open.
pub fn ask_one(owner: isize, text: &str) -> bool {
    one_question(|| confirm_over(owner, text))
}

fn one_question(ask: impl FnOnce() -> bool) -> bool {
    let Ok(_only) = ASKING.try_lock() else {
        return false;
    };
    ask()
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
    fn fr_exec_17_s7_a_second_question_is_not_shown_while_one_is_open() {
        let mut second = None;

        let first = one_question(|| {
            second = Some(one_question(|| true));
            true
        });

        assert_eq!((first, second), (true, Some(false)));
    }
}
