// One Pebble Native at a time (a named mutex; a second launch tells the first and leaves), and noticing Electron Pebble,
// which sits in the same place at the top of the screen.
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetPropW, PostMessageW, SetPropW};
use windows::core::{PCWSTR, w};

pub const CLASS: PCWSTR = w!("PebbleNativeIsland");

/// The data folder's hash: one per folder, the same for every normal start, apart for a copy run with another
/// APPDATA (tests).
fn folder() -> u64 { hash(&pebble_core::store::data_dir()) }
fn hash(dir: &std::path::Path) -> u64 {
    let dir = dir.display().to_string().to_lowercase();
    dir.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3))
}
const FOLDER_PROP: PCWSTR = w!("PebbleNative.Folder");

/// Held for the app's life; None when another Pebble Native already runs.
pub fn claim() -> Option<HANDLE> {
    let hash = folder();
    let name: Vec<u16> = format!("Local\\PebbleNative.SingleInstance.{hash:016x}").encode_utf16().chain([0]).collect();
    let h = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr())) }.ok()?;
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { let _ = CloseHandle(h); }
        return None;
    }
    Some(h)
}

/// Marks the island as this data folder's, so a second launch tells the copy that holds its folder, not another.
pub fn mark(hwnd: HWND) { unsafe { let _ = SetPropW(hwnd, FOLDER_PROP, Some(HANDLE(folder() as usize as *mut _))); } }

/// The running Pebble Native's island window, for this data folder.
pub fn running() -> Option<HWND> { window_of(folder()) }

/// The GitHub version runs while this is the Store's, or the other way round: two data folders, one port and one set of
/// hooks. (A build from the source tree is for tests, and runs beside either.)
pub fn other_version_runs() -> bool {
    use pebble_core::store::{github_dir, is_store, store_dir};
    let other = if is_store() { github_dir() } else if crate::installed() { store_dir() } else { return false };
    window_of(hash(&other)).is_some()
}

fn window_of(folder: u64) -> Option<HWND> {
    let mut after = None;
    loop {
        let h = unsafe { FindWindowExW(None, after, CLASS, None) }.ok()?;
        if unsafe { GetPropW(h, FOLDER_PROP) }.0 as usize == folder as usize { return Some(h) }
        after = Some(h);
    }
}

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
