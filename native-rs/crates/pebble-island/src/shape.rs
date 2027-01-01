// The island's outline (app/renderer/island/draw.ts). Notch: flows out of the top edge with two small inward curves
// ("ears"), round only at the bottom. Floating: a pill of its own, round all round.
use pebble_ui::gfx::{Canvas, Gfx, Path};
use pebble_ui::Color;
use windows::core::Result;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Box { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub r: f32, pub bump: Option<Bump> }

/// Pip's seat: the outline swells round this circle (k: how softly the two flow together).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bump { pub x: f32, pub y: f32, pub r: f32, pub k: f32 }

/// how far a bump can reach past the island (px)
pub const BUMP_ROOM: f32 = 12.0;

pub fn path(gfx: &Gfx, b: Box, notch: bool) -> Result<Path> {
    if b.bump.is_some() {
        let points = trace(b, notch);
        let mut p = gfx.path()?;
        p.move_to(points[0].0, points[0].1);
        for (x, y) in &points[1..points.len() - 1] { p.line_to(*x, *y); }
        p.close();
        return p.finish()
    }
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
    let ear = if notch { (b.h / 3.0).min(b.w / 8.0).clamp(0.0, 10.0) } else { 0.0 };
    // each point of the plain outline, and which way is out
    let mut p: Vec<[f32; 4]> = vec![];
    // a straight edge needs points of its own only where the bump is
    let edge = |p: &mut Vec<[f32; 4]>, (x0, y0): (f32, f32), (x1, y1): (f32, f32), nx: f32, ny: f32| {
        let (Some(c), long) = (b.bump, (x1 - x0).hypot(y1 - y0)) else { return };
        if long < 0.5 { return }
        let (ux, uy, near) = ((x1 - x0) / long, (y1 - y0) / long, c.r + c.k);
        let at = (c.x - x0) * ux + (c.y - y0) * uy;
        let mut s = (at - near).max(1.5);
        while s < (at + near).min(long) { p.push([x0 + ux * s, y0 + uy * s, nx, ny]); s += 1.5; }
    };
    // a quarter circle round (cx, cy) from the angle `from`, clockwise on the screen (against it: dir -1)
    let corner = |p: &mut Vec<[f32; 4]>, cx: f32, cy: f32, from: f32, dir: f32| p.extend((0..=N).map(|i| {
        let (sin, cos) = (from + dir * FRAC_PI_2 * i as f32 / N as f32).sin_cos();
        [cx + r * cos, cy + r * sin, cos, sin]
    }));
    let (right, bottom) = (x + w, y + h);
    if notch {
        let curve = |p: &mut Vec<[f32; 4]>, a: (f32, f32), c: (f32, f32), e: (f32, f32)| p.extend((0..=N).map(|i| {
            let t = i as f32 / N as f32;
            let at = |a: f32, c: f32, e: f32| (1.0 - t).powi(2) * a + 2.0 * t * (1.0 - t) * c + t * t * e;
            [at(a.0, c.0, e.0), at(a.1, c.1, e.1), 0.0, 0.0]
        }));
        curve(&mut p, (x - ear, y), (x, y), (x, y + ear));
        edge(&mut p, (x, y + ear), (x, bottom - r), -1.0, 0.0);
        corner(&mut p, x + r, bottom - r, 2.0 * FRAC_PI_2, -1.0);
        edge(&mut p, (x + r, bottom), (right - r, bottom), 0.0, 1.0);
        corner(&mut p, right - r, bottom - r, FRAC_PI_2, -1.0);
        edge(&mut p, (right, bottom - r), (right, y + ear), 1.0, 0.0);
        curve(&mut p, (right, y + ear), (right, y), (right + ear, y));
    } else {
        p.push([x + r, y, 0.0, -1.0]);
        edge(&mut p, (x + r, y), (right - r, y), 0.0, -1.0);
        corner(&mut p, right - r, y + r, -FRAC_PI_2, 1.0);
        edge(&mut p, (right, y + r), (right, bottom - r), 1.0, 0.0);
        corner(&mut p, right - r, bottom - r, 0.0, 1.0);
        edge(&mut p, (right - r, bottom), (x + r, bottom), 0.0, 1.0);
        corner(&mut p, x + r, bottom - r, FRAC_PI_2, 1.0);
        edge(&mut p, (x, bottom - r), (x, y + r), -1.0, 0.0);
        corner(&mut p, x + r, y + r, 2.0 * FRAC_PI_2, 1.0);
    }
    p.push(p[0]);
    let Some(c) = b.bump else { return p.into_iter().map(|[x, y, ..]| (x, y)).collect() };
    p.into_iter().map(|[px, py, nx, ny]| {
        // pushed out to where the box and the circle have melted together
        let melted = |t: f32| {
            let d = (px + nx * t - c.x).hypot(py + ny * t - c.y) - c.r;
            let m = (c.k - (t - d).abs()).max(0.0) / c.k;
            t.min(d) - m * m * c.k * 0.25
        };
        if melted(0.0) >= -0.01 { return (px, py) }
        let (mut t, mut hi) = (0.0, c.r + c.k);
        for _ in 0..12 { let mid = (t + hi) / 2.0; if melted(mid) < 0.0 { t = mid } else { hi = mid } }
        if notch { t *= ((py - y - ear) / 6.0).clamp(0.0, 1.0); } // the notch hangs from the screen's edge
        (px + nx * t, py + ny * t)
    }).collect()
}

pub fn inset(b: Box, d: f32) -> Box { Box { x: b.x + d, y: b.y + d, w: b.w - 2.0 * d, h: b.h - 2.0 * d, r: (b.r - d).max(0.0), bump: b.bump.map(|c| Bump { r: c.r - d, ..c }) } }

pub struct Look { pub notch: bool, pub fill: Color, pub alpha: f32, pub shadow: bool, pub edge: Option<Color> }

/// The island: its fill (with a soft shadow when floating), and on top a thin rim and a faint sheen, so it reads as
/// glass rather than a flat cut-out.
pub fn draw(c: &mut Canvas, b: Box, o: &Look) -> Result<()> {
    if b.w < 1.0 || b.h < 0.5 { return Ok(()) }
    let shape = path(c.gfx, b, o.notch)?;
    if o.shadow {
        // shortcut: stacked strokes stand in for canvas's shadowBlur 18 / offset 4; Direct2D's shadow effect if it shows
        let below = path(c.gfx, Box { y: b.y + 4.0, bump: None, ..b }, o.notch)?;
        for i in 1..=6 { c.stroke(&below, Color::rgb(0, 0, 0).alpha(0.06 - i as f32 * 0.008), i as f32 * 3.0); }
    }
    c.fill(&shape, o.fill.alpha(o.alpha));
    let Some(edge) = o.edge else { return Ok(()) };
    if b.h < 8.0 { return Ok(()) }
    c.layer(&shape, 1.0, |c| -> Result<()> {
        let all = c.gfx.rrect(b.x - 20.0, b.y - BUMP_ROOM, b.w + 40.0, b.h + 2.0 * BUMP_ROOM, 0.0, 0.0)?;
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
                let b = Box { w, h, r, ..Default::default() };
                let real = path(&gfx, b, notch).unwrap().length().unwrap();
                let ours: f32 = trace(b, notch).windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum();
                assert!((real - ours).abs() < 0.7, "{w}×{h} notch {notch}: {real} and {ours}");
            }
        }
    }

    #[test]
    fn the_outline_swells_round_pip_and_stays_the_plain_island_elsewhere() {
        let pill = Box { y: 8.0, w: 342.0, h: 34.0, r: 17.0, ..Default::default() };
        for x in [171.0, 28.0, 316.0] {
            let p = trace(Box { bump: Some(Bump { x, y: 25.0, r: 20.0, k: 13.0 }), ..pill }, false);
            assert!(p.iter().all(|(a, b)| (a - x).hypot(b - 25.0) >= 19.9), "his seat is all inside");
            let top = p.iter().map(|q| q.1).fold(f32::MAX, f32::min);
            assert!((-1.0..5.1).contains(&top), "a swell, not a balloon: {top}");
            assert!(p.iter().filter(|(a, _)| (a - x).abs() > 45.0 && (20.0..320.0).contains(a)).all(|(_, b)| (b - 8.0).abs() < 0.01 || (b - 42.0).abs() < 0.01));
        }
        // the notch never grows past the top of the screen
        let p = trace(Box { w: 180.0, h: 32.0, r: 16.0, bump: Some(Bump { x: 90.0, y: 16.0, r: 20.0, k: 13.0 }), ..Default::default() }, true);
        assert_eq!(p.iter().map(|q| q.1).fold(f32::MAX, f32::min), 0.0);
        assert!(p.iter().map(|q| q.1).fold(0.0, f32::max) > 35.0);
    }
}
