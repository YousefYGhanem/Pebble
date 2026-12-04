// The island's window: per-pixel transparent (layered), topmost, never activated by clicks, not in the taskbar or
// Alt+Tab. Windows passes clicks through its clear pixels, so nothing has to track the island's shape.
use crate::gfx::{Gfx, Surface};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result};

pub struct Layered {
    pub hwnd: HWND,
    pub surface: Surface,
    /// top-left on the screen, in screen px
    pub pos: POINT,
    shown: bool,
}

impl Layered {
    /// `class` must be registered with the wndproc that handles this window's messages.
    pub fn new(gfx: &Gfx, class: PCWSTR, title: PCWSTR, pos: POINT, width: u32, height: u32) -> Result<Layered> {
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class, title, WS_POPUP, pos.x, pos.y, width as i32, height as i32, None, None, Some(instance.into()), None,
            )?;
            Ok(Layered { hwnd, surface: Surface::new(gfx, width, height)?, pos, shown: false })
        }
    }

    /// Puts the surface's pixels on screen (and shows the window the first time).
    pub fn present(&mut self) -> bool {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let size = SIZE { cx: self.surface.width as i32, cy: self.surface.height as i32 };
        unsafe {
            let _ = UpdateLayeredWindow(self.hwnd, None, Some(&self.pos), Some(&size), Some(self.surface.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            if !self.shown {
                self.shown = true;
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                return true;
            }
        }
        false
    }

    /// A new size (another screen's scale, a bigger island): a new surface; the next `present` uses it.
    pub fn resize(&mut self, gfx: &Gfx, pos: POINT, width: u32, height: u32) -> Result<()> {
        self.pos = pos;
        if (width, height) != (self.surface.width, self.surface.height) { self.surface = Surface::new(gfx, width, height)?; }
        Ok(())
    }
}
