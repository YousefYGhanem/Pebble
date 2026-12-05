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
    }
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
pub fn menu(hwnd: HWND, update: Option<&str>) {
    let wide = |s: String| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let open = wide(t("m.tray.open", &[]));
        let settings = wide(t("m.tray.settings", &[]));
        let issue = wide("Report a problem…".into()); // shortcut: English only until the Native strings join en.json in M5
        let quit = wide(t("m.tray.quit", &[]));
        let restart = wide(t("m.tray.update", &[("version", update.unwrap_or_default())]));
        if update.is_some() {
            let _ = AppendMenuW(m, MF_STRING, UPDATE, PCWSTR(restart.as_ptr()));
            let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        }
        let _ = AppendMenuW(m, MF_STRING, OPEN, PCWSTR(open.as_ptr()));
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
