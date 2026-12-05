// The app icon in Settings → General (lavender, cream, graphite): the .ico files from build/icons, embedded as
// resources (app.rc). Not drawn from the SVGs at runtime: they use gradients, a blur shadow and a tilt, which pebble_ui's
// path renderer doesn't do. Small sizes get the simpler "tray" artwork (solid rim, no shine), as in Electron Pebble.
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::PCWSTR;

/// The resource id: 101-103 are the small artwork, 111-113 the full one (lavender, cream, graphite; unknown → lavender).
fn resource(id: &str, px: i32) -> usize {
    let n = match id { "cream" => 1, "graphite" => 2, _ => 0 };
    (if px <= 32 { 101 } else { 111 }) + n
}

/// The icon at `px` x `px`, picked from the .ico's closest size; the caller owns it (DestroyIcon) unless it hands it to a window class.
pub fn app_icon(id: &str, px: i32) -> HICON {
    unsafe {
        let module = GetModuleHandleW(None).unwrap_or_default();
        LoadImageW(Some(module.into()), PCWSTR(resource(id, px) as *const u16), IMAGE_ICON, px, px, LR_DEFAULTCOLOR).map(|h| HICON(h.0)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn small_sizes_use_the_tray_art() {
        assert_eq!(super::resource("cream", 16), 102);
        assert_eq!(super::resource("graphite", 48), 113);
        assert_eq!(super::resource("nope", 32), 101);
    }
}
