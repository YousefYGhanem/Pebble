// Confetti (a long task finished, an achievement) and hearts (you answered from the island), as in
// app/renderer/island/particles.ts. They fall out of the island into the see-through part of the window.
use pebble_ui::Color;
use pebble_ui::gfx::Canvas;
use windows::core::Result;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Confetti, Heart }

#[derive(Clone, Debug)]
struct P { x: f32, y: f32, vx: f32, vy: f32, rot: f32, vr: f32, color: Color, life: f32, kind: Kind }

const COLORS: [Color; 6] = [Color::rgb(0xff, 0xd1, 0x66), Color::rgb(0x06, 0xd6, 0xa0), Color::rgb(0x11, 0x8a, 0xb2), Color::rgb(0xef, 0x47, 0x6f), Color::rgb(0x7c, 0x5c, 0xff), Color::rgb(255, 255, 255)];
const HEART: Color = Color::rgb(0xff, 0x5c, 0x8a);

#[derive(Default)]
pub struct Particles { parts: Vec<P>, seed: u64 }

impl Particles {
    /// 0..1 (xorshift: looks random, needs no crate)
    fn rand(&mut self) -> f32 {
        if self.seed == 0 { self.seed = pebble_core::time::now_ms() as u64 | 1; }
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (self.seed >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn confetti(&mut self, x: f32, y: f32, count: usize) {
        for i in 0..count {
            let a = std::f32::consts::PI * (0.15 + self.rand() * 0.7); // a fan pointing down
            let v = 140.0 + self.rand() * 260.0;
            let side = if self.rand() < 0.5 { -1.0 } else { 1.0 };
            let (rot, vr, life) = (self.rand() * 6.0, (self.rand() - 0.5) * 14.0, 1.6 + self.rand() * 0.6);
            self.parts.push(P { x, y, vx: a.cos() * v * side, vy: a.sin() * v * 0.6 - 60.0, rot, vr, color: COLORS[i % COLORS.len()], life, kind: Kind::Confetti });
        }
    }

    pub fn hearts(&mut self, x: f32, y: f32) {
        for i in 0..3 {
            let vx = (self.rand() - 0.5) * 20.0;
            self.parts.push(P { x: x + (i as f32 - 1.0) * 8.0, y, vx, vy: 35.0 + i as f32 * 12.0, rot: 0.0, vr: 0.0, color: HEART, life: 1.3, kind: Kind::Heart });
        }
    }

    pub fn alive(&self) -> bool { !self.parts.is_empty() }

    pub fn step(&mut self, dt: f32) {
        self.parts.retain_mut(|p| {
            p.life -= dt;
            if p.kind == Kind::Confetti { p.vy += 520.0 * dt; p.vx *= 1.0 - 1.2 * dt; }
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.rot += p.vr * dt;
            p.life > 0.0
        });
    }

    pub fn draw(&self, c: &mut Canvas) -> Result<()> {
        for p in &self.parts {
            let color = p.color.alpha((p.life * 2.0).min(1.0));
            match p.kind {
                Kind::Heart => crate::pip::heart(c, p.x, p.y, 9.0, color)?,
                Kind::Confetti => {
                    // a 6 × 3 strip turned by rot
                    let (s, k) = p.rot.sin_cos();
                    let pt = |dx: f32, dy: f32| (p.x + dx * k - dy * s, p.y + dx * s + dy * k);
                    let mut b = c.gfx.path()?;
                    let corners = [pt(-3.0, -1.5), pt(3.0, -1.5), pt(3.0, 1.5), pt(-3.0, 1.5)];
                    b.move_to(corners[0].0, corners[0].1);
                    for (x, y) in &corners[1..] { b.line_to(*x, *y); }
                    b.close();
                    c.fill(&b.finish()?, color);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles_fall_and_go() {
        let mut p = Particles { parts: vec![], seed: 7 };
        p.confetti(100.0, 20.0, 70);
        p.hearts(50.0, 30.0);
        assert_eq!(p.parts.len(), 73);
        let y0 = p.parts[0].y;
        for _ in 0..10 { p.step(0.1); }
        assert!(p.parts.iter().filter(|q| q.kind == Kind::Confetti).all(|q| q.y > y0), "gravity pulls confetti down");
        for _ in 0..20 { p.step(0.1); }
        assert!(!p.alive(), "everything fades within 2.2 s");
    }
}
