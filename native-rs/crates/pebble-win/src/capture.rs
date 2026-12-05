// A window as a PNG file (native/Capture.cs, for the screen buddy). PrintWindow with full content gets windows that are
// covered or GPU-drawn; if it fails the screen is copied (BitBlt). WIC writes the PNG.
use std::ffi::c_void;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
    GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGR, IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindow};

fn err(e: windows::core::Error) -> String { e.message() }

/// Saves the window as a PNG and returns its rectangle (x, y, w, h) in real pixels.
pub fn window(hwnd: isize, file: &str) -> Result<(i32, i32, i32, i32), String> {
    let h = HWND(hwnd as *mut c_void);
    if !unsafe { IsWindow(Some(h)) }.as_bool() { return Err("that window is gone".into()) }
    // real pixels whatever the DPI of the caller; put the old mode back after
    let old = unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let r = grab(h).and_then(|(x, y, w, hh, bgra)| { png(&bgra, w, hh, file)?; Ok((x, y, w, hh)) });
    unsafe { SetThreadDpiAwarenessContext(old) };
    r
}

fn grab(h: HWND) -> Result<(i32, i32, i32, i32, Vec<u8>), String> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).map_err(err)? };
    let (w, hh) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || hh <= 0 || w > 16384 || hh > 16384 { return Err("bad size".into()) }
    let mut bgra = vec![0u8; (w * hh * 4) as usize];
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, hh);
        let old = SelectObject(mem, bmp.into());
        let ok = PrintWindow(h, mem, PRINT_WINDOW_FLAGS(2)).as_bool() || BitBlt(mem, 0, 0, w, hh, Some(screen), r.left, r.top, SRCCOPY | CAPTUREBLT).is_ok();
        SelectObject(mem, old);
        let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -hh, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let lines = if ok { GetDIBits(mem, bmp, 0, hh as u32, Some(bgra.as_mut_ptr() as *mut c_void), &mut info, DIB_RGB_COLORS) } else { 0 };
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        if lines == 0 { return Err("capture failed".into()) }
    }
    Ok((r.left, r.top, w, hh, bgra))
}

fn png(bgra: &[u8], w: i32, h: i32, file: &str) -> Result<(), String> {
    if let Some(dir) = std::path::Path::new(file).parent() { let _ = std::fs::create_dir_all(dir); }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(|e| format!("png step 1: {}", e.message()))?;
        let src = f.CreateBitmapFromMemory(w as u32, h as u32, &GUID_WICPixelFormat32bppBGR, w as u32 * 4, bgra).map_err(|e| format!("png step 2: {}", e.message()))?;
        let stream = f.CreateStream().map_err(|e| format!("png step 3: {}", e.message()))?;
        let name: Vec<u16> = file.encode_utf16().chain([0]).collect();
        stream.InitializeFromFilename(windows::core::PCWSTR(name.as_ptr()), 0x4000_0000 /* GENERIC_WRITE */).map_err(|e| format!("png step 4: {}", e.message()))?;
        let enc = f.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()).map_err(|e| format!("png step 5: {}", e.message()))?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache).map_err(|e| format!("png step 6: {}", e.message()))?;
        let (mut frame, mut none) = (None, None);
        enc.CreateNewFrame(&mut frame, &mut none).map_err(|e| format!("png step 7: {}", e.message()))?;
        let frame = frame.ok_or("no frame")?;
        frame.Initialize(none.as_ref()).map_err(|e| format!("png step 8: {}", e.message()))?;
        frame.SetSize(w as u32, h as u32).map_err(|e| format!("png step 9: {}", e.message()))?;
        let mut fmt = GUID_WICPixelFormat32bppBGR;
        frame.SetPixelFormat(&mut fmt).map_err(|e| format!("png step 10: {}", e.message()))?;
        frame.WriteSource(&src, std::ptr::null()).map_err(|e| format!("png step 11: {}", e.message()))?;
        frame.Commit().map_err(|e| format!("png step 12: {}", e.message()))?;
        enc.Commit().map_err(|e| format!("png step 13: {}", e.message()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn captures_the_shell_window() {
        use windows::Win32::UI::WindowsAndMessaging::GetShellWindow;
        let f = std::env::temp_dir().join("pebble-win-capture.png");
        let _ = std::fs::remove_file(&f);
        super::window(unsafe { GetShellWindow() }.0 as isize, f.to_str().unwrap()).unwrap();
        let b = std::fs::read(&f).unwrap();
        assert!(b.len() > 100 && &b[1..4] == b"PNG");
        let _ = std::fs::remove_file(f);
    }
}
