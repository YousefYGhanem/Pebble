// The clipboard history's source: Windows tells the window on each copy (WM_CLIPBOARDUPDATE), the app then reads it.
use crate::clip::{Content, Picture};
use crate::image;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::HBITMAP;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::core::{Result, w};

pub use windows::Win32::UI::WindowsAndMessaging::WM_CLIPBOARDUPDATE;

const CF_BITMAP: u32 = 2;
const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_DIBV5: u32 = 17;

/// the sequence number right after Pebble's own copy: that one is not recorded again
static OWN: AtomicU32 = AtomicU32::new(0);

/// Starts sending WM_CLIPBOARDUPDATE to hwnd on every copy.
pub fn listen(hwnd: HWND) -> Result<()> { unsafe { AddClipboardFormatListener(hwnd) } }

/// Stops it.
pub fn stop(hwnd: HWND) -> Result<()> { unsafe { RemoveClipboardFormatListener(hwnd) } }

/// What was just copied: text, or a picture when there is no text. None when nothing readable, the copy is private
/// (password managers mark theirs; Windows' own history skips them too), or it was Pebble's own copy.
pub fn read_clip() -> Option<Content> {
    unsafe {
        if GetClipboardSequenceNumber() == OWN.load(Ordering::Relaxed) { return None }
        let _open = Open::new()?;
        if private() { return None }
        if let Some(t) = data(CF_UNICODETEXT).map(|b| utf16(&b)).filter(|t| !t.trim().is_empty()) { return Some(Content::Text(t)) }
        picture().ok().flatten().map(Content::Picture)
    }
}

/// Puts text on the clipboard (a history item copied back).
pub fn copy_text(text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let bytes: Vec<u8> = wide.iter().flat_map(|c| c.to_le_bytes()).collect();
    put(&[(CF_UNICODETEXT, bytes)])
}

/// Puts a PNG picture on the clipboard, as PNG (keeps transparency) and as a DIB for apps that read only that.
pub fn copy_image(png: &[u8]) -> Result<()> {
    let (w, h, px) = image::bgra(&image::decode(png)?)?;
    let mut dib = Vec::with_capacity(40 + px.len());
    for v in [40u32, w, h] { dib.extend(v.to_le_bytes()) } // biSize, width, height (> 0: bottom row first)
    dib.extend(1u16.to_le_bytes()); // planes
    dib.extend(32u16.to_le_bytes()); // bits per pixel
    dib.extend([0u8; 24]); // BI_RGB, size and the rest 0
    for row in px.chunks(w as usize * 4).rev() { dib.extend(row) }
    let fmt = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    put(&[(fmt, png.to_vec()), (CF_DIB, dib)])
}

/// Opens the clipboard, retrying briefly while another app holds it; closes on drop.
struct Open;
impl Open {
    fn new() -> Option<Open> {
        for _ in 0..5 {
            if unsafe { OpenClipboard(None) }.is_ok() { return Some(Open) }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        None
    }
}
impl Drop for Open {
    fn drop(&mut self) { unsafe { let _ = CloseClipboard(); } }
}

unsafe fn format(name: windows::core::PCWSTR) -> u32 { unsafe { RegisterClipboardFormatW(name) } }

/// A copy marked as not for history.
unsafe fn private() -> bool {
    unsafe {
        let has = |name| IsClipboardFormatAvailable(format(name)).is_ok();
        // these two mark it by being there; the other two by a DWORD 0
        let no = |name| data(format(name)).is_some_and(|b| b.len() >= 4 && b[..4] == [0; 4]);
        has(w!("ExcludeClipboardContentFromMonitorProcessing")) || has(w!("Clipboard Viewer Ignore"))
            || no(w!("CanIncludeInClipboardHistory")) || no(w!("CanUploadToCloudClipboard"))
    }
}

/// The bytes of a clipboard format held in global memory (the clipboard must be open).
unsafe fn data(fmt: u32) -> Option<Vec<u8>> {
    unsafe {
        if fmt == 0 || IsClipboardFormatAvailable(fmt).is_err() { return None }
        let mem = HGLOBAL(GetClipboardData(fmt).ok()?.0);
        let p = GlobalLock(mem) as *const u8;
        if p.is_null() { return None }
        let out = std::slice::from_raw_parts(p, GlobalSize(mem)).to_vec();
        let _ = GlobalUnlock(mem);
        Some(out)
    }
}

fn utf16(b: &[u8]) -> String {
    let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&units)
}

/// The copied picture: the "PNG" format when an app gives it (keeps transparency), else the bitmap.
unsafe fn picture() -> Result<Option<Picture>> {
    unsafe {
        if let Some(png) = data(format(w!("PNG"))) { return image::picture(&image::decode(&png)?).map(Some) }
        if IsClipboardFormatAvailable(CF_DIB).is_err() && IsClipboardFormatAvailable(CF_DIBV5).is_err() { return Ok(None) }
        // Windows makes CF_BITMAP from the DIB; WIC reads it in any bit depth
        let bmp = HBITMAP(GetClipboardData(CF_BITMAP)?.0);
        image::picture(&image::from_hbitmap(bmp)?).map(Some)
    }
}

/// Replaces the clipboard with these formats, and remembers the copy as Pebble's own.
fn put(formats: &[(u32, Vec<u8>)]) -> Result<()> {
    let open = Open::new().ok_or_else(|| windows::core::Error::new(windows::Win32::Foundation::E_ACCESSDENIED, "the clipboard is busy"))?;
    unsafe {
        EmptyClipboard()?;
        for (fmt, bytes) in formats {
            let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
            let p = GlobalLock(mem) as *mut u8;
            if p.is_null() { let _ = GlobalFree(Some(mem)); continue }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            let _ = GlobalUnlock(mem);
            // the clipboard owns the memory once it takes it
            if let Err(e) = SetClipboardData(*fmt, Some(HANDLE(mem.0))) { let _ = GlobalFree(Some(mem)); return Err(e) }
        }
    }
    drop(open);
    OWN.store(unsafe { GetClipboardSequenceNumber() }, Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_without_changing_the_clipboard() {
        let seq = unsafe { GetClipboardSequenceNumber() };
        let clip = read_clip(); // whatever you copied last: text, a picture, or nothing
        if let Some(Content::Picture(p)) = &clip { assert!(p.width > 0 && p.thumb.len() > 8) }
        assert_eq!(unsafe { GetClipboardSequenceNumber() }, seq);
    }

    #[test]
    fn text_from_utf16() {
        assert_eq!(utf16(&[0x68, 0, 0x69, 0, 0, 0, 0x7a, 0]), "hi");
    }
}
