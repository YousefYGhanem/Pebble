// A text field (one line, or a multi-line area for notes): the editing model (edit.rs) drawn with DirectWrite, fed by a window's keyboard, mouse and IME
// messages. The window passes its messages to `message`; the field says whether it used them and when to redraw.
use crate::edit::{Edit, Effect, Key};
use crate::gfx::{Canvas, Font, Gfx};
use crate::Color;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_END, VK_ESCAPE, VK_DOWN, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_UP};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

pub struct Field {
    pub edit: Edit,
    pub font: Font,
    pub placeholder: String,
    /// where it sits on screen, in app px (`Canvas::on_screen`)
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub focused: bool,
    /// only its words: whoever draws it draws what it sits on (Pip's message box)
    pub bare: bool,
    /// an empty one starts at its right edge (a language written from right to left)
    from_right: bool,
    /// how far the text is scrolled left (a line) or up (an area) so the caret stays in view; less than 0 when a line
    /// that reads from right to left leaves room on its left
    scroll: f32,
    /// a high surrogate waiting for its pair (WM_CHAR sends emoji in two halves)
    surrogate: Option<u16>,
}

/// What the window should do after a message.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome { Ignored, Redraw, Submit(String), Cancel }

/// An area's inner margin, app px.
const AREA_PAD: f32 = 10.0;

fn utf16_index(s: &str, byte: usize) -> usize { s[..byte].encode_utf16().count() }
fn byte_index(s: &str, u16i: usize) -> usize {
    let mut n = 0;
    for (b, c) in s.char_indices() {
        if n >= u16i { return b }
        n += c.len_utf16();
    }
    s.len()
}

/// Two ends, the left one first.
fn ends(a: f32, b: f32) -> (f32, f32) { (a.min(b), a.max(b)) }

/// A field you type in is lit: a line in the accent and a soft ring round it.
pub fn focus_ring(c: &Canvas, f: crate::layout::Frame, r: f32, accent: Color) -> Result<()> {
    c.stroke(&c.gfx.rrect(f.x - 1.5, f.y - 1.5, f.w + 3.0, f.h + 3.0, r + 1.5, r + 1.5)?, accent.alpha(0.24), 3.0);
    c.stroke(&c.gfx.rrect(f.x + 0.5, f.y + 0.5, f.w - 1.0, f.h - 1.0, r - 0.5, r - 0.5)?, accent, 1.0);
    Ok(())
}

impl Field {
    pub fn new(font: Font, placeholder: &str, x: f32, y: f32, w: f32, h: f32) -> Field {
        Field { edit: Edit::default(), font, placeholder: placeholder.into(), x, y, w, h, focused: false, bare: false, from_right: false, scroll: 0.0, surrogate: None }
    }

    /// A multi-line area: wraps, keeps line breaks, Enter starts a new line.
    pub fn area(font: Font, placeholder: &str, x: f32, y: f32, w: f32, h: f32) -> Field {
        let mut f = Field::new(font, placeholder, x, y, w, h);
        f.edit.multiline = true;
        f
    }

    fn wrapped(&self, gfx: &Gfx, s: &str) -> Result<crate::gfx::Text> { gfx.text(s, &self.font.clone().wrapped(), self.w - 2.0 * AREA_PAD) }

    /// The caret's byte offset in the shown text: after the composition while there is one.
    fn shown_caret(&self) -> usize {
        if self.edit.composing.is_empty() { self.edit.caret } else { self.edit.selection().0 + self.edit.composing.len() }
    }

    fn pad(&self) -> f32 { (self.h - self.font.size * 1.33) / 2.0 + 4.0 }

    /// The caret's x in app px (window coordinates), for drawing and for placing the IME's window.
    pub fn caret_x(&self, gfx: &Gfx) -> f32 {
        let shown = self.edit.shown();
        let x = gfx.text(&shown, &self.font, f32::INFINITY).map_or(0.0, |t| t.x_at(utf16_index(&shown, self.shown_caret())));
        self.x + self.pad() + x - self.scroll
    }

    pub fn draw(&mut self, c: &mut Canvas, surface: Color, text: Color, muted: Color, accent: Color, caret_on: bool) -> Result<()> {
        self.from_right = c.turned();
        c.flat(|c| if self.edit.multiline { self.draw_area(c, surface, text, muted, accent, caret_on) } else { self.draw_line(c, surface, text, muted, accent, caret_on) })
    }

    fn draw_line(&mut self, c: &mut Canvas, surface: Color, text: Color, muted: Color, accent: Color, caret_on: bool) -> Result<()> {
        let r = self.h / 2.0;
        self.plate(c, surface, accent, r.min(12.0))?;
        let shown = self.edit.shown();
        let pad = self.pad();
        let inner = self.w - 2.0 * pad;
        let t = c.gfx.text(if shown.is_empty() { &self.placeholder } else { &shown }, &self.font, f32::INFINITY)?;
        let cx = if shown.is_empty() { 0.0 } else { t.x_at(utf16_index(&shown, self.shown_caret())) };
        let (wide, right) = if shown.is_empty() { (0.0, self.from_right) } else { (t.width, t.rtl) };
        if wide <= inner { self.scroll = if right { wide - inner } else { 0.0 }; } else {
            // keep the caret in view
            if cx - self.scroll > inner { self.scroll = cx - inner; }
            if cx < self.scroll { self.scroll = cx; }
            self.scroll = self.scroll.clamp(0.0, wide - inner + 1.0);
        }
        let (tx, ty) = (self.x + pad - self.scroll, self.y + (self.h - t.height) / 2.0);
        let clip = c.gfx.rrect(self.x + pad - 1.0, self.y, inner + 2.0, self.h, 0.0, 0.0)?;
        c.layer(&clip, 1.0, |c| -> Result<()> {
            let (a, b) = self.edit.selection();
            if a != b && self.edit.composing.is_empty() {
                let (x0, x1) = ends(t.x_at(utf16_index(&shown, a)), t.x_at(utf16_index(&shown, b)));
                c.fill(&c.gfx.rrect(tx + x0, ty, x1 - x0, t.height, 2.0, 2.0)?, accent.alpha(0.35));
            }
            c.text(&t, if shown.is_empty() && right { tx - t.width } else { tx }, ty, if shown.is_empty() { muted } else { text });
            if !self.edit.composing.is_empty() {
                // the IME's text is underlined until it is committed
                let (x0, x1) = ends(t.x_at(utf16_index(&shown, a)), t.x_at(utf16_index(&shown, a + self.edit.composing.len())));
                c.fill(&c.gfx.rrect(tx + x0, ty + t.height - 1.5, x1 - x0, 1.5, 0.0, 0.0)?, text);
            }
            if self.focused && caret_on { c.fill(&c.gfx.rrect(tx + cx - 0.5, ty + 1.0, 1.5, t.height - 2.0, 0.0, 0.0)?, accent); }
            Ok(())
        })?
    }

    fn plate(&self, c: &Canvas, surface: Color, accent: Color, r: f32) -> Result<()> {
        if self.bare { return Ok(()) }
        c.fill(&c.gfx.rrect(self.x, self.y, self.w, self.h, r, r)?, surface);
        if self.focused { focus_ring(c, crate::layout::Frame { x: self.x, y: self.y, w: self.w, h: self.h }, r, accent)?; }
        Ok(())
    }

    fn draw_area(&mut self, c: &mut Canvas, surface: Color, text: Color, muted: Color, accent: Color, caret_on: bool) -> Result<()> {
        self.plate(c, surface, accent, 12.0)?;
        let shown = self.edit.shown();
        let t = self.wrapped(c.gfx, if shown.is_empty() { &self.placeholder } else { &shown })?;
        let (cx, cy, ch) = if shown.is_empty() { (0.0, 0.0, self.font.size * 1.33) } else { t.point_at(utf16_index(&shown, self.shown_caret())) };
        let inner = self.h - 2.0 * AREA_PAD;
        if cy + ch - self.scroll > inner { self.scroll = cy + ch - inner; }
        if cy < self.scroll { self.scroll = cy; }
        self.scroll = self.scroll.min((t.height - inner).max(0.0)).max(0.0);
        let (tx, ty) = (self.x + AREA_PAD + self.area_left(&t, shown.is_empty()), self.y + AREA_PAD - self.scroll);
        let empty_at = if shown.is_empty() && self.from_right { t.width } else { 0.0 };
        let clip = c.gfx.rrect(self.x, self.y + 4.0, self.w, self.h - 8.0, 0.0, 0.0)?;
        c.layer(&clip, 1.0, |c| -> Result<()> {
            let (a, b) = self.edit.selection();
            if a != b && self.edit.composing.is_empty() {
                // one box per line between the two ends
                let (p, q) = (t.point_at(utf16_index(&shown, a)), t.point_at(utf16_index(&shown, b)));
                let mut y = p.1;
                while y <= q.1 + 0.5 {
                    let (first, last) = ((y - p.1).abs() < 0.5, (y - q.1).abs() < 0.5);
                    let (start, end) = if t.rtl { (t.width, 0.0) } else { (0.0, t.width) };
                    let (x0, x1) = ends(if first { p.0 } else { start }, if last { q.0 } else { end });
                    let x1 = if last { x1 } else { x1.max(x0 + 4.0) };
                    c.fill(&c.gfx.rrect(tx + x0, ty + y, (x1 - x0).max(0.0), p.2, 2.0, 2.0)?, accent.alpha(0.35));
                    y += p.2.max(1.0);
                }
            }
            c.text(&t, tx, ty, if shown.is_empty() { muted } else { text });
            if self.focused && caret_on { c.fill(&c.gfx.rrect(tx + empty_at + cx - 0.5, ty + cy + 1.0, 1.5, ch - 2.0, 0.0, 0.0)?, accent); }
            Ok(())
        })?
    }

    /// How far an area's words sit from its left edge: words that read from right to left hang from the right one.
    fn area_left(&self, t: &crate::gfx::Text, empty: bool) -> f32 { if if empty { self.from_right } else { t.rtl } { self.w - 2.0 * AREA_PAD - t.width } else { 0.0 } }

    pub fn contains(&self, x: f32, y: f32) -> bool { x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h }

    /// A click at x app px (a one-line field).
    pub fn click(&mut self, gfx: &Gfx, x: f32, shift: bool) { self.click_at(gfx, x, self.y + self.h / 2.0, shift) }

    /// A click at (x, y) app px: focus, and put the caret there (shift extends the selection).
    pub fn click_at(&mut self, gfx: &Gfx, x: f32, y: f32, shift: bool) {
        self.focused = true;
        let i = if self.edit.multiline {
            self.wrapped(gfx, &self.edit.text).map_or(0, |t| t.index_at_point(x - self.x - AREA_PAD - self.area_left(&t, false), y - self.y - AREA_PAD + self.scroll))
        } else {
            gfx.text(&self.edit.text, &self.font, f32::INFINITY).map_or(0, |t| t.index_at(x - self.x - self.pad() + self.scroll))
        };
        self.edit.caret = byte_index(&self.edit.text, i);
        if !shift { self.edit.anchor = self.edit.caret; }
    }

    /// The window's keyboard and IME messages while the field has focus. scale: screen px per app px.
    pub fn message(&mut self, gfx: &Gfx, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, scale: f32) -> Outcome {
        if !self.focused { return Outcome::Ignored }
        let down = |vk: VIRTUAL_KEY| unsafe { GetKeyState(vk.0 as i32) } < 0;
        let effect = match msg {
            WM_KEYDOWN if self.edit.multiline && matches!(VIRTUAL_KEY(wp.0 as u16), VK_UP | VK_DOWN) => {
                // a line up or down, at the same x
                let Ok(t) = self.wrapped(gfx, &self.edit.text) else { return Outcome::Ignored };
                let (x, y, h) = t.point_at(utf16_index(&self.edit.text, self.edit.caret));
                let y = if VIRTUAL_KEY(wp.0 as u16) == VK_UP { y - h / 2.0 } else { y + h * 1.5 };
                self.edit.caret = if y < 0.0 { 0 } else if y > t.height { self.edit.text.len() } else { byte_index(&self.edit.text, t.index_at_point(x, y)) };
                if !down(VK_SHIFT) { self.edit.anchor = self.edit.caret; }
                return Outcome::Redraw;
            }
            WM_KEYDOWN => {
                let rtl = crate::gfx::reads_rtl(&self.edit.text); // then the next letter is to the left
                let key = match VIRTUAL_KEY(wp.0 as u16) {
                    VK_LEFT if rtl => Key::Right, VK_RIGHT if rtl => Key::Left, VK_LEFT => Key::Left, VK_RIGHT => Key::Right, VK_HOME => Key::Home, VK_END => Key::End,
                    VK_BACK => Key::Backspace, VK_DELETE => Key::Delete, VK_RETURN => Key::Enter, VK_ESCAPE => Key::Escape,
                    VIRTUAL_KEY(0x41) => Key::A, VIRTUAL_KEY(0x43) => Key::C, VIRTUAL_KEY(0x58) => Key::X, VIRTUAL_KEY(0x56) => Key::V,
                    VIRTUAL_KEY(0x5A) => Key::Z, VIRTUAL_KEY(0x59) => Key::Y,
                    _ => return Outcome::Ignored,
                };
                self.edit.key(key, down(VK_CONTROL), down(VK_SHIFT))
            }
            WM_CHAR => {
                let u = wp.0 as u16;
                if (0xD800..0xDC00).contains(&u) { self.surrogate = Some(u); return Outcome::Ignored }
                let units: Vec<u16> = self.surrogate.take().into_iter().chain(std::iter::once(u)).collect();
                let s = String::from_utf16_lossy(&units);
                if s.chars().all(char::is_control) { return Outcome::Ignored } // Backspace, Enter, Ctrl+letters come as WM_KEYDOWN
                self.edit.insert(&s)
            }
            WM_IME_STARTCOMPOSITION => { self.place_ime(gfx, hwnd, scale); return Outcome::Ignored }
            WM_IME_COMPOSITION => {
                let flags = lp.0 as u32;
                let himc = unsafe { ImmGetContext(hwnd) };
                let read = |what: IME_COMPOSITION_STRING| unsafe {
                    let bytes = ImmGetCompositionStringW(himc, what, None, 0);
                    if bytes <= 0 { return String::new() }
                    let mut buf = vec![0u16; bytes as usize / 2];
                    ImmGetCompositionStringW(himc, what, Some(buf.as_mut_ptr().cast()), bytes as u32);
                    String::from_utf16_lossy(&buf)
                };
                if flags & GCS_RESULTSTR.0 != 0 { self.edit.composing.clear(); self.edit.insert(&read(GCS_RESULTSTR)); }
                if flags & GCS_COMPSTR.0 != 0 { self.edit.composing = read(GCS_COMPSTR); }
                unsafe { let _ = ImmReleaseContext(hwnd, himc); }
                self.place_ime(gfx, hwnd, scale);
                return Outcome::Redraw; // handled: DefWindowProc would also send the result as WM_CHARs
            }
            WM_IME_ENDCOMPOSITION => { self.edit.composing.clear(); return Outcome::Redraw }
            _ => return Outcome::Ignored,
        };
        match effect {
            Effect::None => Outcome::Redraw,
            Effect::Changed => Outcome::Redraw,
            Effect::Copy(s) => { crate::clipboard::set_text(hwnd, &s); Outcome::Redraw }
            Effect::Paste => { if let Some(s) = crate::clipboard::text(hwnd) { self.edit.insert(&s); } Outcome::Redraw }
            Effect::Submit => Outcome::Submit(self.edit.text.clone()),
            Effect::Cancel => Outcome::Cancel,
        }
    }

    /// The IME's composition and candidate windows open at the caret.
    fn place_ime(&self, gfx: &Gfx, hwnd: HWND, scale: f32) {
        let x = (self.caret_x(gfx) * scale) as i32;
        let (top, bottom) = ((self.y * scale) as i32, ((self.y + self.h) * scale) as i32);
        unsafe {
            let himc = ImmGetContext(hwnd);
            let _ = ImmSetCompositionWindow(himc, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: POINT { x, y: top }, rcArea: RECT::default() });
            let _ = ImmSetCandidateWindow(himc, &CANDIDATEFORM {
                dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: POINT { x, y: bottom },
                rcArea: RECT { left: x, top, right: x + 1, bottom },
            });
            let _ = ImmReleaseContext(hwnd, himc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_and_byte_positions_round_trip() {
        let s = "a😀é";
        assert_eq!(utf16_index(s, 1), 1);
        assert_eq!(utf16_index(s, 5), 3); // the emoji is two UTF-16 units
        assert_eq!(byte_index(s, 3), 5);
        assert_eq!(byte_index(s, 99), s.len());
    }
}
