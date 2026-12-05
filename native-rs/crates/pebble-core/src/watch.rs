// Folder change notifications: calls `changed` after files in any of `dirs` change, once things settle for 150 ms.
use std::path::PathBuf;
use std::time::Duration;
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindFirstChangeNotificationW, FindNextChangeNotification};
use windows::Win32::System::Threading::{INFINITE, WaitForMultipleObjects};
use windows::core::HSTRING;

pub fn changes(dirs: &[PathBuf], mut changed: impl FnMut()) {
    let handles: Vec<HANDLE> = dirs.iter()
        .filter_map(|d| unsafe { FindFirstChangeNotificationW(&HSTRING::from(d.as_os_str()), false, FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME) }.ok())
        .collect();
    if handles.is_empty() { return }
    loop {
        let r = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
        let Some(i) = (r.0 as usize).checked_sub(WAIT_OBJECT_0.0 as usize).filter(|i| *i < handles.len()) else { return };
        let _ = unsafe { FindNextChangeNotification(handles[i]) };
        // settle: swallow the burst of events a single save makes
        loop {
            std::thread::sleep(Duration::from_millis(150));
            let r = unsafe { WaitForMultipleObjects(&handles, false, 0) };
            match (r.0 as usize).checked_sub(WAIT_OBJECT_0.0 as usize).filter(|i| *i < handles.len()) {
                Some(j) => { let _ = unsafe { FindNextChangeNotification(handles[j]) }; }
                None => break,
            }
        }
        changed();
    }
}
