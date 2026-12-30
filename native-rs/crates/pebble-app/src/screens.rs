// Which screen the island lives on, and where along its top (app/main/island.ts): the chosen screen while it is
// connected, else Windows' main one; left, middle or right, the window touching that edge so the open island still fits.
use pebble_core::t;
use pebble_core::settings::{Display, Settings};
use windows::Win32::Foundation::{LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::core::BOOL;

pub struct Screen {
    /// the number in Windows' name for it (\\.\DISPLAY2 → 2): stable while the screen stays plugged into the same port
    pub id: i64,
    pub work: RECT,
    pub mon: HMONITOR,
    pub primary: bool,
}

impl Screen {
    pub fn label(&self) -> String {
        let (w, h) = (self.work.right - self.work.left, self.work.bottom - self.work.top);
        let size = format!("{w}×{h}");
        let name = t("island.screenN", &[("n", &self.id.to_string()), ("size", &size)]);
        if self.primary { format!("{name} · {}", t("island.mainScreen", &[])) } else { name }
    }
}

pub fn all() -> Vec<Screen> {
    unsafe extern "system" fn each(mon: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
        let list = unsafe { &mut *(out.0 as *mut Vec<Screen>) };
        let mut mi = MONITORINFOEXW { monitorInfo: MONITORINFO { cbSize: size_of::<MONITORINFOEXW>() as u32, ..Default::default() }, ..Default::default() };
        if unsafe { GetMonitorInfoW(mon, &mut mi.monitorInfo) }.as_bool() {
            let name = String::from_utf16_lossy(&mi.szDevice).trim_end_matches('\0').to_string();
            list.push(Screen { id: device_number(&name).unwrap_or(list.len() as i64 + 1), work: mi.monitorInfo.rcWork, mon, primary: mi.monitorInfo.dwFlags & 1 != 0 });
        }
        true.into()
    }
    let mut list: Vec<Screen> = vec![];
    unsafe { let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut list as *mut _ as isize)); }
    list.sort_by_key(|s| s.id);
    list
}

/// \\.\DISPLAY12 → 12
fn device_number(name: &str) -> Option<i64> {
    let digits: String = name.chars().rev().take_while(char::is_ascii_digit).collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse().ok()
}

/// The screen to use: the chosen one if it is there, else the main one (else the first).
fn pick(want: &Display, ids: &[(i64, bool)]) -> Option<usize> {
    let chosen = match want { Display::Id(id) => ids.iter().position(|(i, _)| i == id), Display::Named(_) => None };
    chosen.or_else(|| ids.iter().position(|(_, main)| *main)).or((!ids.is_empty()).then_some(0))
}

/// The window's left edge in a work area `left..right` for a window w wide.
fn x_for(position: &str, left: i32, right: i32, w: i32) -> i32 {
    let free = right - left - w;
    match position { "left" => left, "right" => left + free, _ => left + free / 2 }
}

/// Where the island window goes (top-left, in pixels), that screen's scale, and the window's size in pixels.
pub fn placement(s: &Settings, width_app: f32, height_app: f32) -> (POINT, f32, u32, u32) {
    let screens = all();
    let ids: Vec<(i64, bool)> = screens.iter().map(|s| (s.id, s.primary)).collect();
    let Some(sc) = pick(&s.island.display, &ids).map(|i| &screens[i]) else {
        return (POINT::default(), 1.0, width_app as u32, height_app as u32);
    };
    let (mut dx, mut dy) = (96, 96);
    unsafe { let _ = GetDpiForMonitor(sc.mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy); }
    let scale = dx as f32 / 96.0;
    let (w, h) = ((width_app * scale).round() as u32, (height_app * scale).round() as u32);
    (POINT { x: x_for(&s.island.position, sc.work.left, sc.work.right, w as i32), y: sc.work.top }, scale, w, h)
}

/// For Settings → Island → Screen: (id, label), when there is more than one.
pub fn choices() -> Vec<(i64, String)> { all().iter().map(|s| (s.id, s.label())).collect() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_is_named_by_its_device_number() {
        assert_eq!(device_number(r"\\.\DISPLAY2"), Some(2));
        assert_eq!(device_number(r"\\.\DISPLAY12"), Some(12));
        assert_eq!(device_number("X"), None);
    }

    #[test]
    fn the_chosen_screen_while_connected_else_the_main_one() {
        let ids = [(1, false), (2, true), (3, false)];
        assert_eq!(pick(&Display::Id(3), &ids), Some(2));
        assert_eq!(pick(&Display::Id(9), &ids), Some(1), "unplugged: main");
        assert_eq!(pick(&Display::Named("main".into()), &ids), Some(1));
        assert_eq!(pick(&Display::Named("main".into()), &[]), None);
    }

    #[test]
    fn left_middle_right_keep_the_window_on_screen() {
        assert_eq!(x_for("left", 100, 1100, 400), 100);
        assert_eq!(x_for("center", 100, 1100, 400), 400);
        assert_eq!(x_for("right", 100, 1100, 400), 700);
    }
}
