// Living skins (app/renderer/island/skins.ts): the resting island's surface follows your day. A warm glow with embers
// while the processor works hard, frost when the PC idles, a spider web in a corner at night, vines along the bottom
// after a long day. Drawn inside the island's outline, after its fill; at rest no frames are drawn, so a skin holds still.
use crate::shape::{BUMP_ROOM, Box};
use pebble_ui::Color;
use pebble_ui::gfx::Canvas;
use std::f32::consts::PI;
use windows::core::Result;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Skin { pub fire: f32, pub frost: f32, pub web: bool, pub vines: f32 }

/// 0–1 amounts from the processor load (%), the hour (0–23) and the hours since the first start today.
pub fn skin_for(cpu: f32, hour: u32, day_hours: f32) -> Skin {
    Skin {
        fire: ((cpu - 70.0) / 25.0).clamp(0.0, 1.0),
        frost: if cpu <= 3.0 { 0.6 } else { 0.0 },
        web: !(5..23).contains(&hour),
        vines: ((day_hours - 8.0) / 4.0).clamp(0.0, 1.0),
    }
}

/// a steady pseudo-random 0–1 per index (the same embers and sparkles every frame)
fn rnd(i: f32) -> f32 { let x = (i * 127.1 + 311.7).sin() * 43758.547; x - x.floor() }

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color { Color::rgb(r, g, b).alpha(a.clamp(0.0, 1.0)) }

/// Draws the skin; call inside a layer clipped to the island's outline. s: seconds (0 with reduced motion).
pub fn draw(c: &mut Canvas, b: Box, notch: bool, k: Skin, s: f32) -> Result<()> {
    if b.w < 20.0 || b.h < 10.0 || (k.fire == 0.0 && k.frost == 0.0 && !k.web && k.vines == 0.0) { return Ok(()) }
    if k.fire > 0.0 {
        let flicker = 0.85 + 0.15 * (s * 9.0).sin() * (s * 5.3).sin();
        let rect = c.gfx.rrect(b.x, b.y, b.w, b.h + BUMP_ROOM, 0.0, 0.0)?;
        c.fill_vertical(&rect, b.y + b.h * 0.2, rgba(255, 200, 80, 0.0), b.y + b.h, rgba(255, 90, 30, 0.55 * k.fire * flicker))?;
        for i in 0..(10.0 * k.fire).round() as i32 {
            let i = i as f32;
            let life = (s * (0.4 + rnd(i) * 0.4) + rnd(i + 50.0)) % 1.0;
            let color = rgba(255, (150.0 + rnd(i + 9.0) * 80.0) as u8, 60, (1.0 - life) * 0.9);
            c.circle(b.x + rnd(i + 3.0) * b.w + (s * 3.0 + i).sin() * 3.0, b.y + b.h - life * b.h * 0.9, 1.2, color);
        }
    }
    if k.frost > 0.0 {
        // a radial glow in each lower corner, as rings fading out
        let r = (b.w * 0.4).min(120.0);
        for x in [b.x, b.x + b.w] {
            for j in (1..=6).rev() { c.circle(x, b.y + b.h, r * j as f32 / 6.0, rgba(190, 230, 255, 0.3 * k.frost / 6.0)); }
        }
        let spark = rgba(230, 245, 255, 0.7 * k.frost);
        for i in 0..14 {
            let i = i as f32;
            let edge = if rnd(i) < 0.5 { b.x + rnd(i + 1.0) * 40.0 } else { b.x + b.w - rnd(i + 1.0) * 40.0 };
            c.fill(&c.gfx.rrect(edge, b.y + b.h - rnd(i + 2.0) * b.h * 0.7, 1.0, 1.0, 0.0, 0.0)?, spark);
        }
    }
    if k.web {
        // a small web hanging in the top-right corner
        let (cx, cy, r) = (b.x + b.w - 4.0, b.y + if notch { 2.0 } else { 4.0 }, (b.h * 0.8).min(26.0));
        let spokes = 5;
        let at = |i: i32, rr: f32, off: f32| { let a = PI / 2.0 + i as f32 / spokes as f32 * (PI / 2.0) - off; (cx + a.cos() * rr, cy + a.sin() * rr) };
        let mut p = c.gfx.path()?;
        for i in 0..=spokes { let (x, y) = at(i, r, 0.0); p.move_to(cx, cy); p.line_to(x, y); }
        for ring in 1..=3 {
            let rr = r * ring as f32 / 3.4;
            let (x, y) = at(0, rr, 0.0);
            p.move_to(x, y);
            for i in 1..=spokes { let ((qx, qy), (x, y)) = (at(i, rr * 0.85, 0.15), at(i, rr, 0.0)); p.quad_to(qx, qy, x, y); }
        }
        c.stroke(&p.finish()?, rgba(220, 220, 235, 0.28), 0.6);
    }
    if k.vines > 0.0 {
        // a vine creeping in from both lower corners, with leaves; a muted sage (green means done)
        let (reach, base) = (b.w * 0.45 * k.vines, b.y + b.h - 3.0);
        let wave = |d: f32| (d / 9.0).sin().abs() * 4.0;
        for dir in [1.0f32, -1.0] {
            let x0 = if dir > 0.0 { b.x + 2.0 } else { b.x + b.w - 2.0 };
            let mut p = c.gfx.path()?;
            p.move_to(x0, base - wave(0.0));
            let mut d = 2.0;
            while d <= reach { p.line_to(x0 + dir * d, base - wave(d)); d += 2.0; }
            c.stroke(&p.finish()?, rgba(140, 160, 130, 0.6), 1.4);
            let mut d = 10.0;
            while d < reach {
                let (x, y) = (x0 + dir * d, base - wave(d) - 3.0);
                let mut leaf = c.gfx.path()?;
                leaf.arc(0.0, 0.0, 1.8, 3.4, 0.0, 2.0 * PI);
                leaf.close();
                let leaf = leaf.finish()?;
                c.with(pebble_ui::gfx::Affine::translate(x, y).then(pebble_ui::gfx::Affine::rotate(dir * 0.6)), |c| c.fill(&leaf, rgba(150, 172, 138, 0.7)));
                d += 14.0;
            }
        }
    }
    Ok(())
}

/// Hours since the first start today (`start_ms`, from the app); 0 before it.
pub fn day_hours(now_ms: i64, start_ms: i64) -> f32 { ((now_ms - start_ms).max(0) as f32) / 3.6e6 }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skins_follow_the_day() {
        assert_eq!(skin_for(50.0, 12, 2.0), Skin::default());
        assert_eq!(skin_for(95.0, 12, 0.0).fire, 1.0);
        assert_eq!(skin_for(3.0, 12, 0.0).frost, 0.6);
        assert!(skin_for(50.0, 23, 0.0).web && skin_for(50.0, 4, 0.0).web && !skin_for(50.0, 5, 0.0).web);
        assert_eq!(skin_for(50.0, 12, 10.0).vines, 0.5);
        assert_eq!(skin_for(50.0, 12, 14.0).vines, 1.0);
    }
}
