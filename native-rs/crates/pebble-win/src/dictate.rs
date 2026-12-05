// Windows' voice typing (Win+H) in whatever field has focus (native/Windows.cs Dictate).
use windows::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_LWIN};

/// Presses Win+H.
pub fn dictate() -> Result<(), String> {
    let k = |vk: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY(vk), dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } },
    };
    let keys = [k(VK_LWIN.0, false), k(b'H' as u16, false), k(b'H' as u16, true), k(VK_LWIN.0, true)];
    if unsafe { SendInput(&keys, size_of::<INPUT>() as i32) } as usize != keys.len() { return Err("typing was blocked".into()) }
    Ok(())
}
