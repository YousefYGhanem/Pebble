// One Pebble Native at a time (a named mutex; a second launch tells the first and leaves), and noticing Electron Pebble,
// which sits in the same place at the top of the screen.
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};
use windows::core::{PCWSTR, w};

pub const CLASS: PCWSTR = w!("PebbleNativeIsland");

/// Held for the app's life; None when another Pebble Native already runs.
pub fn claim() -> Option<HANDLE> {
    // one per data folder: the same for every normal start, apart for a copy run with another APPDATA (tests)
    let dir = pebble_core::store::data_dir().display().to_string().to_lowercase();
    let hash = dir.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    let name: Vec<u16> = format!("Local\\PebbleNative.SingleInstance.{hash:016x}").encode_utf16().chain([0]).collect();
    let h = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr())) }.ok()?;
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { let _ = CloseHandle(h); }
        return None;
    }
    Some(h)
}

/// The running Pebble Native's island window.
pub fn running() -> Option<HWND> { unsafe { FindWindowW(CLASS, None) }.ok() }

pub fn tell(hwnd: HWND, msg: u32) { tell_with(hwnd, msg, 0) }
pub fn tell_with(hwnd: HWND, msg: u32, wp: usize) { unsafe { let _ = PostMessageW(Some(hwnd), msg, WPARAM(wp), LPARAM(0)); } }

/// Electron Pebble runs (Pebble.exe).
pub fn electron_pebble_runs() -> bool {
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = false;
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok && !found {
            let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            found = String::from_utf16_lossy(&e.szExeFile[..len]).eq_ignore_ascii_case("Pebble.exe");
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}
