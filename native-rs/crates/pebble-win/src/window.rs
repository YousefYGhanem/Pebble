// Windows on screen (native/Windows.cs): listing app windows, bringing one to the front, typing into it (Input.cs).
use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, LPARAM, POINT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY, VK_MENU, VK_RETURN,
    VK_SHIFT, keybd_event,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GA_ROOT, GW_OWNER, GWL_EXSTYLE, GetAncestor, GetCursorPos, GetForegroundWindow, GetWindow, GetWindowLongPtrW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, SW_MINIMIZE, WindowFromPoint, SW_RESTORE, SetForegroundWindow, ShowWindow, WS_EX_TOOLWINDOW,
};
use windows::core::BOOL;

#[derive(Clone, Debug, PartialEq)]
pub struct Win { pub hwnd: isize, pub pid: u32, pub process: String, pub title: String }

fn hwnd(h: isize) -> HWND { HWND(h as *mut c_void) }

/// Every top-level window, in z-order (topmost first).
pub(crate) fn top_windows() -> Vec<HWND> {
    unsafe extern "system" fn add(h: HWND, out: LPARAM) -> BOOL {
        unsafe { (*(out.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut out = Vec::new();
    unsafe { let _ = EnumWindows(Some(add), LPARAM(&mut out as *mut Vec<HWND> as isize)); }
    out
}

pub(crate) fn pid_of(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

fn title(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// A real app window: visible, not cloaked (hidden UWP), not a tool window, no owner.
pub(crate) fn is_app_window(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) { return false }
        if GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as isize != 0 { return false }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut c_void, 4).is_err() || cloaked == 0
    }
}

/// Brings a window to the front (restored if minimised); hwnd 0: the main window of pid.
/// Windows only lets the app in front hand over the foreground: a quick Alt tap lifts that lock, and minimise +
/// restore is the last resort.
pub fn focus(hwnd_: isize, pid: u32) -> bool {
    let mut h = hwnd(hwnd_);
    if h.is_invalid() || !unsafe { IsWindow(Some(h)) }.as_bool() {
        match crate::process::window_of_tree(pid, false) { Some((_, w)) => h = hwnd(w), None => return false }
    }
    unsafe {
        let front = || GetForegroundWindow() == h;
        if IsIconic(h).as_bool() { let _ = ShowWindow(h, SW_RESTORE); }
        if SetForegroundWindow(h).as_bool() && front() { return true }
        keybd_event(VK_MENU.0 as u8, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        let _ = SetForegroundWindow(h);
        let _ = BringWindowToTop(h);
        if front() { return true }
        let _ = ShowWindow(h, SW_MINIMIZE);
        let _ = ShowWindow(h, SW_RESTORE);
        front()
    }
}

/// Visible top-level windows with a title.
pub fn list() -> Vec<Win> {
    top_windows().into_iter().filter(|h| is_app_window(*h)).filter_map(|h| {
        let title = title(h);
        if title.is_empty() { return None }
        let pid = pid_of(h);
        Some(Win { hwnd: h.0 as isize, pid, process: crate::process::name_of(pid).unwrap_or_default(), title })
    }).collect()
}

/// The app window under the mouse (the top-level root of WindowFromPoint), None for the desktop, the taskbar or nothing.
pub fn under_mouse() -> Option<Win> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p).ok()? };
    let h = unsafe { GetAncestor(WindowFromPoint(p), GA_ROOT) };
    if h.is_invalid() || !is_app_window(h) { return None }
    let pid = pid_of(h);
    Some(Win { hwnd: h.0 as isize, pid, process: crate::process::name_of(pid).unwrap_or_default(), title: title(h) })
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() } } }
}

fn unit(u: u16, up: bool) -> INPUT {
    let flags = if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: u, dwFlags: flags, ..Default::default() } } }
}

/// The key presses for text: Unicode units (any language), a line break as Shift+Enter (in chat apps Enter sends),
/// then the final Enter.
fn keys(text: &str) -> Vec<Vec<INPUT>> {
    let mut batches = Vec::new();
    for (i, line) in text.replace('\r', "").split('\n').enumerate() {
        if i > 0 { batches.push(vec![key(VK_SHIFT, false), key(VK_RETURN, false), key(VK_RETURN, true), key(VK_SHIFT, true)]) }
        let b: Vec<INPUT> = line.encode_utf16().flat_map(|u| [unit(u, false), unit(u, true)]).collect();
        if !b.is_empty() { batches.push(b) }
    }
    batches.push(vec![key(VK_RETURN, false), key(VK_RETURN, true)]);
    batches
}

/// Types text into that window (focus, then the keys, then Enter), as native's window.type does.
/// Nothing is typed unless that program is in front.
pub fn type_text(hwnd_: isize, pid: u32, text: &str) -> Result<(), String> {
    focus(hwnd_, pid);
    std::thread::sleep(std::time::Duration::from_millis(150));
    if pid_of(unsafe { GetForegroundWindow() }) != pid { return Err("the terminal is not in front: nothing typed".into()) }
    for b in keys(text) {
        if unsafe { SendInput(&b, size_of::<INPUT>() as i32) } as usize != b.len() { return Err("typing was blocked".into()) }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_for_lines_and_enter() {
        let b = keys("hé\r\nx");
        assert_eq!(b.len(), 4, "line, Shift+Enter, line, Enter");
        assert_eq!(b[0].len(), 4);
        assert_eq!(unsafe { b[0][2].Anonymous.ki.wScan }, 'é' as u16);
        assert_eq!(unsafe { b[1][0].Anonymous.ki.wVk }, VK_SHIFT);
        assert_eq!(unsafe { b[3][0].Anonymous.ki.wVk }, VK_RETURN);
        assert_eq!(keys("😀")[0].len(), 4, "a surrogate pair is two units");
        assert_eq!(keys("").len(), 1, "just Enter");
    }

    #[test]
    fn under_mouse_runs() { let _ = under_mouse(); }

    #[test]
    fn list_live() {
        let all = list();
        assert!(!all.is_empty());
        assert!(all.iter().all(|w| !w.title.is_empty() && w.pid != 0 && w.hwnd != 0));
    }

    #[test]
    #[ignore = "moves focus: run by hand"]
    fn focus_manual() {
        // brings the first listed window that isn't the console running this test to the front
        let me = crate::process::ancestors(std::process::id());
        let w = list().into_iter().find(|w| !me.contains(&w.pid)).expect("another window");
        assert!(focus(w.hwnd, w.pid), "{w:?}");
    }

    #[test]
    #[ignore = "types into a window: open Notepad first, then run by hand"]
    fn type_manual() {
        let w = list().into_iter().find(|w| w.process.eq_ignore_ascii_case("notepad")).expect("an open Notepad");
        type_text(w.hwnd, w.pid, "hello from pebble-win\nsecond line é 😀").unwrap();
    }
}
