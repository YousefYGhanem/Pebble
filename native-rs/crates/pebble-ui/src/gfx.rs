// Drawing: Direct2D into a 32-bit premultiplied bitmap (a GDI DIB section), which the layered island window is updated
// from, or saved as a PNG (`--shots`). Text is DirectWrite (Windows' own shaping), grayscale-antialiased because the pixels are see-through. Everything is in app px; `scale` maps them to the
// screen's pixels.
use pebble_core::theme::Color;
use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::core::{HSTRING, Interface, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

fn color(c: Color) -> D2D1_COLOR_F { D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a } }
fn v(x: f32, y: f32) -> Vector2 { Vector2 { x, y } }

/// The factories, shared by every surface.
pub struct Gfx {
    pub d2d: ID2D1Factory,
    pub dwrite: IDWriteFactory,
    /// texts laid out lately, and before that (see `text`)
    laid: RefCell<[HashMap<TextKey, Text>; 2]>,
}

/// The text, its font (family, size, weight, wrap, lines, spacing), the width it had, the language.
type TextKey = (String, String, u32, u16, bool, u32, u32, u32, &'static str);

/// Its first letter is written from right to left (Arabic, Hebrew), as `dir="auto"` decides.
pub fn reads_rtl(s: &str) -> bool {
    s.chars().find_map(|c| match c {
        '\u{200F}' | '\u{0590}'..='\u{065F}' | '\u{066A}'..='\u{06EF}' | '\u{06FA}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFE}' => Some(true),
        c if c == '\u{200E}' || c.is_alphabetic() => Some(false),
        _ => None,
    }).unwrap_or(false)
}

impl Gfx {
    pub fn new() -> Result<Gfx> {
        unsafe {
            Ok(Gfx {
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                laid: Default::default(),
            })
        }
    }

    /// A path in app px (see `PathBuilder`).
    pub fn path(&self) -> Result<PathBuilder> {
        unsafe {
            let geo = self.d2d.CreatePathGeometry()?;
            let sink = geo.Open()?;
            sink.SetFillMode(D2D1_FILL_MODE_WINDING);
            Ok(PathBuilder { geo, sink, open: false })
        }
    }

    /// A rounded rectangle with its own top and bottom radii.
    pub fn rrect(&self, x: f32, y: f32, w: f32, h: f32, rt: f32, rb: f32) -> Result<Path> {
        let k = 0.5523;
        let mut p = self.path()?;
        p.move_to(x + rt, y);
        p.line_to(x + w - rt, y);
        p.cubic_to(x + w - rt + rt * k, y, x + w, y + rt - rt * k, x + w, y + rt);
        p.line_to(x + w, y + h - rb);
        p.cubic_to(x + w, y + h - rb + rb * k, x + w - rb + rb * k, y + h, x + w - rb, y + h);
        p.line_to(x + rb, y + h);
        p.cubic_to(x + rb - rb * k, y + h, x, y + h - rb + rb * k, x, y + h - rb);
        p.line_to(x, y + rt);
        p.cubic_to(x, y + rt - rt * k, x + rt - rt * k, y, x + rt, y);
        p.finish()
    }

    /// Lays a line (or a wrapped paragraph, given max_w) out in a font. A page asks for the same texts at every frame, so
    /// the last ones are kept: up to 256, and the 256 before them until they are asked for again.
    pub fn text(&self, s: &str, font: &Font, max_w: f32) -> Result<Text> {
        let key = (s.to_string(), font.family.clone(), font.size.to_bits(), font.weight, font.wrap, font.max_lines, font.spacing.to_bits(), max_w.to_bits(), pebble_core::i18n::language());
        let mut laid = self.laid.borrow_mut();
        if let Some(t) = laid[0].get(&key) { return Ok(t.clone()) }
        let t = match laid[1].remove(&key) { Some(t) => t, None => self.lay(s, font, max_w, |_| Ok(()))? };
        if laid[0].len() >= 256 { laid[1] = std::mem::take(&mut laid[0]); }
        laid[0].insert(key, t.clone());
        Ok(t)
    }

    /// A wrapped paragraph of runs, each plain, bold, italic or code (Markdown answers).
    pub fn rich(&self, runs: &[(String, Span)], font: &Font, max_w: f32) -> Result<Text> {
        let s: String = runs.iter().map(|(t, _)| t.as_str()).collect();
        self.lay(&s, font, max_w, |layout| unsafe {
            let mut at = 0u32;
            for (t, span) in runs {
                let n = t.encode_utf16().count() as u32;
                let range = DWRITE_TEXT_RANGE { startPosition: at, length: n };
                match span {
                    Span::Plain => {}
                    Span::Bold => layout.SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD, range)?,
                    Span::Italic => layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range)?,
                    Span::Code => { layout.SetFontFamilyName(w!("Cascadia Mono"), range)?; layout.SetFontSize(font.size * 0.9, range)?; }
                }
                at += n;
            }
            Ok(())
        })
    }

    fn lay(&self, s: &str, font: &Font, max_w: f32, style: impl FnOnce(&IDWriteTextLayout) -> Result<()>) -> Result<Text> {
        unsafe {
            let weight = DWRITE_FONT_WEIGHT(font.weight as i32);
            let format = self.dwrite.CreateTextFormat(&HSTRING::from(font.family.as_str()), None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, font.size, &HSTRING::from(pebble_core::i18n::language()))?;
            let rtl = reads_rtl(s);
            if rtl { format.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?; }
            format.SetWordWrapping(if font.wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
            if (!font.wrap || font.max_lines > 0) && max_w.is_finite() {
                // one line that doesn't fit ends in "…"
                let sign = self.dwrite.CreateEllipsisTrimmingSign(&format)?;
                format.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &sign)?;
            }
            let wide: Vec<u16> = s.encode_utf16().collect();
            // shortcut: the line height is estimated (Segoe UI's is about 1.33 em), fine for the island's fonts
            let max_h = if font.max_lines > 0 { font.max_lines as f32 * font.size * 1.33 + 1.0 } else { 100_000.0 };
            // (a line gets half a pixel more: a button as wide as its own words loses a hair in the sums, and "…" would end it)
            let room = if max_w.is_finite() { if font.wrap { max_w } else { max_w + 0.5 } } else if rtl { 4096.0 } else { 100_000.0 }; // (right to left it starts at the far end: a near one, for exact places)
            let layout = self.dwrite.CreateTextLayout(&wide, &format, room, max_h)?;
            style(&layout)?;
            if font.spacing != 0.0 && !rtl { layout.cast::<IDWriteTextLayout1>()?.SetCharacterSpacing(0.0, font.spacing * font.size, 0.0, DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 })?; }
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            let mut lines = [DWRITE_LINE_METRICS::default(); 1];
            let mut count = 0;
            let _ = layout.GetLineMetrics(Some(&mut lines), &mut count); // fails with "buffer too small" past one line: the first is enough
            let height = if font.max_lines > 0 { m.height.min(max_h - 1.0) } else { m.height };
            let width = if font.wrap { m.width } else { m.widthIncludingTrailingWhitespace.min(max_w) };
            let left = if rtl { room - width } else { m.left.max(0.0) };
            Ok(Text { layout, width, left, rtl, height, baseline: lines[0].baseline, lines: m.lineCount.min(if font.max_lines > 0 { font.max_lines } else { u32::MAX }) })
        }
    }
}

/// How a run of a rich paragraph looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Span { #[default] Plain, Bold, Italic, Code }

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub family: String,
    pub size: f32,
    /// 400 regular, 600 semibold, 700 bold
    pub weight: u16,
    pub wrap: bool,
    /// wrapped text: at most this many lines, the last ending in "…" (0: no limit)
    pub max_lines: u32,
    /// between the letters, in em (big numbers sit closer)
    pub spacing: f32,
}

impl Font {
    pub fn new(family: &str, size: f32) -> Font { Font { family: family.into(), size, weight: 400, wrap: false, max_lines: 0, spacing: 0.0 } }
    pub fn spaced(self, em: f32) -> Font { Font { spacing: em, ..self } }
    pub fn bold(self) -> Font { Font { weight: 700, ..self } }
    pub fn lines(self, n: u32) -> Font { Font { wrap: true, max_lines: n, ..self } }
    pub fn semibold(self) -> Font { Font { weight: 600, ..self } }
    pub fn wrapped(self) -> Font { Font { wrap: true, ..self } }
}

/// Laid-out text: its size in app px, and where its first baseline sits.
#[derive(Clone)]
pub struct Text {
    layout: IDWriteTextLayout,
    /// where its left edge sits in the layout's own box
    left: f32,
    /// it is read from right to left
    pub rtl: bool,
    pub width: f32,
    pub height: f32,
    pub baseline: f32,
    pub lines: u32,
}

impl Text {
    /// The x of the caret before UTF-16 position i (the end when past it).
    pub fn x_at(&self, i: usize) -> f32 {
        let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        unsafe { let _ = self.layout.HitTestTextPosition(i as u32, false, &mut x, &mut y, &mut m); }
        x - self.left
    }

    /// The UTF-16 position nearest to x (a click in a field).
    pub fn index_at(&self, x: f32) -> usize { self.index_at_point(x, 1.0) }

    /// The caret before UTF-16 position i: its top-left (x, y) and the line's height.
    pub fn point_at(&self, i: usize) -> (f32, f32, f32) {
        let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        unsafe { let _ = self.layout.HitTestTextPosition(i as u32, false, &mut x, &mut y, &mut m); }
        (x - self.left, m.top, m.height)
    }

    /// The UTF-16 position nearest to (x, y) in wrapped text.
    pub fn index_at_point(&self, x: f32, y: f32) -> usize {
        let (mut trailing, mut inside, mut m) = (windows::core::BOOL(0), windows::core::BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        unsafe { let _ = self.layout.HitTestPoint(x + self.left, y, &mut trailing, &mut inside, &mut m); }
        (m.textPosition + if trailing.as_bool() { m.length } else { 0 }) as usize
    }
}

pub struct PathBuilder {
    geo: ID2D1PathGeometry,
    sink: ID2D1GeometrySink,
    open: bool,
}

impl PathBuilder {
    fn end(&mut self, closed: bool) {
        if self.open { unsafe { self.sink.EndFigure(if closed { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN }) }; self.open = false; }
    }
    pub fn move_to(&mut self, x: f32, y: f32) {
        self.end(false);
        unsafe { self.sink.BeginFigure(v(x, y), D2D1_FIGURE_BEGIN_FILLED) };
        self.open = true;
    }
    pub fn line_to(&mut self, x: f32, y: f32) { unsafe { self.sink.AddLine(v(x, y)) } }
    pub fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        unsafe { self.sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT { point1: v(x1, y1), point2: v(x, y) }) }
    }
    pub fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        unsafe { self.sink.AddBezier(&D2D1_BEZIER_SEGMENT { point1: v(x1, y1), point2: v(x2, y2), point3: v(x, y) }) }
    }
    pub fn close(&mut self) { self.end(true) }
    /// SVG's elliptical arc to (x, y): radii, x-axis rotation (degrees), the large-arc and sweep flags.
    pub fn arc_to(&mut self, rx: f32, ry: f32, rotation: f32, large: bool, sweep: bool, x: f32, y: f32) {
        unsafe {
            self.sink.AddArc(&D2D1_ARC_SEGMENT {
                point: v(x, y), size: D2D_SIZE_F { width: rx, height: ry }, rotationAngle: rotation,
                sweepDirection: if sweep { D2D1_SWEEP_DIRECTION_CLOCKWISE } else { D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE },
                arcSize: if large { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL },
            })
        }
    }
    /// An elliptical arc around (cx, cy) from angle a0 to a1 (radians, clockwise on screen), joined to the current
    /// point by a line (or starting a figure); cubic pieces of at most 90°.
    pub fn arc(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32) {
        let pt = |a: f32| (cx + rx * a.cos(), cy + ry * a.sin());
        let (x0, y0) = pt(a0);
        if self.open { self.line_to(x0, y0) } else { self.move_to(x0, y0) }
        let n = ((a1 - a0).abs() / std::f32::consts::FRAC_PI_2).ceil().max(1.0) as usize;
        let step = (a1 - a0) / n as f32;
        let k = 4.0 / 3.0 * (step / 4.0).tan();
        for i in 0..n {
            let (s0, s1) = (a0 + step * i as f32, a0 + step * (i + 1) as f32);
            let (p0, p1) = (pt(s0), pt(s1));
            self.cubic_to(p0.0 - k * rx * s0.sin(), p0.1 + k * ry * s0.cos(), p1.0 + k * rx * s1.sin(), p1.1 - k * ry * s1.cos(), p1.0, p1.1);
        }
    }
    /// An open figure stays open (a line to stroke); call `close` first for a shape.
    pub fn finish(mut self) -> Result<Path> {
        self.end(false);
        unsafe { self.sink.Close()? };
        Ok(Path(self.geo.cast()?))
    }
}

#[derive(Clone)]
pub struct Path(ID2D1Geometry);

impl Path {
    /// How long its outline is.
    pub fn length(&self) -> Result<f32> { unsafe { self.0.ComputeLength(None, 0.05) } }
}

/// A bitmap drawn by Direct2D: the island window's pixels, or a `--shots` image.
pub struct Surface {
    pub width: u32,
    pub height: u32,
    pub dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    rt: ID2D1DCRenderTarget,
    /// the rows from the top that are drawn (see `reach`)
    rows: u32,
}

impl Surface {
    pub fn new(gfx: &Gfx, width: u32, height: u32) -> Result<Surface> {
        unsafe {
            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = width as i32;
            bmi.bmiHeader.biHeight = -(height as i32); // top-down
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, bitmap.into());
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, // the hardware target spends ~200 ms creating a D3D device at start; the island is small
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt = gfx.d2d.CreateDCRenderTarget(&props)?;
            rt.BindDC(dc, &RECT { left: 0, top: 0, right: width as i32, bottom: height as i32 })?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(Surface { width, height, dc, bitmap, bits: bits as *mut u8, rt, rows: height })
        }
    }

    /// Only the top `rows` screen px hold anything from now on: the rest is cleared once and not drawn again.
    /// Direct2D copies every row it is bound to at each frame, so a small island in a tall window costs far less.
    pub fn reach(&mut self, rows: u32) -> Result<()> {
        let rows = rows.min(self.height).next_multiple_of(64).min(self.height); // in steps: binding other rows allocates
        if rows == self.rows { return Ok(()) }
        unsafe {
            self.rt.BindDC(self.dc, &RECT { left: 0, top: 0, right: self.width as i32, bottom: rows as i32 })?;
            if rows < self.rows {
                let row = (self.width * 4) as usize;
                std::ptr::write_bytes(self.bits.add(rows as usize * row), 0, (self.rows - rows) as usize * row);
            }
        }
        self.rows = rows;
        Ok(())
    }

    pub fn rows(&self) -> u32 { self.rows }

    /// Draws a frame: clears to transparent, then `paint` draws in app px at `scale`.
    pub fn draw(&mut self, gfx: &Gfx, scale: f32, paint: impl FnOnce(&mut Canvas) -> Result<()>) -> Result<()> {
        unsafe {
            self.rt.BeginDraw();
            self.rt.Clear(Some(&D2D1_COLOR_F::default()));
            let brush = self.rt.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            let mut c = Canvas { rt: self.rt.clone().cast()?, gfx, brush, scale, tf: Affine::IDENTITY, turned: false };
            c.apply();
            let r = paint(&mut c);
            self.rt.EndDraw(None, None)?;
            r
        }
    }

    /// What was drawn last is kept, down to `rows` screen px: `overlay` draws on top of it, again and again.
    pub fn keep(&self, rows: u32, into: &mut Vec<u8>) {
        into.clear();
        into.extend_from_slice(&self.pixels()[..(rows.min(self.height) * self.width * 4) as usize]);
    }

    /// Puts what `keep` kept back.
    pub fn restore(&mut self, kept: &[u8]) {
        let n = kept.len().min((self.width * self.height * 4) as usize);
        unsafe { std::ptr::copy_nonoverlapping(kept.as_ptr(), self.bits, n) };
    }

    /// Lays c over single pixels, each (its place from the top left, how much of c: 0–1). No Direct2D: its software
    /// target runs on Windows' software GPU, too dear for a few pixels that change at every frame.
    pub fn tint(&mut self, c: Color, dots: impl Iterator<Item = (usize, f32)>) {
        let all = unsafe { std::slice::from_raw_parts_mut(self.bits, (self.width * self.height * 4) as usize) }.as_chunks_mut::<4>().0;
        for (at, a) in dots {
            let Some(px) = all.get_mut(at) else { continue };
            for (d, s) in px.iter_mut().zip([c.b, c.g, c.r, 1.0]) { *d = (s * 255.0 * a + *d as f32 * (1.0 - a) + 0.5) as u8; }
        }
    }

    /// Lays a small premultiplied picture (w px wide) over the pixels, its top left at (x, y).
    pub fn stamp(&mut self, x: usize, y: usize, w: usize, bgra: &[u8]) {
        let all = unsafe { std::slice::from_raw_parts_mut(self.bits, (self.width * self.height * 4) as usize) };
        let across = w.min((self.width as usize).saturating_sub(x)) * 4;
        for (row, src) in bgra.chunks_exact((w * 4).max(1)).enumerate().take((self.height as usize).saturating_sub(y)) {
            let at = ((y + row) * self.width as usize + x) * 4;
            if across == 0 { break }
            for (d, s) in all[at..at + across].as_chunks_mut::<4>().0.iter_mut().zip(src.as_chunks::<4>().0) {
                let rest = 255 - s[3] as u32;
                for (d, s) in d.iter_mut().zip(s) { *d = (*s as u32 + (*d as u32 * rest + 127) / 255).min(255) as u8; }
            }
        }
    }

    /// Puts what `keep` kept back and draws on top, without drawing the rest again (a dancing Pip).
    pub fn overlay(&mut self, gfx: &Gfx, scale: f32, kept: &[u8], paint: impl FnOnce(&mut Canvas) -> Result<()>) -> Result<()> {
        self.restore(kept);
        unsafe {
            self.rt.BeginDraw();
            let brush = self.rt.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            let mut c = Canvas { rt: self.rt.clone().cast()?, gfx, brush, scale, tf: Affine::IDENTITY, turned: false };
            c.apply();
            let r = paint(&mut c);
            self.rt.EndDraw(None, None)?;
            r
        }
    }

    /// The pixels, BGRA premultiplied, top row first.
    pub fn pixels(&self) -> &[u8] { unsafe { std::slice::from_raw_parts(self.bits, (self.width * self.height * 4) as usize) } }

    pub fn save_png(&self, file: &std::path::Path) -> std::io::Result<()> {
        // premultiplied BGRA → straight RGBA
        let rgba: Vec<u8> = self.pixels().as_chunks::<4>().0.iter().flat_map(|p| {
            let a = p[3] as f32 / 255.0;
            let un = |c: u8| if a > 0.0 { (c as f32 / a).round().min(255.0) as u8 } else { 0 };
            [un(p[2]), un(p[1]), un(p[0]), p[3]]
        }).collect();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(file)?), self.width, self.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(&rgba)?;
        Ok(())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

/// What a frame draws with. Coordinates are app px.
pub struct Canvas<'a> {
    rt: ID2D1RenderTarget,
    pub gfx: &'a Gfx,
    brush: ID2D1SolidColorBrush,
    pub scale: f32,
    /// the current transform in app px (the screen's scale is applied on top)
    tf: Affine,
    /// drawn as in a mirror, for a language written from right to left (see `turn`)
    turned: bool,
}

/// A 2D affine transform: x' = a·x + c·y + e, y' = b·x + d·y + f.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine { pub a: f32, pub b: f32, pub c: f32, pub d: f32, pub e: f32, pub f: f32 }

impl Affine {
    pub const IDENTITY: Affine = Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    pub fn translate(x: f32, y: f32) -> Affine { Affine { e: x, f: y, ..Self::IDENTITY } }
    pub fn scale(sx: f32, sy: f32) -> Affine { Affine { a: sx, d: sy, ..Self::IDENTITY } }
    pub fn rotate(rad: f32) -> Affine { let (s, c) = rad.sin_cos(); Affine { a: c, b: s, c: -s, d: c, e: 0.0, f: 0.0 } }
    /// `self` then `next` (like canvas: translate(...); rotate(...) is translate.then(rotate) applied to points inside-out)
    pub fn then(self, inner: Affine) -> Affine {
        Affine {
            a: self.a * inner.a + self.c * inner.b, b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d, d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e, f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }
}

impl Canvas<'_> {
    fn apply(&self) { self.set(self.tf) }

    fn set(&self, tf: Affine) {
        let t = Affine::scale(self.scale, self.scale).then(tf);
        unsafe { self.rt.SetTransform(&Matrix3x2 { m11: t.a, m12: t.b, m21: t.c, m22: t.d, m31: t.e, m32: t.f }) };
    }

    fn solid(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&color(c)) };
        &self.brush
    }

    /// Draws `f` with `t` applied inside the current transform (canvas's save / translate / restore).
    pub fn with<R>(&mut self, t: Affine, f: impl FnOnce(&mut Self) -> R) -> R {
        let old = self.tf;
        self.tf = old.then(t);
        self.apply();
        let r = f(self);
        self.tf = old;
        self.apply();
        r
    }

    /// Mirrors what is drawn from now on about the middle of (x, w); once more puts it back. A page is laid out left to
    /// right and comes out right to left: shapes are mirrored, words and pictures only change place (`text`, `image_in`).
    pub fn turn(&mut self, x: f32, w: f32) {
        self.tf = self.tf.then(Affine { a: -1.0, e: 2.0 * x + w, ..Affine::IDENTITY });
        self.turned = !self.turned;
        self.apply();
    }
    pub fn turned(&self) -> bool { self.turned }

    /// `f` draws in the box (x, w) as it is, on a turned canvas too: a logo, a dial, a player, code.
    pub fn upright<R>(&mut self, x: f32, w: f32, f: impl FnOnce(&mut Self) -> R) -> R {
        if !self.turned { return f(self) }
        self.turn(x, w);
        let r = f(self);
        self.turn(x, w);
        r
    }

    /// Where the box (x, w) starts on screen, in app px.
    pub fn on_screen(&self, x: f32, w: f32) -> f32 { let at = |x: f32| self.tf.a * x + self.tf.e; at(x).min(at(x + w)) }

    /// `f` draws in screen places (app px), whatever the transform is now.
    pub fn flat<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let (tf, turned) = (std::mem::replace(&mut self.tf, Affine::IDENTITY), std::mem::replace(&mut self.turned, false));
        self.apply();
        let r = f(self);
        (self.tf, self.turned) = (tf, turned);
        self.apply();
        r
    }

    /// On a turned canvas: `f` draws the box (x, w) unmirrored, in its mirrored place.
    fn facing(&self, x: f32, w: f32, f: impl FnOnce()) {
        if !self.turned { return f() }
        self.set(self.tf.then(Affine { a: -1.0, e: 2.0 * x + w, ..Affine::IDENTITY }));
        f();
        self.apply();
    }

    /// Everything drawn until `pop_clip` is cut to the rectangle (a scrolled list). Always pair it with `pop_clip`.
    pub fn push_clip(&self, x: f32, y: f32, w: f32, h: f32) {
        unsafe { self.rt.PushAxisAlignedClip(&D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }, D2D1_ANTIALIAS_MODE_ALIASED) };
    }

    pub fn pop_clip(&self) { unsafe { self.rt.PopAxisAlignedClip() } }

    pub fn fill(&self, p: &Path, c: Color) { unsafe { self.rt.FillGeometry(&p.0, self.solid(c), None) } }

    pub fn stroke(&self, p: &Path, c: Color, width: f32) { unsafe { self.rt.DrawGeometry(&p.0, self.solid(c), width, None) } }

    /// A round-capped line (Pip's happy eyes, checkmarks).
    pub fn stroke_round(&self, p: &Path, c: Color, width: f32) -> Result<()> {
        unsafe { self.rt.DrawGeometry(&p.0, self.solid(c), width, &self.round()?) };
        Ok(())
    }

    fn round(&self) -> Result<ID2D1StrokeStyle> {
        unsafe {
            self.gfx.d2d.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, ..Default::default()
            }, None)
        }
    }

    /// A dashed round-capped line: `dash` and `gap` in px, the pattern moved along by `offset` px (a running line).
    pub fn stroke_dashed(&self, p: &Path, c: Color, width: f32, dash: f32, gap: f32, offset: f32) -> Result<()> {
        unsafe {
            let style = self.gfx.d2d.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND,
                dashStyle: D2D1_DASH_STYLE_CUSTOM, dashOffset: offset / width, ..Default::default()
            }, Some(&[dash / width, gap / width]))?;
            self.rt.DrawGeometry(&p.0, self.solid(c), width, &style);
        }
        Ok(())
    }

    /// A dashed line with square ends, `dash` and `gap` in px (the running light: many strokes add up to a fade).
    pub fn stroke_dash_flat(&self, p: &Path, c: Color, width: f32, dash: f32, gap: f32, offset: f32) -> Result<()> {
        unsafe {
            let style = self.gfx.d2d.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES {
                dashStyle: D2D1_DASH_STYLE_CUSTOM, dashOffset: offset / width, miterLimit: 10.0, ..Default::default()
            }, Some(&[dash / width, gap / width]))?;
            self.rt.DrawGeometry(&p.0, self.solid(c), width, &style);
        }
        Ok(())
    }

    /// A gradient round (cx, cy): `stops` from the middle (0) to rx, ry away (1).
    fn radial(&self, cx: f32, cy: f32, rx: f32, ry: f32, stops: &[(f32, Color)]) -> Result<ID2D1RadialGradientBrush> {
        unsafe {
            let stops: Vec<_> = stops.iter().map(|(p, c)| D2D1_GRADIENT_STOP { position: *p, color: color(*c) }).collect();
            let coll = self.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            self.rt.CreateRadialGradientBrush(&D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES { center: v(cx, cy), gradientOriginOffset: v(0.0, 0.0), radiusX: rx, radiusY: ry }, None, &coll)
        }
    }

    /// Fills p with a gradient round (cx, cy).
    pub fn fill_radial(&self, p: &Path, cx: f32, cy: f32, rx: f32, ry: f32, stops: &[(f32, Color)]) -> Result<()> {
        unsafe { self.rt.FillGeometry(&p.0, &self.radial(cx, cy, rx, ry, stops)?, None) };
        Ok(())
    }

    /// Strokes p with a gradient round (cx, cy).
    pub fn stroke_radial(&self, p: &Path, cx: f32, cy: f32, r: f32, stops: &[(f32, Color)], width: f32) -> Result<()> {
        unsafe { self.rt.DrawGeometry(&p.0, &self.radial(cx, cy, r, r, stops)?, width, None) };
        Ok(())
    }

    pub fn circle(&self, cx: f32, cy: f32, r: f32, c: Color) {
        unsafe { self.rt.FillEllipse(&D2D1_ELLIPSE { point: v(cx, cy), radiusX: r, radiusY: r }, self.solid(c)) }
    }

    fn linear(&self, [x0, y0, x1, y1]: [f32; 4], stops: &[(f32, Color)]) -> Result<ID2D1LinearGradientBrush> {
        unsafe {
            let stops: Vec<_> = stops.iter().map(|(p, c)| D2D1_GRADIENT_STOP { position: *p, color: color(*c) }).collect();
            let coll = self.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            self.rt.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v(x0, y0), endPoint: v(x1, y1) }, None, &coll)
        }
    }

    /// Fills p with a gradient along the line (x0, y0, x1, y1).
    pub fn fill_linear(&self, p: &Path, line: [f32; 4], stops: &[(f32, Color)]) -> Result<()> {
        unsafe { self.rt.FillGeometry(&p.0, &self.linear(line, stops)?, None) };
        Ok(())
    }

    /// Strokes p, round-capped, with a gradient along the line (x0, y0, x1, y1).
    pub fn stroke_linear(&self, p: &Path, line: [f32; 4], stops: &[(f32, Color)], width: f32) -> Result<()> {
        unsafe { self.rt.DrawGeometry(&p.0, &self.linear(line, stops)?, width, &self.round()?) };
        Ok(())
    }

    fn vertical(&self, y0: f32, top: Color, y1: f32, bottom: Color) -> Result<ID2D1LinearGradientBrush> {
        self.linear([0.0, y0, 0.0, y1], &[(0.0, top), (1.0, bottom)])
    }

    /// Fills p with a vertical gradient from y0 (top colour) to y1 (bottom colour).
    pub fn fill_vertical(&self, p: &Path, y0: f32, top: Color, y1: f32, bottom: Color) -> Result<()> {
        unsafe { self.rt.FillGeometry(&p.0, &self.vertical(y0, top, y1, bottom)?, None) };
        Ok(())
    }

    /// Strokes p with a vertical gradient.
    pub fn stroke_vertical(&self, p: &Path, y0: f32, top: Color, y1: f32, bottom: Color, width: f32) -> Result<()> {
        unsafe { self.rt.DrawGeometry(&p.0, &self.vertical(y0, top, y1, bottom)?, width, None) };
        Ok(())
    }

    /// Draws laid-out text with its top-left at (x, y).
    pub fn text(&self, t: &Text, x: f32, y: f32, c: Color) {
        self.facing(x, t.width, || unsafe { self.rt.DrawTextLayout(v(x - t.left, y), &t.layout, self.solid(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) });
    }

    /// Draws laid-out text with some parts fainter: (first UTF-16 position, length, opacity).
    pub fn text_faint(&self, t: &Text, x: f32, y: f32, c: Color, parts: &[(u32, u32, f32)]) -> Result<()> {
        let range = |at: u32, n: u32| DWRITE_TEXT_RANGE { startPosition: at, length: n };
        unsafe {
            for (at, n, a) in parts {
                let brush = self.rt.CreateSolidColorBrush(&color(c.alpha(*a)), None)?;
                t.layout.SetDrawingEffect(&brush, range(*at, *n))?;
            }
            self.text(t, x, y, c);
            for (at, n, _) in parts { t.layout.SetDrawingEffect(None, range(*at, *n))?; }
        }
        Ok(())
    }

    /// Lays out and draws a line with its baseline at y; returns its width.
    pub fn line(&self, s: &str, font: &Font, x: f32, baseline: f32, c: Color) -> Result<f32> {
        let t = self.gfx.text(s, font, f32::INFINITY)?;
        self.text(&t, x, baseline - t.baseline, c);
        Ok(t.width)
    }

    /// Draws `f` clipped to `clip` at `opacity` (content inside the island's shape, fading in).
    pub fn layer<R>(&mut self, clip: &Path, opacity: f32, f: impl FnOnce(&mut Self) -> R) -> Result<R> {
        unsafe {
            let layer = self.rt.CreateLayer(None)?;
            let params = D2D1_LAYER_PARAMETERS {
                contentBounds: D2D_RECT_F { left: -1e6, top: -1e6, right: 1e6, bottom: 1e6 },
                geometricMask: std::mem::ManuallyDrop::new(Some(clip.0.clone())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2 { m11: 1.0, m22: 1.0, ..Default::default() },
                opacity,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            self.rt.PushLayer(&params, &layer);
            std::mem::ManuallyDrop::into_inner(params.geometricMask);
            let r = f(self);
            self.rt.PopLayer();
            Ok(r)
        }
    }
}

/// A decoded picture (a cover, a clipboard thumbnail): BGRA premultiplied pixels, top row first.
#[derive(Clone, Debug, PartialEq)]
pub struct Image { pub width: u32, pub height: u32, pub bgra: std::sync::Arc<Vec<u8>> }

impl Image {
    /// Decodes PNG, JPEG, BMP or GIF bytes with Windows' codecs (WIC), scaled down to fit max×max (0: as is).
    pub fn decode(bytes: &[u8], max: u32) -> Result<Image> {
        use windows::Win32::Graphics::Imaging::*;
        use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); // already started on this thread: nothing changes
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let stream = wic.CreateStream()?;
            stream.InitializeFromMemory(bytes)?;
            let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
            let (mut w, mut h) = (0, 0);
            frame.GetSize(&mut w, &mut h)?;
            let mut source: IWICBitmapSource = frame.cast()?;
            if max > 0 && (w > max || h > max) {
                let k = max as f32 / w.max(h) as f32;
                (w, h) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
                let s = wic.CreateBitmapScaler()?;
                s.Initialize(&source, w, h, WICBitmapInterpolationModeFant)?;
                source = s.cast()?;
            }
            let conv = wic.CreateFormatConverter()?;
            conv.Initialize(&source, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let mut bgra = vec![0u8; (w * h * 4) as usize];
            conv.CopyPixels(std::ptr::null(), w * 4, &mut bgra)?;
            Ok(Image { width: w, height: h, bgra: std::sync::Arc::new(bgra) })
        }
    }
}

impl Canvas<'_> {
    /// Draws an image filling (x, y, w, h) with rounded corners r, cropped to cover the box (like object-fit: cover).
    pub fn image(&self, img: &Image, x: f32, y: f32, w: f32, h: f32, r: f32, opacity: f32) -> Result<()> {
        self.image_in(img, &self.gfx.rrect(x, y, w, h, r, r)?, (x, y, w, h), Affine::IDENTITY, false, opacity)
    }

    /// Draws an image over the box, moved by `inner`, inside the shape `p` (the same on both its sides); stretch: its shape gives way (a soft wash).
    pub fn image_in(&self, img: &Image, p: &Path, (x, y, w, h): (f32, f32, f32, f32), inner: Affine, stretch: bool, opacity: f32) -> Result<()> {
        if img.width == 0 || img.height == 0 { return Ok(()) }
        unsafe {
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0, dpiY: 96.0,
            };
            let bmp = self.rt.CreateBitmap(D2D_SIZE_U { width: img.width, height: img.height }, Some(img.bgra.as_ptr() as _), img.width * 4, &props)?;
            let (kx, ky) = if stretch { (w / img.width as f32, h / img.height as f32) } else { let k = (w / img.width as f32).max(h / img.height as f32); (k, k) };
            let (dw, dh) = (img.width as f32 * kx, img.height as f32 * ky);
            let t = inner.then(Affine { a: kx, b: 0.0, c: 0.0, d: ky, e: x + (w - dw) / 2.0, f: y + (h - dh) / 2.0 });
            let m = Matrix3x2 { m11: t.a, m12: t.b, m21: t.c, m22: t.d, m31: t.e, m32: t.f };
            let brush = self.rt.CreateBitmapBrush(&bmp, Some(&D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_CLAMP, extendModeY: D2D1_EXTEND_MODE_CLAMP, interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            }), Some(&D2D1_BRUSH_PROPERTIES { opacity, transform: m }))?;
            self.facing(x, w, || self.rt.FillGeometry(&p.0, &brush, None));
        }
        Ok(())
    }
}

#[cfg(test)]
mod image_tests {
    use super::*;

    #[test]
    fn decodes_and_scales_a_png() {
        let mut png_bytes = vec![];
        {
            let mut e = png::Encoder::new(&mut png_bytes, 40, 20);
            e.set_color(png::ColorType::Rgba);
            e.set_depth(png::BitDepth::Eight);
            e.write_header().unwrap().write_image_data(&[255u8, 0, 0, 255].repeat(800)).unwrap();
        }
        let img = Image::decode(&png_bytes, 10).unwrap();
        assert_eq!((img.width, img.height), (10, 5));
        assert_eq!(&img.bgra[..4], &[0, 0, 255, 255], "red, as BGRA");
        assert!(Image::decode(b"not a picture", 0).is_err());
    }
    #[test]
    fn words_know_their_direction() {
        for s in ["مرحبا", "\u{200F}Claude Code يعمل", "3 ملفات"] { assert!(reads_rtl(s), "{s}"); }
        for s in ["hello مرحبا", "3:07", "", "Привет", "你好"] { assert!(!reads_rtl(s), "{s}"); }
    }

    #[test]
    fn a_turned_canvas_moves_words_but_does_not_mirror_them() {
        let gfx = Gfx::new().unwrap();
        let mut s = Surface::new(&gfx, 100, 20).unwrap();
        let ink = |s: &Surface| {
            let cols: Vec<usize> = (0..100).filter(|x| (0..20).any(|y| s.pixels()[(y * 100 + x) * 4 + 3] > 60)).collect();
            (cols[0], cols[cols.len() - 1])
        };
        let font = Font::new("Segoe UI", 12.0);
        let mut at = vec![];
        for turned in [false, true] {
            s.draw(&gfx, 1.0, |c| {
                if turned { c.turn(0.0, 100.0); }
                let t = c.gfx.text("L", &font, 50.0)?;
                assert!((c.on_screen(10.0, t.width) - if turned { 90.0 - t.width } else { 10.0 }).abs() < 0.01);
                c.text(&t, 10.0, 1.0, Color::rgb(255, 255, 255));
                Ok(())
            }).unwrap();
            // an L: its stem is on the left, so its top row has ink only there
            let (l, r) = ink(&s);
            let top = (0..100).find(|x| s.pixels()[(7 * 100 + x) * 4 + 3] > 60).unwrap();
            assert!(top - l <= 1 && r > l, "not mirrored");
            at.push(l);
        }
        assert!(at[0] < 14 && at[1] > 80, "{at:?}");
        // Arabic: the caret starts at the right end and moves left
        let t = gfx.text("مرحبا", &font, f32::INFINITY).unwrap();
        assert!(t.rtl && (t.x_at(0) - t.width).abs() < 0.5 && t.x_at(5).abs() < 0.5, "{} {} {}", t.x_at(0), t.x_at(5), t.width);
        assert_eq!(t.index_at(t.width - 0.5), 0);
    }
}
