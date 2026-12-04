// The island's outline (app/renderer/island/draw.ts). Notch: flows out of the top edge with two small inward curves
// ("ears"), round only at the bottom. Floating: a pill of its own, round all round.
use pebble_ui::gfx::{Canvas, Gfx, Path};
use pebble_ui::Color;
use windows::core::Result;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub r: f32 }

pub fn path(gfx: &Gfx, b: Box, notch: bool) -> Result<Path> {
    let r = b.r.min(b.h).min(b.w / 2.0).max(0.0);
    if !notch { let r = r.min(b.h / 2.0); return gfx.rrect(b.x, b.y, b.w, b.h, r, r) }
    let ear = (b.h / 3.0).min(b.w / 8.0).clamp(0.0, 10.0);
    let Box { x, y, w, h, .. } = b;
    let k = 0.5523; // a quarter circle as a cubic (canvas arcTo)
    let mut p = gfx.path()?;
    p.move_to(x - ear, y);
    p.quad_to(x, y, x, y + ear);
    p.line_to(x, y + h - r);
    p.cubic_to(x, y + h - r + r * k, x + r - r * k, y + h, x + r, y + h);
    p.line_to(x + w - r, y + h);
    p.cubic_to(x + w - r + r * k, y + h, x + w, y + h - r + r * k, x + w, y + h - r);
    p.line_to(x + w, y + ear);
    p.quad_to(x + w, y, x + w + ear, y);
    p.close();
    p.finish()
}

pub struct Look { pub notch: bool, pub fill: Color, pub alpha: f32, pub shadow: bool, pub edge: Option<Color> }

/// The island: its fill (with a soft shadow when floating), and on top a thin rim and a faint sheen, so it reads as
/// glass rather than a flat cut-out.
pub fn draw(c: &mut Canvas, b: Box, o: &Look) -> Result<()> {
    if b.w < 1.0 || b.h < 0.5 { return Ok(()) }
    let shape = path(c.gfx, b, o.notch)?;
    if o.shadow {
        // shortcut: stacked strokes stand in for canvas's shadowBlur 18 / offset 4; Direct2D's shadow effect if it shows
        let below = path(c.gfx, Box { y: b.y + 4.0, ..b }, o.notch)?;
        for i in 1..=6 { c.stroke(&below, Color::rgb(0, 0, 0).alpha(0.06 - i as f32 * 0.008), i as f32 * 3.0); }
    }
    c.fill(&shape, o.fill.alpha(o.alpha));
    let Some(edge) = o.edge else { return Ok(()) };
    if b.h < 8.0 { return Ok(()) }
    c.layer(&shape, 1.0, |c| -> Result<()> {
        let all = c.gfx.rrect(b.x - 20.0, b.y, b.w + 40.0, b.h, 0.0, 0.0)?;
        c.fill_vertical(&all, b.y, edge.alpha(0.07), b.y + b.h.min(60.0) * 0.6, edge.alpha(0.0))?;
        // the rim: twice as wide, clipped to the inside, so it is a crisp 1 px line within the shape
        c.stroke_vertical(&shape, b.y, edge.alpha(0.22), b.y + b.h, edge.alpha(0.08), 2.0)
    })?
}
