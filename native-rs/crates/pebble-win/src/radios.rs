// Wi-Fi and Bluetooth on/off (native/Radios.cs; the same switches as Windows' quick settings), and Windows' own lists.
use windows::Devices::Radios::{Radio as WinRadio, RadioAccessStatus, RadioKind, RadioState};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

fn err(e: windows::core::Error) -> String { e.message() }

/// Which radio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Wifi, Bluetooth }

/// One radio of this PC.
#[derive(Clone, Debug, PartialEq)]
pub struct Radio { pub kind: Kind, pub name: String, pub on: bool }

fn kind(r: &WinRadio) -> Option<Kind> {
    match r.Kind().ok()? {
        RadioKind::WiFi => Some(Kind::Wifi),
        RadioKind::Bluetooth => Some(Kind::Bluetooth),
        _ => None,
    }
}

fn all() -> Result<Vec<WinRadio>, String> {
    let _ = WinRadio::RequestAccessAsync().and_then(|op| op.join());
    Ok(WinRadio::GetRadiosAsync().and_then(|op| op.join()).map_err(err)?.into_iter().collect())
}

/// The Wi-Fi and Bluetooth radios.
pub fn radios() -> Result<Vec<Radio>, String> {
    Ok(all()?.iter().filter_map(|r| Some(Radio {
        kind: kind(r)?,
        name: r.Name().map(|n| n.to_string_lossy()).unwrap_or_default(),
        on: r.State().is_ok_and(|s| s == RadioState::On),
    })).collect())
}

/// Switches a radio; false when Windows does not allow it (then open_settings lets you).
pub fn set(which: Kind, on: bool) -> Result<bool, String> {
    let Some(r) = all()?.into_iter().find(|r| kind(r) == Some(which)) else { return Ok(false) };
    let state = if on { RadioState::On } else { RadioState::Off };
    Ok(r.SetStateAsync(state).and_then(|op| op.join()).map_err(err)? == RadioAccessStatus::Allowed)
}

fn open(uri: &HSTRING) {
    // SAFETY: plain strings; a failure only means nothing opens
    unsafe { ShellExecuteW(None, w!("open"), uri, None, None, SW_SHOWNORMAL) };
}

/// Opens Windows' list of Wi-Fi networks.
pub fn open_wifi_list() { open(&HSTRING::from("ms-availablenetworks:")) }

/// Opens Windows' Bluetooth devices.
pub fn open_bluetooth_list() { open(&HSTRING::from("ms-settings:bluetooth")) }

/// Opens Windows' settings for a radio (when set was not allowed).
pub fn open_settings(which: Kind) {
    open(&HSTRING::from(if which == Kind::Wifi { "ms-settings:network-wifi" } else { "ms-settings:bluetooth" }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_radios() {
        // read-only; a desktop may have neither
        let _ = super::radios().unwrap();
    }
}
