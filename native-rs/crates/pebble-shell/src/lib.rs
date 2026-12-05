// Windows shell services for the Files and Clipboard pages (Electron: app/main/extras, native/Ocr.cs).
// drop, drag and the clipboard listener run on the UI thread; ocr blocks, so call it from a worker.
pub mod clip;
pub mod clipwatch;
pub mod drag;
pub mod drop;
mod image;
pub mod ocr;
pub mod open;
pub mod snip;
