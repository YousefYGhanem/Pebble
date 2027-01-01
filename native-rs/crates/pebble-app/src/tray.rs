// The tray icon (app/main/tray.ts): a click opens or closes the island, the menu has the rest. Its tooltip says what
// goes on. Messages come back to the island window as WM_TRAY; menu picks as WM_COMMAND with the item's id.
use pebble_core::t;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

pub const WM_TRAY: u32 = WM_APP + 1;
pub const OPEN: usize = 1;
pub const ISSUE: usize = 2;
pub const QUIT: usize = 3;
pub const UPDATE: usize = 4;
pub const SETTINGS: usize = 5;
pub const TUCK: usize = 6;
pub const TOASTS: usize = 7;
pub const SOUNDS: usize = 8;

fn copy(dst: &mut [u16], s: &str) {
    let n = dst.len() - 1;
    for (d, c) in dst.iter_mut().zip(s.encode_utf16().take(n).chain(std::iter::once(0))) { *d = c; }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1, ..Default::default() }
}

/// icon: "lavender", "cream" or "graphite" (Settings → General)
pub fn add(hwnd: HWND, icon: &str, tip: &str) {
    unsafe {
        let hicon = crate::icon::app_icon(icon, GetSystemMetrics(SM_CXSMICON));
        let mut d = data(hwnd);
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        d.uCallbackMessage = WM_TRAY;
        d.hIcon = hicon;
        copy(&mut d.szTip, tip);
        let _ = Shell_NotifyIconW(NIM_ADD, &d);
        d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        let _ = Shell_NotifyIconW(NIM_SETVERSION, &d);
        let _ = DestroyIcon(hicon); // the shell keeps its own copy (adding again after Explorer restarts must not leak)
    }
}

/// The message Explorer sends every window when the taskbar comes back (explorer.exe restarted): the icon is gone
/// then and is added again.
pub fn taskbar_created() -> u32 {
    static ID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ID.get_or_init(|| unsafe { RegisterWindowMessageW(windows::core::w!("TaskbarCreated")) })
}

/// The tray icon follows Settings → General → App icon.
pub fn set_icon(hwnd: HWND, icon: &str) {
    unsafe {
        let hicon = crate::icon::app_icon(icon, GetSystemMetrics(SM_CXSMICON));
        let mut d = data(hwnd);
        d.uFlags = NIF_ICON;
        d.hIcon = hicon;
        let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        let _ = DestroyIcon(hicon); // the shell keeps its own copy
    }
}

/// The tooltip: "Pebble Native (beta) · 2 working · 1 needs you · tucked away" (app/main/index.ts updateTrayStatus).
pub fn tip(working: usize, asks: usize, tucked: bool) -> String {
    let mut parts = vec!["Pebble Native (beta)".to_string()];
    if working > 0 { parts.push(t("m.tray.working", &[("n", &working.to_string())])); }
    if asks > 0 { parts.push(t("m.tray.asks", &[("n", &asks.to_string())])); }
    if tucked { parts.push(t("m.tray.isTucked", &[])); }
    parts.join(" \u{b7} ")
}

pub fn set_tip(hwnd: HWND, tip: &str) {
    let mut d = data(hwnd);
    d.uFlags = NIF_TIP | NIF_SHOWTIP;
    copy(&mut d.szTip, tip);
    unsafe { let _ = Shell_NotifyIconW(NIM_MODIFY, &d); }
}

/// A one-off notice from the tray (Windows shows it as a notification).
pub fn notice(hwnd: HWND, title: &str, text: &str) {
    let mut d = data(hwnd);
    d.uFlags = NIF_INFO;
    d.dwInfoFlags = NIIF_INFO;
    copy(&mut d.szInfoTitle, title);
    copy(&mut d.szInfo, text);
    unsafe { let _ = Shell_NotifyIconW(NIM_MODIFY, &d); }
}

pub fn remove(hwnd: HWND) { unsafe { let _ = Shell_NotifyIconW(NIM_DELETE, &data(hwnd)); } }

/// The menu, at the mouse; an update waiting comes first ("Restart to update to …").
/// tucked, notifications and sounds show as checkmarks.
pub fn menu(hwnd: HWND, update: Option<&str>, tucked: bool, toasts: bool, sound: bool) {
    let wide = |s: String| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let open = wide(t("m.tray.open", &[]));
        let settings = wide(t("m.tray.settings", &[]));
        let (tuck, notif, sounds) = (wide(t("m.tray.tucked", &[])), wide(t("m.tray.notifications", &[])), wide(t("m.tray.sounds", &[])));
        let checked = |on: bool| if on { MF_STRING | MF_CHECKED } else { MF_STRING };
        let issue = wide(t("m.tray.report", &[]));
        let quit = wide(t("m.tray.quit", &[]));
        let restart = wide(t("m.tray.update", &[("version", update.unwrap_or_default())]));
        if update.is_some() {
            let _ = AppendMenuW(m, MF_STRING, UPDATE, PCWSTR(restart.as_ptr()));
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        }
        let _ = AppendMenuW(m, MF_STRING, OPEN, PCWSTR(open.as_ptr()));
        let _ = AppendMenuW(m, checked(tucked), TUCK, PCWSTR(tuck.as_ptr()));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(m, checked(toasts), TOASTS, PCWSTR(notif.as_ptr()));
        let _ = AppendMenuW(m, checked(sound), SOUNDS, PCWSTR(sounds.as_ptr()));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(m, MF_STRING, SETTINGS, PCWSTR(settings.as_ptr()));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(m, MF_STRING, ISSUE, PCWSTR(issue.as_ptr()));
        let _ = AppendMenuW(m, MF_STRING, QUIT, PCWSTR(quit.as_ptr()));
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(hwnd); // so the menu closes when you click elsewhere
        let _ = TrackPopupMenu(m, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, p.x, p.y, None, hwnd, None);
        let _ = DestroyMenu(m);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_tooltip_says_what_goes_on() {
        assert_eq!(super::tip(0, 0, false), "Pebble Native (beta)");
        assert_eq!(super::tip(2, 1, true), "Pebble Native (beta) \u{b7} 2 working \u{b7} 1 needs you \u{b7} tucked away");
        assert_eq!(super::tip(1, 0, false), "Pebble Native (beta) \u{b7} 1 working");
    }
}
