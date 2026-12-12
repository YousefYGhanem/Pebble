// Start with Windows: a value under HKCU\...\Run (no admin needed), "Pebble Native" → this exe, quoted.
use std::path::Path;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::*;
use windows::core::{PCWSTR, w};

const KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("Pebble Native");

/// The Run value: the exe's path in quotes (a path with spaces would otherwise break).
fn command(exe: &Path) -> String { format!("\"{}\"", exe.display()) }

pub fn set(on: bool) -> Result<(), String> {
    let err = if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let v: Vec<u16> = command(&exe).encode_utf16().chain([0]).collect();
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, KEY, NAME, REG_SZ.0, Some(v.as_ptr().cast()), (v.len() * 2) as u32) }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, NAME) }
    };
    // switching off when it was never on is fine
    if err == ERROR_SUCCESS || (!on && err == ERROR_FILE_NOT_FOUND) { Ok(()) } else { Err(format!("registry error {}", err.0)) }
}

/// Whether the Run value is missing or starts this exe: another copy's value (a dev build, a second data folder) is
/// left alone at start.
pub fn ours_or_none() -> bool {
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, KEY, NAME, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr().cast()), Some(&mut len)) };
    if r == ERROR_FILE_NOT_FOUND { return true }
    if r != ERROR_SUCCESS { return false }
    let stored = String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]);
    std::env::current_exe().is_ok_and(|exe| stored.eq_ignore_ascii_case(&command(&exe)))
}

pub fn is_on() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, KEY, NAME, RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_command_is_quoted() {
        assert_eq!(super::command(std::path::Path::new(r"C:\Program Files\Pebble Native\PebbleNative.exe")), r#""C:\Program Files\Pebble Native\PebbleNative.exe""#);
    }
}
