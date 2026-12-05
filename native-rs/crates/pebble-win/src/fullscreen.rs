// Game mode (app/main/fullscreen.ts): is something running full screen on a display — a game, a video, a
// presentation. The window in front counts when it covers its whole display (borderless and exclusive full screen
// both do); the desktop, the taskbar and our own windows never count. Cheap: fine to poll a few times a second.
use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, IsZoomed, WS_CAPTION};

/// The desktop and the taskbars: in front, they are not a full-screen app.
const SHELL: [&str; 4] = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

/// True when the window covers the whole display (2 px slack, as the Electron app).
pub fn covers(win: RECT, display: RECT) -> bool {
    let slack = 2;
    win.left <= display.left + slack && win.top <= display.top + slack && win.right >= display.right - slack && win.bottom >= display.bottom - slack
}

fn class(h: HWND) -> String {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// The display a full-screen window is on, if the window in front is one.
fn fullscreen_monitor() -> Option<HMONITOR> {
    // SAFETY: plain reads of the window in front; a window that closes meanwhile only fails them
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() || SHELL.contains(&class(h).as_str()) || crate::window::pid_of(h) == GetCurrentProcessId() { return None }
        // a maximised ordinary window (title bar kept) fills the screen with the taskbar hidden, but is not full screen
        let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        if IsZoomed(h).as_bool() && style & WS_CAPTION.0 == WS_CAPTION.0 { return None }
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).ok()?;
        let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(mon, &mut info).as_bool() { return None }
        covers(r, info.rcMonitor).then_some(mon)
    }
}

/// Something runs full screen on this display.
pub fn fullscreen_on(monitor: HMONITOR) -> bool {
    fullscreen_monitor() == Some(monitor)
}

/// Something runs full screen on the display this window (the island) is on.
pub fn fullscreen_near(hwnd: isize) -> bool {
    // SAFETY: MonitorFromWindow accepts any handle and falls back to the nearest display
    fullscreen_on(unsafe { MonitorFromWindow(HWND(hwnd as *mut c_void), MONITOR_DEFAULTTONEAREST) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT { RECT { left, top, right, bottom } }

    #[test]
    fn covering_the_display() {
        let display = r(1920, 0, 3840, 1080);
        assert!(covers(r(1920, 0, 3840, 1080), display));
        assert!(covers(r(1919, -1, 3841, 1081), display), "within the slack");
        assert!(!covers(r(1920, 0, 3840, 1040), display), "the taskbar still shows");
        assert!(!covers(r(0, 0, 1920, 1080), display), "another display");
    }

    #[test]
    #[ignore = "prints whether something is full screen now"]
    fn live() {
        let front = fullscreen_monitor();
        println!("full screen: {} (window in front covers its display: {:?})", front.is_some(), front.map(|m| m.0));
    }
}
