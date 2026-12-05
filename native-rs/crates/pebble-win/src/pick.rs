// The colour under the mouse (Pip's colour picker): one pixel of the screen.
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

/// (r, g, b) of the pixel under the cursor.
pub fn pick() -> Result<(u8, u8, u8), String> {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p).map_err(|e| e.message())?;
        let dc = GetDC(None);
        let c = GetPixel(dc, p.x, p.y).0;
        ReleaseDC(None, dc);
        if c == 0xFFFF_FFFF { return Err("that pixel is off the screen".into()) }
        Ok((c as u8, (c >> 8) as u8, (c >> 16) as u8))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pick_runs() { let _ = super::pick(); }
}
