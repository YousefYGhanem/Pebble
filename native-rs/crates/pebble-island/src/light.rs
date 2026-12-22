// Pip's light (app/renderer/island/light.ts): the island is lit from inside. The colour says what goes on (the agent's
// state, the album, the accent), the place is Pip's (a song's light comes from its cover).
use crate::shape::{self, Box};
use pebble_ui::Color;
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

    /// Someone works: a light runs round the edge (lap: 0–1), a bright head with a tail that fades out. Strokes that end
    /// near the head and start further and further back add up to an even fade.
    pub fn draw_lap(&self, c: &mut Canvas, b: Box, notch: bool, lap: f32, strength: f32) -> Result<()> {
        const N: i32 = 12;
        let b = shape::inset(b, 1.0);
        if b.w < 20.0 || b.h < 8.0 || strength <= 0.0 { return Ok(()) }
        let p = shape::outline(c.gfx, b, notch)?;
        let length = shape::length(b, notch);
        let (head, tail) = (lap * length, (length * 0.34).min(420.0));
        for i in 1..=N {
            let k = i as f32 / N as f32;
            let part = tail * k.powf(1.5);
            // not all quite at the head: a soft front
            c.stroke_dash_flat(&p, self.color(0.2 * strength), 2.0, part, length - part, part - head + 16.0 * (1.0 - k))?;
        }
        Ok(())
    }
}
