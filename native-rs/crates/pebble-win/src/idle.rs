// Time away from the PC (Electron's powerMonitor.getSystemIdleTime): wellness and screen time do not count it.
use windows::Win32::System::StationsAndDesktops::{CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_SWITCHDESKTOP, OpenInputDesktop, SwitchDesktop};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

/// Seconds since the last keyboard or mouse input in this session.
pub fn idle_seconds() -> f64 {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: info is sized as the call expects
    if !unsafe { GetLastInputInfo(&mut info) }.as_bool() { return 0.0 }
    // both tick counts wrap every 49.7 days
    f64::from(unsafe { GetTickCount() }.wrapping_sub(info.dwTime)) / 1000.0
}

/// Whether the session is locked: the lock screen's desktop takes input, and ours cannot be switched to.
pub fn is_locked() -> bool {
    // SAFETY: the handle is closed below
    unsafe {
        let Ok(desk) = OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_SWITCHDESKTOP) else { return true };
        let locked = SwitchDesktop(desk).is_err();
        let _ = CloseDesktop(desk);
        locked
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn idle_and_lock() {
        assert!(super::idle_seconds() >= 0.0);
        let _ = super::is_locked();
    }
}
