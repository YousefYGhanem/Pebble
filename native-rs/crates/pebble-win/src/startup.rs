// Start with Windows: a value under HKCU\...\Run (no admin needed), "Pebble Native" → this exe, quoted. The Microsoft
// Store version has the startup task of its manifest instead: a package's registry is private.
use pebble_core::store::is_store;
use std::path::Path;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::*;
use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::core::{HSTRING, PCWSTR, w};

const KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("Pebble Native");

/// The Run value: the exe's path in quotes (a path with spaces would otherwise break).
fn command(exe: &Path) -> String { format!("\"{}\"", exe.display()) }

/// TaskId in installer/AppxManifest.xml
fn task() -> windows::core::Result<StartupTask> { StartupTask::GetAsync(&HSTRING::from("PebbleNative"))?.join() }
fn enabled(s: StartupTaskState) -> bool { s == StartupTaskState::Enabled || s == StartupTaskState::EnabledByPolicy }

/// Store only: you (or a policy) switched it off in Windows, and only you can switch it back on there.
pub fn blocked() -> bool {
    is_store() && task().and_then(|t| t.State()).is_ok_and(|s| s == StartupTaskState::DisabledByUser || s == StartupTaskState::DisabledByPolicy)
}

fn set_task(on: bool) -> Result<(), String> {
    let t = task().map_err(|e| e.message())?;
    if !on { return t.Disable().map_err(|e| e.message()) }
    let s = t.RequestEnableAsync().and_then(|op| op.join()).map_err(|e| e.message())?;
    if enabled(s) { Ok(()) } else { Err(pebble_core::t("nat.startupBlocked", &[])) }
}

pub fn set(on: bool) -> Result<(), String> {
    if is_store() { return set_task(on) }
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
    if is_store() { return task().and_then(|t| t.State()).is_ok_and(enabled) }
    unsafe { RegGetValueW(HKEY_CURRENT_USER, KEY, NAME, RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_command_is_quoted() {
        assert_eq!(super::command(std::path::Path::new(r"C:\Program Files\Pebble Native\PebbleNative.exe")), r#""C:\Program Files\Pebble Native\PebbleNative.exe""#);
    }
}
