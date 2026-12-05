// Dropping files onto the island: an OLE drop target that posts the window a message and queues the paths.
// The island catches the mouse only while it is under the pointer; a window that lets clicks through gets no drops.
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::Win32::Foundation::{HWND, LPARAM, POINTL, WPARAM};
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::{Ref, Result, implement};

/// wparam of the posted message: files are dragged over the window (lparam: the screen point, x low and y high, 16 bits each).
pub const ENTER: usize = 1;
/// wparam: still over it, at the point in lparam.
pub const OVER: usize = 2;
/// wparam: the drag left without dropping.
pub const LEAVE: usize = 3;
/// wparam: files were dropped; take them with take_dropped.
pub const DROP: usize = 4;

const CF_HDROP: u16 = 15;
static DROPPED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Makes hwnd a drop target for files: it gets msg with ENTER, OVER, LEAVE or DROP in wparam. Call on the window's thread.
pub fn register(hwnd: HWND, msg: u32) -> Result<()> {
    crate::drag::ole()?;
    let target: IDropTarget = Target { hwnd: hwnd.0 as isize, msg, files: AtomicBool::new(false) }.into();
    unsafe { RegisterDragDrop(hwnd, &target) }
}

/// Stops taking drops (before the window is destroyed).
pub fn unregister(hwnd: HWND) -> Result<()> { unsafe { RevokeDragDrop(hwnd) } }

/// The files dropped since the last call.
pub fn take_dropped() -> Vec<PathBuf> { std::mem::take(&mut DROPPED.lock().unwrap_or_else(|e| e.into_inner())) }

#[implement(IDropTarget)]
struct Target {
    hwnd: isize,
    msg: u32,
    /// the drag carries files (anything else is refused)
    files: AtomicBool,
}

impl Target {
    fn post(&self, kind: usize, pt: &POINTL) {
        let lp = (pt.x as u16 as u32 | ((pt.y as u16 as u32) << 16)) as isize;
        unsafe { let _ = PostMessageW(Some(HWND(self.hwnd as _)), self.msg, WPARAM(kind), LPARAM(lp)); }
    }
    fn effect(&self, e: *mut DROPEFFECT) {
        // SAFETY: OLE hands a valid in/out pointer
        if !e.is_null() { unsafe { *e = if self.files.load(Relaxed) { DROPEFFECT_COPY } else { DROPEFFECT_NONE } } }
    }
}

fn hdrop() -> FORMATETC {
    FORMATETC { cfFormat: CF_HDROP, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.files.store(data.as_ref().is_some_and(|d| unsafe { d.QueryGetData(&hdrop()) }.is_ok()), Relaxed);
        self.effect(effect);
        if self.files.load(Relaxed) { self.post(ENTER, pt) }
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.effect(effect);
        if self.files.load(Relaxed) { self.post(OVER, pt) }
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        if self.files.swap(false, Relaxed) { self.post(LEAVE, &POINTL::default()) }
        Ok(())
    }
    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.effect(effect);
        if !self.files.swap(false, Relaxed) { return Ok(()) }
        let paths = data.as_ref().map(|d| unsafe { paths(d) }).transpose()?.unwrap_or_default();
        DROPPED.lock().unwrap_or_else(|e| e.into_inner()).extend(paths);
        self.post(DROP, pt);
        Ok(())
    }
}

unsafe fn paths(data: &IDataObject) -> Result<Vec<PathBuf>> {
    unsafe {
        let mut medium = data.GetData(&hdrop())?;
        let drop = HDROP(medium.u.hGlobal.0);
        let mut out = Vec::new();
        for i in 0..DragQueryFileW(drop, u32::MAX, None) {
            let mut buf = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
            let n = DragQueryFileW(drop, i, Some(&mut buf)) as usize;
            out.push(PathBuf::from(String::from_utf16_lossy(&buf[..n])));
        }
        ReleaseStgMedium(&mut medium);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_OVERLAPPED};
    use windows::core::w;

    #[test]
    fn registers_on_a_hidden_window() {
        unsafe {
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_OVERLAPPED, 0, 0, 10, 10, None, None, None, None).unwrap();
            register(hwnd, 0x8001).unwrap();
            unregister(hwnd).unwrap();
            DestroyWindow(hwnd).unwrap();
        }
        assert!(take_dropped().is_empty());
    }
}
