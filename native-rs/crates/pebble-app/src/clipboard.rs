// Text onto the clipboard (a reply to paste into the Claude app or an attached terminal).
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

const CF_UNICODETEXT: u32 = 13;

pub fn set(text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(None).is_err() { pebble_core::warn!("clipboard", "busy: not copied"); return }
        let _ = EmptyClipboard();
        if let Ok(mem) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
            let p = GlobalLock(mem) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
                let _ = GlobalUnlock(mem);
                // the clipboard owns the memory once it takes it
                if SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0))).is_err() { let _ = GlobalFree(Some(HGLOBAL(mem.0))); }
            }
        }
        let _ = CloseClipboard();
    }
}
