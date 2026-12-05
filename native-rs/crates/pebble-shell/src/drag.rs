// Dragging shelf files out of the island into another app: the shell's own data object and drag loop (with its drag image).
use std::path::Path;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IDataObject};
use windows::Win32::System::Ole::{DROPEFFECT_COPY, IDropSource, OleInitialize};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{BHID_DataObject, SHCreateShellItemArrayFromIDLists, SHDoDragDrop, SHParseDisplayName};
use windows::core::{HSTRING, Result};

thread_local!(static OLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });

/// OLE on this thread, once (drag and drop need it; it is an STA, so the UI thread).
pub(crate) fn ole() -> Result<()> {
    if OLE.get() { return Ok(()) }
    unsafe { OleInitialize(None)? };
    OLE.set(true);
    Ok(())
}

/// The shell's item id of a path; freed with CoTaskMemFree.
pub(crate) fn pidl(path: &Path) -> Result<*mut ITEMIDLIST> {
    let mut p = std::ptr::null_mut();
    unsafe { SHParseDisplayName(&HSTRING::from(path), None, &mut p, 0, None)? };
    Ok(p)
}

/// Drags these files out (copy) from the UI thread while the left button is down; returns when dropped or cancelled,
/// true when another app took them.
pub fn drag_files(hwnd: HWND, paths: &[&Path]) -> Result<bool> {
    ole()?;
    let mut ids: Vec<*const ITEMIDLIST> = Vec::new();
    let data = (|| {
        for p in paths { ids.push(pidl(p)?) }
        unsafe { SHCreateShellItemArrayFromIDLists(&ids)?.BindToHandler::<_, IDataObject>(None::<&IBindCtx>, &BHID_DataObject) }
    })();
    for p in ids { unsafe { CoTaskMemFree(Some(p as _)) } }
    // no drop source of our own: the shell's default ends the drag when the button goes up
    let effect = unsafe { SHDoDragDrop(Some(hwnd), &data?, None::<&IDropSource>, DROPEFFECT_COPY)? };
    Ok(effect.0 & DROPEFFECT_COPY.0 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_ids_of_real_paths() {
        let p = pidl(&std::env::temp_dir()).unwrap();
        assert!(!p.is_null());
        unsafe { CoTaskMemFree(Some(p as _)) };
        assert!(pidl(Path::new(r"C:\no\such\file.txt")).is_err());
    }
}
