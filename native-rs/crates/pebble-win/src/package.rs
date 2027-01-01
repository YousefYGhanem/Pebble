// The Microsoft Store package: this process's own, and whether one is still installed for this user.
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Storage::Packaging::Appx::{FindPackagesByPackageFamily, GetCurrentPackageFamilyName, PACKAGE_FILTER_HEAD};
use windows::Win32::System::Recovery::{RESTART_NO_CRASH, RESTART_NO_HANG, RESTART_NO_REBOOT, RegisterApplicationRestart};
use windows::core::{HSTRING, PWSTR};

/// Pebble Native's package, when this process is in it ("YousefGhanem.PebbleNative_<publisher>"). None for a plain exe, and
/// for one started by another Store app, which has that app's.
pub fn family() -> Option<String> {
    let mut buf = [0u16; 128];
    let mut len = buf.len() as u32;
    let r = unsafe { GetCurrentPackageFamilyName(&mut len, Some(PWSTR(buf.as_mut_ptr()))) };
    (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..(len as usize).saturating_sub(1)])).filter(|f| f.contains("PebbleNative"))
}

/// The Store closes a running app to update it: ask Windows to start it again then (only then, not after a crash or a
/// restart of the PC; Windows ignores it for an app that ran under a minute).
pub fn come_back_after_update() {
    let _ = unsafe { RegisterApplicationRestart(None, RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT) };
}

/// False only when Windows answers that no such package is installed (an error counts as installed).
pub fn installed(family: &str) -> bool {
    let (mut count, mut len) = (0u32, 0u32);
    let r = unsafe { FindPackagesByPackageFamily(&HSTRING::from(family), PACKAGE_FILTER_HEAD, &mut count, None, &mut len, None, None) };
    !(r == ERROR_SUCCESS && count == 0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_package_that_is_not_there() {
        assert!(!super::installed("Nobody.NoSuchApp_8wekyb3d8bbwe"));
    }
}
