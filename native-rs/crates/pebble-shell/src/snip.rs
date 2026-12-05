// A snip: Windows' snipping overlay (ms-screenclip:) puts the snip on the clipboard; the next picture copied within a
// minute is it. It is saved to Pictures\Pebble; the app puts the file on the shelf and its OCR text in the clipboard list.
use crate::clip::Picture;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::System::DataExchange::GetClipboardSequenceNumber;
use windows::Win32::System::SystemInformation::GetLocalTime;

/// A snip asked for, waiting for the clipboard.
pub struct Snip {
    at: Instant,
    seq: u32,
}

/// What the snip gave.
pub struct Taken {
    /// Pictures\Pebble\Snip <date> <time>.png
    pub file: PathBuf,
    /// the snip itself, with its preview
    pub picture: Picture,
}

/// Opens the snipping overlay.
pub fn start() -> windows::core::Result<Snip> {
    let seq = unsafe { GetClipboardSequenceNumber() };
    crate::open::open("ms-screenclip:".as_ref())?;
    Ok(Snip { at: Instant::now(), seq })
}

impl Snip {
    /// A minute went by without a snip: stop waiting.
    pub fn expired(&self) -> bool { self.at.elapsed() > Duration::from_secs(60) }

    /// On WM_CLIPBOARDUPDATE: the snip, saved, when the clipboard now holds a new picture (then skip read_clip for this
    /// copy, so the snip is not also a clipboard picture). None: not yet.
    pub fn take(&self) -> Option<Taken> {
        if self.expired() || unsafe { GetClipboardSequenceNumber() } == self.seq { return None }
        let picture = match crate::clipwatch::read_clip()? { crate::clip::Content::Picture(p) => p, _ => return None };
        let file = crate::open::pebble_pictures().ok()?.join(format!("Snip {}.png", stamp()));
        std::fs::write(&file, &picture.png).ok()?;
        Some(Taken { file, picture })
    }
}

/// "2026-12-04 10.15.30", local time
fn stamp() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

#[cfg(test)]
mod tests {
    #[test]
    fn stamp_is_a_file_name() {
        let s = super::stamp();
        assert_eq!(s.len(), 19);
        assert!(!s.contains([':', '/', '\\']));
    }
}
