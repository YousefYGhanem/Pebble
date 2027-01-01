// Pip's light (app/renderer/island/light.ts): the island is lit from inside. The colour says what goes on (the agent's
// state, the album, the accent), the place is Pip's (a song's light comes from its cover).
use crate::shape::{self, Box};
use pebble_ui::{Color, Surface};
use pebble_ui::gfx::Canvas;
use pebble_ui::spring::Spring;
use windows::core::Result;

pub struct Light {
    /// 0–255 each
    rgb: [Spring; 3],
    /// 0–100
    power: Spring,
    /// from the island's centre
    x: Spring,
}

impl Default for Light {
    fn default() -> Light { Light { rgb: [Spring::new(255.0); 3], power: Spring::new(0.0), x: Spring::new(0.0) } }
}

impl Light {
    fn all(&mut self) -> impl Iterator<Item = &mut Spring> { self.rgb.iter_mut().chain([&mut self.power, &mut self.x]) }

    pub fn settled(&self) -> bool { self.rgb.iter().chain([&self.power, &self.x]).all(Spring::settled) }

    pub fn aim(&mut self, c: Color, power: f32, x: f32) {
        for (s, v) in self.rgb.iter_mut().zip([c.r, c.g, c.b]) { s.target = v * 255.0; }
        self.power.target = power;
        self.x.target = x;
    }

    pub fn step(&mut self, dt: f32, speed: f32) { for s in self.all() { s.step(dt, 0.5 / speed, 1.0); } }
    pub fn snap(&mut self) { for s in self.all() { *s = Spring::new(s.target); } }

    fn color(&self, a: f32) -> Color {
        let c = |s: &Spring| (s.value / 255.0).clamp(0.0, 1.0);
        Color { r: c(&self.rgb[0]), g: c(&self.rgb[1]), b: c(&self.rgb[2]), a }
    }

    /// y: how far below the island's top the light sits; strength: the theme's `light`.
    pub fn draw(&self, c: &mut Canvas, b: Box, notch: bool, y: f32, strength: f32) -> Result<()> {
        let power = self.power.value / 100.0 * strength;
        if power < 0.01 || b.h < 14.0 { return Ok(()) }
        let (x, y, bottom) = (b.x + b.w / 2.0 + self.x.value, b.y + y.min(b.h), b.y + b.h);
        let shape = shape::path(c.gfx, b, notch)?;
        // the pool of light
        c.fill_radial(&shape, x, y, 240.0, 240.0, &[(0.0, self.color(0.4 * power)), (0.45, self.color(0.13 * power)), (1.0, self.color(0.0))])?;
        // what of it reaches the floor: a wide, low ellipse
        let reach = b.h.min(70.0);
        c.fill_radial(&shape, x, bottom, reach * (b.w * 0.6 / reach).max(1.0), reach, &[(0.0, self.color(0.42 * power)), (1.0, self.color(0.0))])?;
        // the edge catches it, brightest near Pip: a 1 px line just inside
        let edge = shape::path(c.gfx, shape::inset(b, 0.5), notch)?;
        c.stroke_radial(&edge, x, y, 280.0, &[(0.0, self.color((1.1 * power).min(1.0))), (1.0, self.color(0.0))], 1.0)
    }

    /// Someone works: a light runs round the edge (lap: 0–1), a bright head with a tail that fades out: twelve strokes
    /// that end near the head and start further and further back add up to an even fade.
    pub fn draw_lap(&self, s: &mut Surface, track: &Track, lap: f32, strength: f32) {
        const N: i32 = 12;
        let (head, tail) = (lap * track.length, (track.length * 0.34).min(420.0));
        s.tint(self.color(1.0), track.dots.iter().filter_map(|&(at, along, off)| {
            let back = (head - along).rem_euclid(track.length);
            if back > tail + 16.0 { return None }
            let strokes = (1..=N).filter(|&i| {
                let k = i as f32 / N as f32;
                let from = 16.0 * (1.0 - k); // not all quite at the head: a soft front
                (from..from + tail * k.powf(1.5)).contains(&back)
            }).count();
            Some((at, (1.0 - (1.0 - (0.2 * strength).min(1.0)).powi(strokes as i32)) * track.cover(off)))
        }));
    }
}

/// The pixels of a line round a shape, worked out once for as long as the shape keeps its place.
pub struct Track {
    /// the shape, notch, the line's width, the screen's scale, the surface's width
    of: (Box, bool, f32, f32, u32),
    /// px along the line, once round
    length: f32,
    /// each pixel: its place in the surface, how far along the line (px), how far off its middle (screen px)
    dots: Vec<(usize, f32, f32)>,
}

impl Track {
    /// `old` again when it still fits.
    pub fn of(old: Option<Track>, s: &Surface, scale: f32, b: Box, notch: bool, width: f32) -> Track {
        let of = (b, notch, width, scale, s.width);
        if let Some(t) = old.filter(|t| t.of == of) { return t }
        // (place, distance from the line, px along it)
        let (mut near, mut length) = (vec![], 0.0);
        let reach = width / 2.0 * scale + 0.5; // half the line's width and the soft edge, in screen px
        for p in shape::trace(b, notch).windows(2) {
            let [(ax, ay), (bx, by)] = [p[0], p[1]].map(|(x, y)| (x * scale, y * scale));
            let (dx, dy) = (bx - ax, by - ay);
            let long = dx.hypot(dy);
            if long == 0.0 { continue }
            let span = |a: f32, b: f32, max: u32| ((a.min(b) - reach).max(0.0) as u32)..((a.max(b) + reach).ceil().max(0.0) as u32).min(max);
            for y in span(ay, by, s.height) {
                for x in span(ax, bx, s.width) {
                    let (px, py) = (x as f32 + 0.5 - ax, y as f32 + 0.5 - ay);
                    let t = ((px * dx + py * dy) / (long * long)).clamp(0.0, 1.0);
                    let off = (px - t * dx).hypot(py - t * dy);
                    if off < reach { near.push(((y * s.width + x) as usize, off, length + t * long / scale)); }
                }
            }
            length += long / scale;
        }
        // where two pieces meet, a pixel belongs to the nearer one
        near.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        near.dedup_by_key(|n| n.0);
        Track { of, length, dots: near.into_iter().map(|(at, off, along)| (at, along, off)).collect() }
    }

    /// How much of a pixel `off` the line's middle the line covers.
    fn cover(&self, off: f32) -> f32 { (self.of.2 / 2.0 * self.of.3 + 0.5 - off).clamp(0.0, 1.0) }

    /// A round-capped piece of the line: from `start` (0–1, once round) on, `part` of the whole long.
    pub fn draw_part(&self, s: &mut Surface, c: Color, start: f32, part: f32) {
        s.tint(c, self.dots.iter().filter_map(|&(at, along, off)| {
            let into = (along - start * self.length).rem_euclid(self.length);
            let past = (into - part * self.length).max(0.0).min(self.length - into) * self.of.3;
            let cover = self.cover(off.hypot(past));
            (cover > 0.0).then_some((at, cover * c.a))
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pebble_ui::Gfx;

    #[test]
    fn the_running_light_looks_as_direct2d_draws_it() {
        let gfx = Gfx::new().unwrap();
        let light = Light { rgb: [255.0, 128.0, 0.0].map(Spring::new), ..Default::default() };
        for (b, notch) in [(Box { x: 30.0, y: 8.0, w: 300.0, h: 40.0, r: 20.0, bump: None }, false), (Box { x: 30.0, y: 0.0, w: 300.0, h: 120.0, r: 24.0, bump: None }, true)] {
            for scale in [1.0, 1.5] {
                let (w, h) = ((360.0 * scale) as u32, (140.0 * scale) as u32);
                let (mut a, mut d) = (Surface::new(&gfx, w, h).unwrap(), Surface::new(&gfx, w, h).unwrap());
                let track = Track::of(None, &a, scale, shape::inset(b, 1.0), notch, 2.0);
                for lap in [0.03, 0.4, 0.8] {
                    a.draw(&gfx, scale, |_| Ok(())).unwrap();
                    light.draw_lap(&mut a, &track, lap, 0.9);
                    d.draw(&gfx, scale, |c| {
                        let p = shape::path(c.gfx, shape::inset(b, 1.0), notch)?;
                        let (length, tail) = (p.length()?, (p.length()? * 0.34).min(420.0));
                        for i in 1..=12 {
                            let k = i as f32 / 12.0;
                            let part = tail * k.powf(1.5);
                            c.stroke_dash_flat(&p, light.color(0.2 * 0.9), 2.0, part, length - part, part - lap * length + 16.0 * (1.0 - k))?;
                        }
                        Ok(())
                    }).unwrap();
                    let sum = |s: &Surface| s.pixels().iter().map(|&p| p as f64).sum::<f64>();
                    let apart: f64 = a.pixels().iter().zip(d.pixels()).map(|(a, d)| a.abs_diff(*d) as f64).sum();
                    // most of what differs is where the outline starts, at the notch's sharp ear
                    assert!(sum(&d) > 10_000.0 && apart < sum(&d) * 0.08, "notch {notch} ×{scale} lap {lap}: {:.3} apart", apart / sum(&d));
                }
            }
        }
    }
}
