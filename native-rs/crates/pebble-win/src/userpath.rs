// `pebble` on the command line: the install folder joins the user's PATH (HKCU\Environment, no admin). The installer
// runs `PebbleNative.exe --user-path add|remove <dir>` (stock NSIS can't edit a PATH value safely).
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, LPARAM, WPARAM};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE};
use windows::core::{PCWSTR, w};

const KEY: PCWSTR = w!("Environment");
const NAME: PCWSTR = w!("Path");

fn same(a: &str, b: &str) -> bool { a.trim_end_matches('\\').eq_ignore_ascii_case(b.trim_end_matches('\\')) }

/// path with dir appended once (an entry already there, in any case or with a closing backslash, leaves it as it is).
pub fn with_dir(path: &str, dir: &str) -> String {
    if path.split(';').any(|e| !e.is_empty() && same(e, dir)) { return path.to_string() }
    if path.trim_matches(';').is_empty() { dir.to_string() } else { format!("{};{dir}", path.trim_end_matches(';')) }
}

/// path without dir; every other entry stays exactly as it was.
pub fn without_dir(path: &str, dir: &str) -> String {
    path.split(';').filter(|e| !same(e, dir)).collect::<Vec<_>>().join(";")
}

fn read() -> Result<String, String> {
    unsafe {
        let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND; // %vars% stay as they are
        let mut bytes = 0u32;
        let e = RegGetValueW(HKEY_CURRENT_USER, KEY, NAME, flags, None, None, Some(&mut bytes));
        if e == ERROR_FILE_NOT_FOUND { return Ok(String::new()) }
        if e != ERROR_SUCCESS { return Err(format!("registry error {}", e.0)) }
        let mut buf = vec![0u16; bytes as usize / 2 + 1];
        let mut bytes = (buf.len() * 2) as u32;
        let e = RegGetValueW(HKEY_CURRENT_USER, KEY, NAME, flags, None, Some(buf.as_mut_ptr().cast()), Some(&mut bytes));
        if e != ERROR_SUCCESS { return Err(format!("registry error {}", e.0)) }
        Ok(String::from_utf16_lossy(&buf).trim_end_matches('\0').to_string())
    }
}

/// Adds dir to the user's PATH, or takes it out; other programs are told so new consoles see it.
pub fn set(add: bool, dir: &str) -> Result<(), String> {
    let now = read()?;
    let next = if add { with_dir(&now, dir) } else { without_dir(&now, dir) };
    if next == now { return Ok(()) }
    let v: Vec<u16> = next.encode_utf16().chain([0]).collect();
    let e = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, KEY, NAME, REG_EXPAND_SZ.0, Some(v.as_ptr().cast()), (v.len() * 2) as u32) };
    if e != ERROR_SUCCESS { return Err(format!("registry error {}", e.0)) }
    let env: Vec<u16> = "Environment".encode_utf16().chain([0]).collect();
    unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(env.as_ptr() as isize), SMTO_ABORTIFHUNG, 2000, None); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const D: &str = r"C:\Users\me\AppData\Local\Programs\Pebble Native";

    #[test]
    fn added_once_whatever_the_case_or_closing_slash() {
        let p = with_dir(r"C:\a;%USERPROFILE%\bin", D);
        assert_eq!(p, format!(r"C:\a;%USERPROFILE%\bin;{D}"));
        assert_eq!(with_dir(&p, D), p);
        assert_eq!(with_dir(&p, &format!("{}\\", D.to_uppercase())), p);
        assert_eq!(with_dir("", D), D);
        assert_eq!(with_dir(r"C:\a;", D), format!(r"C:\a;{D}"));
    }

    #[test]
    fn removed_and_the_rest_untouched() {
        let p = format!(r"C:\a;{D};%USERPROFILE%\bin");
        assert_eq!(without_dir(&p, D), r"C:\a;%USERPROFILE%\bin");
        assert_eq!(without_dir(r"C:\a", D), r"C:\a");
        assert_eq!(without_dir(D, D), "");
    }
}
