// UI Automation for the Claude and ChatGPT desktop apps (native/Uia.cs, beta): read what a window shows, and type a
// reply into its message box. Never runs in tests.
use crate::chat::{Item, Kind};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationValuePattern, TreeScope_Descendants, UIA_ButtonControlTypeId,
    UIA_DocumentControlTypeId, UIA_EditControlTypeId, UIA_TextControlTypeId, UIA_ValuePatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow};

const MAX_ELEMENTS: i32 = 4000;

/// Once per thread that uses UI Automation (the watcher, each send).
pub fn init_thread() { unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); } }

fn hwnd(h: isize) -> HWND { HWND(h as *mut _) }

fn alive(h: isize) -> Result<(), String> {
    if unsafe { IsWindow(Some(hwnd(h))) }.as_bool() { Ok(()) } else { Err("that window is gone".into()) }
}

/// Every on-screen element of a window, in tree order (capped).
fn all(h: isize) -> Result<Vec<IUIAutomationElement>, String> {
    let e = |err: windows::core::Error| err.message();
    unsafe {
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).map_err(e)?;
        let root = uia.ElementFromHandle(hwnd(h)).map_err(e)?;
        let found = root.FindAll(TreeScope_Descendants, &uia.CreateTrueCondition().map_err(e)?).map_err(e)?;
        let n = found.Length().map_err(e)?.min(MAX_ELEMENTS);
        Ok((0..n).filter_map(|i| found.GetElement(i).ok()).filter(|el| el.CurrentIsOffscreen().is_ok_and(|off| !off.as_bool())).collect())
    }
}

fn focusable(el: &IUIAutomationElement) -> bool { unsafe { el.CurrentIsKeyboardFocusable() }.is_ok_and(|f| f.as_bool()) }

fn kind(el: &IUIAutomationElement) -> Option<Kind> {
    let t = unsafe { el.CurrentControlType() }.ok()?;
    if t == UIA_TextControlTypeId { Some(Kind::Text) }
    else if t == UIA_ButtonControlTypeId { Some(Kind::Button) }
    else if t == UIA_EditControlTypeId || (t == UIA_DocumentControlTypeId && focusable(el)) { Some(Kind::Input) }
    else { None }
}

/// Whether a window is in front, and whether it is minimised.
pub fn shown(h: isize) -> (bool, bool) {
    let hwnd = HWND(h as *mut _);
    unsafe { (GetForegroundWindow() == hwnd, IsIconic(hwnd).as_bool()) }
}

/// The texts, buttons and input boxes a window shows.
pub fn read(h: isize) -> Result<Vec<Item>, String> {
    alive(h)?;
    Ok(all(h)?.iter().filter_map(|el| {
        let t = kind(el)?;
        let n = unsafe { el.CurrentName() }.map(|b| String::from_utf16_lossy(&b)).unwrap_or_default();
        if t != Kind::Input && n.trim().is_empty() { return None }
        Some(Item { t, n: crate::chat::first_chars(&n, 4000) })
    }).collect())
}

/// Types text into the window's message box and presses Enter. Refuses when the box already holds a draft (it is
/// never overwritten) or when the window no longer belongs to the expected process.
pub fn send(h: isize, pid: u32, text: &str) -> Result<(), String> {
    alive(h)?;
    let mut owner = 0;
    unsafe { GetWindowThreadProcessId(hwnd(h), Some(&mut owner)) };
    if owner != pid { return Err("that window now belongs to another program".into()) }
    // the message box: the last focusable input (chat apps keep it at the bottom)
    let boxes = all(h)?;
    let input = boxes.iter().rev().find(|el| kind(el) == Some(Kind::Input) && focusable(el)).ok_or("no message box found")?;
    if !draft(input).trim().is_empty() { return Err("there is a draft in the message box: reply not sent".into()) }
    pebble_win::window::focus(h, pid);
    unsafe { input.SetFocus() }.map_err(|e| e.message())?;
    std::thread::sleep(std::time::Duration::from_millis(120));
    pebble_win::window::type_text(h, pid, text)
}

fn draft(el: &IUIAutomationElement) -> String {
    unsafe { el.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId) }
        .and_then(|vp| unsafe { vp.CurrentValue() })
        .map(|b| String::from_utf16_lossy(&b))
        .unwrap_or_default()
}
