// `PebbleNative.exe --field-test`: a plain window with one text field, to try typing, selection, the clipboard, emoji
// (Win+.) and IMEs by hand. The window's title mirrors the text, so a script can read it.
use pebble_ui::field::{Field, Outcome};
use pebble_ui::gfx::{Font, Gfx, Surface};
use pebble_ui::Color;
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

struct State { gfx: Gfx, surface: Surface, field: Field, scale: f32, caret_on: bool }
thread_local!(static S: RefCell<Option<State>> = const { RefCell::new(None) });

fn redraw(hwnd: HWND) { unsafe { let _ = InvalidateRect(Some(hwnd), None, false); } }

extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_DESTROY { unsafe { PostQuitMessage(0) }; return LRESULT(0) }
    let used = S.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else { return false };
        let Some(s) = slot.as_mut() else { return false };
        match msg {
            WM_PAINT => {
                let (gfx, field, on) = (&s.gfx, &mut s.field, s.caret_on);
                let _ = s.surface.draw(gfx, s.scale, |c| {
                    c.fill(&c.gfx.rrect(0.0, 0.0, 2000.0, 2000.0, 0.0, 0.0)?, Color::rgb(0x0d, 0x0d, 0x12));
                    field.draw(c, Color::rgb(0x22, 0x22, 0x29), Color::rgb(0xf3, 0xf3, 0xf6), Color::rgb(0x8b, 0x8b, 0x98), Color::rgb(0x7c, 0x5c, 0xff), on)
                });
                unsafe {
                    let mut ps = PAINTSTRUCT::default();
                    let dc = BeginPaint(hwnd, &mut ps);
                    let _ = BitBlt(dc, 0, 0, s.surface.width as i32, s.surface.height as i32, Some(s.surface.dc), 0, 0, SRCCOPY);
                    let _ = EndPaint(hwnd, &ps);
                }
            }
            WM_TIMER => { s.caret_on = !s.caret_on; redraw(hwnd); }
            WM_LBUTTONDOWN => {
                let (x, y) = ((lp.0 & 0xffff) as i16 as f32 / s.scale, ((lp.0 >> 16) & 0xffff) as i16 as f32 / s.scale);
                s.field.focused = s.field.contains(x, y);
                if s.field.focused { s.field.click(&s.gfx, x, unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0); }
                redraw(hwnd);
            }
            _ => match s.field.message(&s.gfx, hwnd, msg, wp, lp, s.scale) {
                Outcome::Ignored => return false,
                Outcome::Redraw => {
                    s.caret_on = true;
                    unsafe { let _ = SetWindowTextW(hwnd, &HSTRING::from(format!("field: {}", s.field.edit.text))); }
                    redraw(hwnd);
                }
                Outcome::Submit(_) | Outcome::Cancel => redraw(hwnd),
            },
        }
        true
    });
    if used { LRESULT(0) } else { unsafe { DefWindowProcW(hwnd, msg, wp, lp) } }
}

pub fn field_test() -> Result<()> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: w!("PebbleNativeFieldTest"),
            hCursor: LoadCursorW(None, IDC_IBEAM)?, ..Default::default()
        });
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), w!("PebbleNativeFieldTest"), w!("field: "), WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT, CW_USEDEFAULT, 560, 180, None, None, Some(instance.into()), None)?;
        let scale = GetDpiForWindow(hwnd) as f32 / 96.0;
        let gfx = Gfx::new()?;
        let surface = Surface::new(&gfx, (560.0 * scale) as u32, (180.0 * scale) as u32)?;
        let mut field = Field::new(Font::new("Segoe UI Variable Text", 14.0), "Type here: emoji (Win+.), an IME, Ctrl+Z…", 20.0, 30.0, 500.0, 36.0);
        field.focused = true;
        S.with(|c| *c.borrow_mut() = Some(State { gfx, surface, field, scale, caret_on: true }));
        SetTimer(Some(hwnd), 1, 530, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
