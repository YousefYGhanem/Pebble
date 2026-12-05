// Global shortcuts: Electron accelerators ("Control+Alt+Y", "CommandOrControl+Shift+Space") as RegisterHotKey wants
// them. WM_HOTKEY's wparam is the id.
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub const TOGGLE: i32 = 1;
pub const TUCK: i32 = 2;
pub const ALLOW: i32 = 3;
pub const DENY: i32 = 4;
pub const MIC: i32 = 5;
pub const BUDDY: i32 = 6;
pub const VOICE: i32 = 7;
pub const QUICK: i32 = 8;
pub const STRIP: i32 = 9;

/// (modifiers, virtual key), or None for something RegisterHotKey can't take.
pub fn parse(accel: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut mods = MOD_NOREPEAT;
    let mut key = None;
    for part in accel.split('+').map(str::trim) {
        let p = part.to_ascii_lowercase();
        match p.as_str() {
            "control" | "ctrl" | "commandorcontrol" | "cmdorctrl" | "command" | "cmd" => mods |= MOD_CONTROL,
            "alt" | "option" | "altgr" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "super" | "meta" | "win" => mods |= MOD_WIN,
            "" => key = Some(0xBB), // "Control+Alt++" split leaves an empty part: the plus key
            _ => key = Some(vk(&p)?),
        }
    }
    let k = key?;
    if mods == MOD_NOREPEAT && !(0x70..=0x87).contains(&k) { return None } // a bare letter would eat typing; F-keys are fine
    Some((mods, k))
}

fn vk(k: &str) -> Option<u32> {
    let b = k.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_alphanumeric()) { return Some(b[0].to_ascii_uppercase() as u32) }
    if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) && (1..=24).contains(&n) { return Some(0x6F + n) }
    Some(match k {
        "space" => 0x20, "enter" | "return" => 0x0D, "tab" => 0x09, "esc" | "escape" => 0x1B, "backspace" => 0x08,
        "delete" | "del" => 0x2E, "insert" => 0x2D, "home" => 0x24, "end" => 0x23, "pageup" => 0x21, "pagedown" => 0x22,
        "up" => 0x26, "down" => 0x28, "left" => 0x25, "right" => 0x27, "plus" | "=" => 0xBB, "-" => 0xBD, "," => 0xBC,
        "." => 0xBE, "/" => 0xBF, "`" => 0xC0, ";" => 0xBA, "'" => 0xDE, "[" => 0xDB, "]" => 0xDD, "\\" => 0xDC,
        _ => return None,
    })
}

/// (Re)binds id to accel; false when the shortcut is malformed or another app holds it. Empty: unbound.
pub fn bind(hwnd: HWND, id: i32, accel: &str) -> bool {
    unsafe { let _ = UnregisterHotKey(Some(hwnd), id); }
    if accel.is_empty() { return true }
    let Some((mods, k)) = parse(accel) else { return false };
    unsafe { RegisterHotKey(Some(hwnd), id, mods, k).is_ok() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accelerators() {
        assert_eq!(parse("Control+Alt+Y"), Some((MOD_NOREPEAT | MOD_CONTROL | MOD_ALT, b'Y' as u32)));
        assert_eq!(parse("CommandOrControl+Shift+Space"), Some((MOD_NOREPEAT | MOD_CONTROL | MOD_SHIFT, 0x20)));
        assert_eq!(parse("Alt+F12"), Some((MOD_NOREPEAT | MOD_ALT, 0x7B)));
        assert_eq!(parse("F9"), Some((MOD_NOREPEAT, 0x78)));
        assert_eq!(parse("Y"), None);
        assert_eq!(parse("Control+Nope"), None);
        assert_eq!(parse("Control+Alt"), None);
    }
}
