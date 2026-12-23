// The power mode of Settings → System → Power (native/Win32.cs): an overlay on the power plan, the same as Windows' slider.
use windows::core::GUID;

windows::core::link!("powrprof.dll" "system" fn PowerGetEffectiveOverlayScheme(overlay: *mut GUID) -> u32);
windows::core::link!("powrprof.dll" "system" fn PowerSetActiveOverlayScheme(overlay: *const GUID) -> u32);

/// Windows' power mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerMode { Efficiency, Balanced, Performance }

impl PowerMode {
    fn guid(self) -> GUID {
        match self {
            PowerMode::Efficiency => GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a),
            PowerMode::Balanced => GUID::zeroed(),
            PowerMode::Performance => GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238),
        }
    }
}

/// The power mode now (None: this PC has no power modes).
pub fn power_mode() -> Option<PowerMode> {
    let mut g = GUID::zeroed();
    // SAFETY: g is a valid out pointer
    if unsafe { PowerGetEffectiveOverlayScheme(&mut g) } != 0 { return None }
    // an overlay a vendor added counts as balanced, as in the Electron app
    Some([PowerMode::Efficiency, PowerMode::Performance].into_iter().find(|m| m.guid() == g).unwrap_or(PowerMode::Balanced))
}

/// Switches the power mode; returns the mode now.
pub fn set_power_mode(mode: PowerMode) -> Option<PowerMode> {
    // SAFETY: the guid outlives the call
    unsafe { PowerSetActiveOverlayScheme(&mode.guid()) };
    power_mode()
}

/// While on, the PC doesn't fall asleep by itself (the screen may still turn off). It belongs to the thread that asks:
/// always call it from the same one. It ends with the program.
pub fn keep_awake(on: bool) {
    use windows::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
    // SAFETY: no pointers
    unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS }) };
}

#[cfg(test)]
mod tests {
    #[test]
    fn asks_to_stay_awake_and_lets_go() {
        use windows::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
        super::keep_awake(true);
        // it answers with what was asked before
        assert_eq!(unsafe { SetThreadExecutionState(ES_CONTINUOUS) }, ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        super::keep_awake(false);
        assert_eq!(unsafe { SetThreadExecutionState(ES_CONTINUOUS) }, ES_CONTINUOUS);
    }

    #[test]
    fn reads_power_mode() {
        // read-only: Some on Windows 10 1709+ laptops and desktops alike
        let _ = super::power_mode();
    }
}
