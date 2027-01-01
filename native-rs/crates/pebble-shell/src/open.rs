// Opening shelf files: with their default app, or shown selected in Explorer; and where snips are saved.
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures, KF_FLAG_DEFAULT, SHGetKnownFolderPath, SHOpenFolderAndSelectItems, ShellExecuteW};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, Result, w};

/// Opens a file (or folder, or address) with its default app.
pub fn open(path: &Path) -> Result<()> {
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(path), None, None, SW_SHOWNORMAL) };
    // ShellExecute reports success as a value above 32
    if r.0 as usize > 32 { Ok(()) } else { Err(windows::core::Error::from_thread()) }
}

/// Opens the file's folder in Explorer with the file selected.
pub fn show_in_folder(path: &Path) -> Result<()> {
    crate::drag::ole()?;
    let p = crate::drag::pidl(path)?;
    let r = unsafe { SHOpenFolderAndSelectItems(p, None, 0) };
    unsafe { CoTaskMemFree(Some(p as _)) };
    r
}

fn known(id: &windows::core::GUID) -> std::io::Result<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_err(std::io::Error::other)?;
        let s = p.to_string();
        CoTaskMemFree(Some(p.0 as _));
        Ok(PathBuf::from(s.map_err(std::io::Error::other)?))
    }
}

/// Where Windows really keeps Documents and Downloads (often moved to OneDrive), else %USERPROFILE%\<name>.
pub fn documents() -> PathBuf { known(&FOLDERID_Documents).unwrap_or_else(|_| home().join("Documents")) }
pub fn downloads() -> PathBuf { known(&FOLDERID_Downloads).unwrap_or_else(|_| home().join("Downloads")) }
fn home() -> PathBuf { std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default() }

/// Pictures\Pebble, made when missing: where snips go.
pub fn pebble_pictures() -> std::io::Result<PathBuf> {
    let dir = known(&FOLDERID_Pictures)?.join("Pebble");
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    #[test]
    fn pictures_folder() {
        let d = super::pebble_pictures().unwrap();
        assert!(d.is_dir() && d.ends_with("Pebble"));
    }
}
