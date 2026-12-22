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

/// The same outline where a line runs round it: closed, starting at the top on the left.
pub fn outline(gfx: &Gfx, b: Box, notch: bool) -> Result<Path> {
    if notch { return path(gfx, b, true) }
    let r = b.r.min(b.h / 2.0).min(b.w / 2.0).max(0.0);
    let Box { x, y, w, h, .. } = b;
    let mut p = gfx.path()?;
    p.move_to(x + r, y);
    for (lx, ly, ax, ay) in [(x + w - r, y, x + w, y + r), (x + w, y + h - r, x + w - r, y + h), (x + r, y + h, x, y + h - r), (x, y + r, x + r, y)] {
        p.line_to(lx, ly);
        p.arc_to(r, r, 0.0, false, true, ax, ay);
    }
    p.close();
    p.finish()
}

/// How long that outline is (a line that runs round it must meet its own tail).
pub fn length(b: Box, notch: bool) -> f32 {
    use std::f32::consts::PI;
    let r = b.r.min(b.h).min(b.w / 2.0).max(0.0);
    if !notch { let q = r.min(b.h / 2.0); return 2.0 * (b.w + b.h) - 8.0 * q + 2.0 * PI * q }
    let ear = (b.h / 3.0).min(b.w / 8.0).clamp(0.0, 10.0);
    // both sides, the bottom with its two corners, the two ears (a quarter curve is 1.623 times its leg), the top
    2.0 * (b.h - ear - r) + (b.w - 2.0 * r) + PI * r + 2.0 * 1.6232 * ear + b.w + 2.0 * ear
}

pub fn inset(b: Box, d: f32) -> Box { Box { x: b.x + d, y: b.y + d, w: b.w - 2.0 * d, h: b.h - 2.0 * d, r: (b.r - d).max(0.0) } }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_length_is_the_outlines_own() {
        let gfx = Gfx::new().unwrap();
        for (w, h, r) in [(340.0, 36.0, 18.0), (680.0, 379.0, 30.0)] {
            for notch in [false, true] {
                let b = Box { x: 0.0, y: 0.0, w, h, r };
                let real = outline(&gfx, b, notch).unwrap().length().unwrap();
                assert!((real - length(b, notch)).abs() < 0.7, "{w}×{h} notch {notch}: {real} and {}", length(b, notch));
            }
        }
    }
}
