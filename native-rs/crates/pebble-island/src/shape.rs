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

/// The same outline as points, closed, starting at the top on the left (a light runs along it).
pub fn trace(b: Box, notch: bool) -> Vec<(f32, f32)> {
    use std::f32::consts::FRAC_PI_2;
    const N: usize = 24; // to a corner: under 0.02 px off a 30 px one
    let Box { x, y, w, h, .. } = b;
    let r = b.r.min(if notch { b.h } else { b.h / 2.0 }).min(b.w / 2.0).max(0.0);
    let mut p = vec![];
    // a quarter circle round (cx, cy) from the angle `from`, clockwise on the screen (against it: dir -1)
    let corner = |p: &mut Vec<(f32, f32)>, cx: f32, cy: f32, from: f32, dir: f32| p.extend((0..=N).map(|i| {
        let (sin, cos) = (from + dir * FRAC_PI_2 * i as f32 / N as f32).sin_cos();
        (cx + r * cos, cy + r * sin)
    }));
    if notch {
        let ear = (b.h / 3.0).min(b.w / 8.0).clamp(0.0, 10.0);
        let curve = |p: &mut Vec<(f32, f32)>, a: (f32, f32), c: (f32, f32), e: (f32, f32)| p.extend((0..=N).map(|i| {
            let t = i as f32 / N as f32;
            let at = |a: f32, c: f32, e: f32| (1.0 - t).powi(2) * a + 2.0 * t * (1.0 - t) * c + t * t * e;
            (at(a.0, c.0, e.0), at(a.1, c.1, e.1))
        }));
        curve(&mut p, (x - ear, y), (x, y), (x, y + ear));
        corner(&mut p, x + r, y + h - r, 2.0 * FRAC_PI_2, -1.0);
        corner(&mut p, x + w - r, y + h - r, FRAC_PI_2, -1.0);
        curve(&mut p, (x + w, y + ear), (x + w, y), (x + w + ear, y));
    } else {
        corner(&mut p, x + w - r, y + r, -FRAC_PI_2, 1.0);
        corner(&mut p, x + w - r, y + h - r, 0.0, 1.0);
        corner(&mut p, x + r, y + h - r, FRAC_PI_2, 1.0);
        corner(&mut p, x + r, y + r, 2.0 * FRAC_PI_2, 1.0);
        p.insert(0, (x + r, y));
    }
    p.push(p[0]);
    p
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
    fn the_traced_outline_is_the_drawn_one() {
        let gfx = Gfx::new().unwrap();
        for (w, h, r) in [(340.0, 36.0, 18.0), (680.0, 379.0, 30.0)] {
            for notch in [false, true] {
                let b = Box { x: 0.0, y: 0.0, w, h, r };
                let real = path(&gfx, b, notch).unwrap().length().unwrap();
                let ours: f32 = trace(b, notch).windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum();
                assert!((real - ours).abs() < 0.7, "{w}×{h} notch {notch}: {real} and {ours}");
            }
        }
    }
}
