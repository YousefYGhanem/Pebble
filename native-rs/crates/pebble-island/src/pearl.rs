// Pip as a pearl (app/renderer/island/pearl.ts): a glass ball lit from the upper left, sitting in a seat of the island
// (the seat's outline is the island's own: `Bump` in shape.rs). The ball is painted pixel by pixel once for each colour
// and then reused, so he costs nothing at rest. size means the same as in pip.rs; the ball's radius comes from it.
use crate::pip::{self, Mood, PipLook};
use pebble_ui::gfx::{Affine, Canvas, Font, Image, Path};
use pebble_ui::Color;
use std::f32::consts::{PI, TAU};
use windows::core::Result;

pub const RADIUS: f32 = 0.64;
/// from this radius (px) on he shows small details
pub const BIG: f32 = 22.0;
/// how far the seat reaches past the ball
pub fn seat_gap(r: f32) -> f32 { if r < BIG { 5.6 } else { 8.0 } }

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    /// the colour he glows in
    pub color: Color,
    /// nothing goes on: paler
    pub calm: bool,
    /// asleep: darker
    pub dim: bool,
}

/// What `PipLook` needs to draw him as a pearl.
#[derive(Clone, Copy, Debug)]
pub struct Pearl {
    pub tint: Tint,
    /// the colour he comes from, and how far along he is (0–1)
    pub was: Option<Tint>,
    pub fade: f32,
    /// the eyes' shape on its way from one mood to the next
    pub eye: Option<[f32; 8]>,
    /// he sits on a light background
    pub on_light: bool,
}

impl Pearl {
    pub fn of(color: Color, calm: bool, on_light: bool) -> Pearl { Pearl { tint: Tint { color, calm, dim: false }, was: None, fade: 1.0, eye: None, on_light } }
}

/// The colour he glows in when nothing goes on: copper, like this app's icon, where a theme has Pebble's violet; a
/// theme with a colour of its own keeps it.
pub fn resting_glow(accent: Color) -> Color {
    const VIOLETS: [Color; 3] = [Color::rgb(0x75, 0x56, 0xfa), Color::rgb(0x8f, 0x7d, 0xff), Color::rgb(0x6a, 0x4c, 0xf0)];
    if VIOLETS.contains(&accent) { Color::rgb(0xd9, 0x79, 0x3c) } else { accent }
}

type Rgb = [f64; 3];
fn rgb(c: Color) -> Rgb { [c.r, c.g, c.b].map(f64::from) }
fn col(c: Rgb) -> Color { Color { r: c[0] as f32, g: c[1] as f32, b: c[2] as f32, a: 1.0 } }
fn luma(c: Color) -> f32 { 0.299 * c.r + 0.587 * c.g + 0.114 * c.b }

fn hsl([r, g, b]: Rgb) -> Rgb {
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (d, l) = (max - min, (max + min) / 2.0);
    if d == 0.0 { return [0.0, 0.0, l] }
    let h = if max == r { ((g - b) / d) % 6.0 } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    [(h * 60.0 + 360.0) % 360.0, d / (1.0 - (2.0 * l - 1.0).abs()), l]
}
fn from_hsl(h: f64, s: f64, l: f64) -> Rgb {
    [0.0, 8.0, 4.0].map(|n| { let k = (n + h.rem_euclid(360.0) / 30.0) % 12.0; l - s * l.min(1.0 - l) * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0) })
}

/// the second light that suits a hue (hue, shift): blue gets cyan, violet pink, copper gold, amber rose, green lime, red orange
const PARTNER: [(f64, f64); 8] = [(0.0, 26.0), (23.0, 17.0), (30.0, -48.0), (150.0, -72.0), (218.0, -36.0), (256.0, 72.0), (335.0, 34.0), (360.0, 26.0)];
/// three lights in the ball, from one colour: main, bright, accent
fn palette(c: Color) -> [Rgb; 3] {
    let [h, s, l] = hsl(rgb(c));
    let s = if s < 0.12 { s } else { s.max(0.7) };
    let shift = PARTNER.iter().min_by(|a, b| (a.0 - h).abs().total_cmp(&(b.0 - h).abs())).map_or(0.0, |p| p.1);
    [from_hsl(h, s, l.clamp(0.5, 0.62)), from_hsl(h, s, 0.84), from_hsl(h + shift, s, 0.66)]
}

// ---------- the ball ----------

fn smooth(a: f64, b: f64, x: f64) -> f64 { let k = ((x - a) / (b - a)).clamp(0.0, 1.0); k * k * (3.0 - 2.0 * k) }
fn fract(x: f64) -> f64 { x - x.floor() }
fn hash(x: f64, y: f64, z: f64) -> f64 {
    let [x, y, z] = [x, y, z].map(|v| fract(v * std::f64::consts::FRAC_1_PI + 0.1) * 17.0);
    fract(x * y * z * (x + y + z))
}
fn noise(x: f64, y: f64, z: f64) -> f64 {
    let (a, b, c) = (x.floor(), y.floor(), z.floor());
    let (u, v, w) = (smooth(0.0, 1.0, x - a), smooth(0.0, 1.0, y - b), smooth(0.0, 1.0, z - c));
    let m = |p: f64, q: f64, k: f64| p + (q - p) * k;
    let layer = |k: f64| m(m(hash(a, b, k), hash(a + 1.0, b, k), u), m(hash(a, b + 1.0, k), hash(a + 1.0, b + 1.0, k), u), v);
    m(layer(c), layer(c + 1.0), w)
}

/// The ball filling n × n pixels (BGRA premultiplied, its edge smoothed).
fn paint(n: usize, t: Tint, body: Color, on_light: bool) -> Vec<u8> {
    let (half, radius) = (n as f64 / 2.0, n as f64 / 2.0 - 1.0);
    let ([main, bright, accent], body) = (palette(t.color), rgb(body));
    let three = [main, accent, bright, main];
    let (glow, sheen, lit, edge) = (if t.calm { 0.5 } else { 0.85 }, if t.calm { 0.24 } else { 0.3 }, if t.dim { 0.5 } else { 1.0 }, if on_light { 0.3 } else { 0.26 });
    let mut out = vec![0; n * n * 4];
    for (i, px) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = (((i % n) as f64 + 0.5 - half) / radius, -((i / n) as f64 + 0.5 - half) / radius);
        let r = x.hypot(y);
        let cover = ((1.0 - r) * radius + 0.5).clamp(0.0, 1.0);
        if cover == 0.0 { continue }
        let z = (1.0 - r * r).max(0.0).sqrt();
        let (dif, low, rim) = (((-0.3 * x + 0.85 * y + 0.55 * z) / 1.056).max(0.0), ((0.15 * x - 0.95 * y + 0.2 * z) / 0.982).max(0.0), (1.0 - z).powi(3));
        let f = noise(x * 1.1, y * 1.1, z + 0.7) * 0.55 + noise(x * 2.233 + 7.1, y * 2.233 + 7.1, z * 2.03 + 8.5) * 0.3 + noise(x * 4.51 + 3.3, y * 4.51 + 3.3, z * 4.1 + 6.2) * 0.15;
        let band = ((y * 1.6 + x * 0.7) * 2.6 + f * 5.5 + 2.2).sin();
        let at = fract(f * 1.5 + band * 0.16 + 0.62) * 3.0;
        let k = (at as usize).min(2);
        let kk = smooth(0.0, 1.0, at - k as f64);
        let (up, side) = ((1.0 - smooth(-0.95, 0.55, y + f * 0.35 - 0.15)) * glow, smooth(-0.6, 0.7, x + f * 0.5 - 0.2));
        // the window's reflection, turned a little
        let (hx, hy) = (2.0 * z * x + 0.42, 2.0 * z * y - 0.74);
        let shine = 0.36 * (1.0 - smooth(0.05, 0.36, (hx * 0.92 + hy * 0.39).abs())) * (1.0 - smooth(0.0, 0.26, (hy * 0.92 - hx * 0.39).abs()));
        for c in 0..3 {
            let w = body[c];
            let (tone, rainbow) = (0.3 + 0.7 * w, three[k][c] + (three[k + 1][c] - three[k][c]) * kk);
            let mut s = (w + (bright[c] * tone - w) * 0.3) * (0.7 + 0.34 * dif);
            s += ((rainbow * 0.62 + 0.38) * tone * (0.78 + 0.26 * dif) - s) * (sheen + 0.2 * band * if t.calm { 0.7 } else { 1.0 });
            s += (main[c] + (accent[c] - main[c]) * side - s) * up;
            s = (s * (1.0 - edge * rim) + bright[c] * 0.3 * low.powi(5) + shine) * lit;
            px[2 - c] = (s.clamp(0.0, 1.0) * cover * 255.0).round() as u8;
        }
        px[3] = (cover * 255.0).round() as u8;
    }
    out
}

/// The ball at least px wide, painted once for its colours.
fn ball(px: f32, t: Tint, body: Color, on_light: bool) -> Image {
    type Key = (usize, Tint, Color, bool);
    thread_local!(static PAINTED: std::cell::RefCell<Vec<(Key, Image)>> = const { std::cell::RefCell::new(vec![]) });
    let n = if px <= 64.0 { 64 } else if px <= 128.0 { 128 } else { 256 };
    let key = (n, t, body, on_light);
    PAINTED.with_borrow_mut(|known| {
        if let Some((_, img)) = known.iter().find(|(k, _)| *k == key) { return img.clone() }
        if known.len() >= 16 { known.remove(0); } // album colours come and go
        let img = Image { width: n as u32, height: n as u32, bgra: paint(n, t, body, on_light).into() };
        known.push((key, img.clone()));
        img
    })
}

// ---------- his face ----------

/// Each eye is one brush stroke: start, bend and end (x, y), then how thick; last, how far his head tilts. All the same
/// shape of numbers, so one look flows into the next.
pub fn eyes(m: Mood) -> [f32; 8] {
    match m {
        Mood::Curious => [0.0, -0.065, 0.0, 0.0, 0.0, 0.065, 0.145, 0.1],
        Mood::Focused => [0.0, -0.02, 0.0, 0.005, 0.0, 0.03, 0.13, 0.0],
        Mood::Alert => [0.0, -0.075, 0.0, 0.0, 0.0, 0.075, 0.14, 0.0],
        Mood::Happy | Mood::Dancing => [-0.078, 0.045, 0.0, -0.115, 0.078, 0.045, 0.075, 0.0],
        Mood::Sad => [-0.07, -0.035, 0.01, -0.03, 0.07, 0.045, 0.075, 0.0],
        Mood::Sleepy => [-0.072, 0.01, 0.0, 0.07, 0.072, 0.01, 0.06, 0.0],
        Mood::Idle | Mood::Grumpy | Mood::Love | Mood::Dizzy => [0.0, -0.05, 0.0, 0.0, 0.0, 0.05, 0.13, 0.0],
    }
}

const WHITE: Color = Color::rgb(255, 255, 255);
const BLACK: Color = Color::rgb(0, 0, 0);
const fn hex(c: u32) -> Color { Color::rgb((c >> 16) as u8, (c >> 8) as u8, c as u8) }

/// The shadow he sits in and the light on the seat's lower lip: what makes him part of the island.
pub fn draw_seat(c: &Canvas, x: f32, y: f32, r: f32, on_light: bool) -> Result<()> {
    let reach = r + seat_gap(r);
    c.fill_radial(&arc(c, x, y, reach, 0.0, TAU)?, x, y, reach, reach, &[(r * 0.9 / reach, BLACK.alpha(if on_light { 0.2 } else { 0.62 })), (1.0, BLACK.alpha(0.0))])?;
    c.stroke_round(&arc(c, x, y, r + 2.6, PI * 0.14, PI * 0.86)?, WHITE.alpha(if on_light { 0.7 } else { 0.14 }), 1.0)
}

pub fn draw(c: &mut Canvas, p: &PipLook, look: &Pearl) -> Result<()> {
    let r = p.size * RADIUS;
    let (small, dancing, eye) = (r < BIG, p.mood == Mood::Dancing, look.eye.unwrap_or_else(|| eyes(p.mood)));
    let tf = Affine::translate(p.x, p.y + if dancing { (p.t * PI * 4.0).sin() * r * 0.05 } else { 0.0 })
        .then(Affine::rotate(eye[7] + if dancing { (p.t * PI * 2.0).sin() * 0.1 } else { 0.0 }))
        .then(Affine::scale((1.0 + p.squash) * r, (1.0 - p.squash) * r)); // from here 1 is his radius
    let bright = col(palette(look.tint.color)[1]);
    c.upright(p.x, 0.0, |c| c.with(tf, |c| -> Result<()> {
        let px = r * 2.0 * c.scale;
        let fading = look.was.filter(|_| look.fade < 1.0);
        if let Some(was) = fading { c.image(&ball(px, was, p.body, look.on_light), -1.0, -1.0, 2.0, 2.0, 0.0, 1.0)?; }
        c.image(&ball(px, look.tint, p.body, look.on_light), -1.0, -1.0, 2.0, 2.0, 0.0, if fading.is_some() { look.fade.max(0.0) } else { 1.0 })?;
        let hat = p.custom.is_some() || p.outfit.is_some_and(|o| pip::HATS.contains(&o));
        // its shadow on his head
        if hat { c.fill_radial(&arc(c, 0.0, 0.0, 1.0, 0.0, TAU)?, 0.0, -1.0, 0.75, 0.75, &[(0.25, hex(0x28145a).alpha(0.34)), (1.0, hex(0x140a32).alpha(0.0))])?; }
        // dark eyes on a light ball, light ones on a dark ball
        let dark = luma(p.body) < 0.5;
        let ink = if (luma(p.visor) - luma(p.body)).abs() >= 0.35 { p.visor } else if dark { Color { r: (bright.r + 1.0) / 2.0, g: (bright.g + 1.0) / 2.0, b: (bright.b + 1.0) / 2.0, a: 1.0 } } else { hex(0x141022) };
        face(c, p, &eye, ink, small, !dark)?;
        match (p.custom, p.outfit) {
            (Some(svg), _) => c.with(Affine::scale(1.0 / r, 1.0 / r), |c| svg.draw(c, 2.0 * r, 2.0 * r))?,
            (None, Some(o)) => c.with(if hat && small { Affine::scale(1.08, 1.04) } else { Affine::IDENTITY }, |c| dress(c, o, small, bright))?,
            _ => {}
        }
        if p.mood == Mood::Sleepy {
            // (letters are laid out at their real size)
            c.with(Affine::scale(1.0 / r, 1.0 / r), |c| -> Result<()> {
                for (size, x, y) in [(0.42, 0.74, -0.62), (0.3, 1.02, -0.94)] {
                    c.line("z", &Font { weight: 700, ..Font::new("Segoe UI", (size * r).max(1.0)) }, x * r, y * r, if look.on_light { look.tint.color } else { bright }.alpha(0.9))?;
                }
                Ok(())
            })?;
        }
        Ok(())
    }))
}

fn face(c: &mut Canvas, p: &PipLook, e: &[f32; 8], ink: Color, small: bool, glint: bool) -> Result<()> {
    let (z, gap) = if small { (2.4, 0.37) } else { (2.0, 0.34) };
    for d in [-1.0f32, 1.0] {
        let open = if p.wink && d == 1.0 { 0.0 } else { p.open };
        c.with(Affine::translate(d * gap + p.look_x * 0.14, -0.04 + p.look_y * 0.09), |c| -> Result<()> {
            match p.mood {
                Mood::Love => pip::heart(c, 0.0, 0.0, 0.56 * (1.0 + (p.t * 6.0).sin() * 0.05), hex(0xe8246f)),
                Mood::Dizzy => {
                    let mut b = c.gfx.path()?;
                    b.move_to(0.0, 0.0);
                    for i in 1..=44 {
                        let (a, q) = (i as f32 / 44.0 * 12.0 + p.t * 5.0 * d, i as f32 / 44.0 * 0.26);
                        b.line_to(a.cos() * q, a.sin() * q);
                    }
                    c.stroke_round(&b.finish()?, ink, if small { 0.09 } else { 0.06 })
                }
                _ => {
                    let stroke = curve(c, &[&[e[0] * z * d, e[1] * z * open], &[e[2] * z * d, e[3] * z, e[4] * z * d, e[5] * z * open]], false)?;
                    let width = e[6] * z * (0.35 + 0.65 * open);
                    if p.mood == Mood::Grumpy { // the upper lid slants down to the middle
                        let (l, r) = if d > 0.0 { (0.1, -0.3) } else { (-0.3, 0.1) };
                        let lid = curve(c, &[&[-0.4, l], &[0.4, r], &[0.4, 0.5], &[-0.4, 0.5]], true)?;
                        return c.layer(&lid, 1.0, |c| c.stroke_round(&stroke, ink, width))?
                    }
                    c.stroke_round(&stroke, ink, width)?;
                    if !small && glint && open > 0.8 && e[0].abs() < 0.02 { c.circle(-0.035, e[1] * z - 0.02, 0.042, WHITE.alpha(0.9)); }
                    Ok(())
                }
            }
        })?;
        match p.mood {
            Mood::Grumpy => c.stroke_round(&curve(c, &[&[d * (gap - 0.15), -0.2], &[d * (gap + 0.17), -0.35]], false)?, ink, if small { 0.1 } else { 0.07 })?,
            Mood::Alert if p.outfit.is_none() => c.stroke_round(&curve(c, &[&[d * gap - 0.11, -0.44], &[d * gap, -0.52, d * gap + 0.11, -0.44]], false)?, ink, if small { 0.09 } else { 0.06 })?,
            _ => {}
        }
    }
    Ok(())
}

// ---------- outfits: drawn round a head of radius 1, lit from the upper left like him ----------

/// points: [x, y] a line, [bend x, bend y, x, y] a curve
fn curve(c: &Canvas, points: &[&[f32]], closed: bool) -> Result<Path> {
    let mut b = c.gfx.path()?;
    b.move_to(points[0][0], points[0][1]);
    for p in &points[1..] { if let [cx, cy, x, y] = **p { b.quad_to(cx, cy, x, y) } else { b.line_to(p[0], p[1]) } }
    if closed { b.close(); }
    b.finish()
}

fn arc(c: &Canvas, x: f32, y: f32, r: f32, a0: f32, a1: f32) -> Result<Path> {
    let mut b = c.gfx.path()?;
    b.arc(x, y, r, r, a0, a1);
    if a1 - a0 >= TAU { b.close(); }
    b.finish()
}

/// A gradient from (x0, y0) to (x1, y1), its colours evenly apart.
struct Lin([f32; 4], [u32; 3]);
impl Lin {
    fn stops(&self) -> [(f32, Color); 3] { let c = self.1.map(hex); [(0.0, c[0]), (0.5, c[1]), (1.0, c[2])] }
    fn fill(&self, c: &Canvas, p: &Path) -> Result<()> { c.fill_linear(p, self.0, &self.stops()) }
    fn stroke(&self, c: &Canvas, p: &Path, width: f32) -> Result<()> { c.stroke_linear(p, self.0, &self.stops(), width) }
}

/// A bead with a light on its upper left.
fn bead(c: &Canvas, x: f32, y: f32, r: f32, a: u32, b: u32) -> Result<()> {
    c.fill_radial(&arc(c, x, y, r, 0.0, TAU)?, x - r * 0.35, y - r * 0.4, r * 1.5, r * 1.5, &[(0.0, hex(a)), (1.0, hex(b))])
}

fn dress(c: &mut Canvas, id: &str, small: bool, glow: Color) -> Result<()> {
    let turned = |x: f32, y: f32, a: f32| Affine::translate(x, y).then(Affine::rotate(a));
    match id {
        "glasses" => {
            let (gap, r, lw) = if small { (0.38, 0.33, 0.085) } else { (0.35, 0.31, 0.06) };
            let gold = Lin([-0.7, -0.4, 0.7, 0.3], [0xfff0bd, 0xd9a93f, 0x8f6416]);
            for d in [-1.0f32, 1.0] {
                let ring = arc(c, d * gap, -0.04, r, 0.0, TAU)?;
                c.fill(&ring, WHITE.alpha(0.14));
                gold.stroke(c, &ring, lw)?;
                gold.stroke(c, &curve(c, &[&[d * (gap + r), -0.1], &[d * 0.97, -0.2]], false)?, lw)?;
                c.stroke(&arc(c, d * gap, -0.04, r * 0.7, 3.5, 4.3)?, WHITE.alpha(0.75), 0.035);
            }
            gold.stroke(c, &curve(c, &[&[-gap + r * 0.96, -0.1], &[0.0, -0.19, gap - r * 0.96, -0.1]], false)?, lw)
        }
        "cap" => c.with(Affine::rotate(-0.1), |c| {
            Lin([-0.8, -1.2, 0.7, -0.3], [0x7fb0ff, 0x2f6be6, 0x173f9e]).fill(c, &curve(c, &[&[-0.93, -0.4], &[-0.98, -1.16, 0.0, -1.2], &[0.95, -1.16, 0.93, -0.42], &[0.0, -0.66, -0.93, -0.4]], true)?)?;
            for seam in [[0.0, -1.18, 0.1, -0.85, 0.02, -0.56], [-0.1, -1.18, -0.55, -0.95, -0.56, -0.48]] { c.stroke(&curve(c, &[&seam[..2], &seam[2..]], false)?, hex(0x0a1e5a).alpha(0.35), 0.035); }
            Lin([0.0, -0.6, 0.3, -0.2], [0x4d86f5, 0x325fc2, 0x16398f]).fill(c, &curve(c, &[&[-0.1, -0.56], &[0.55, -0.62, 0.95, -0.5], &[1.5, -0.42, 1.5, -0.22], &[1.45, -0.12, 1.1, -0.24], &[0.5, -0.42, -0.1, -0.44]], true)?)?;
            bead(c, 0.0, -1.19, 0.07, 0x9cc2ff, 0x2a5fd0)
        }),
        "headphones" => {
            Lin([-1.0, -1.2, 1.0, 0.0], [0x8f909c, 0x3a3b45, 0x22232a]).stroke(c, &arc(c, 0.0, -0.02, 1.07, PI * 1.07, PI * 1.93)?, 0.15)?;
            c.stroke_round(&arc(c, 0.0, -0.02, 1.11, PI * 1.2, PI * 1.55)?, WHITE.alpha(0.4), 0.03)?;
            for d in [-1.0f32, 1.0] {
                c.fill(&c.gfx.rrect(d * 0.95 - 0.1, -0.32, 0.2, 0.66, 0.1, 0.1)?, hex(0x17181d));
                Lin([0.0, -0.3, 0.0, 0.35], [0x6d6e7a, 0x4c4d57, 0x2b2c34]).fill(c, &c.gfx.rrect(d * 1.1 - 0.13, -0.27, 0.26, 0.56, 0.12, 0.12)?)?;
                c.fill(&c.gfx.rrect(d * 1.14 - 0.025, -0.11, 0.05, 0.24, 0.025, 0.025)?, glow);
            }
            Ok(())
        }
        "crown" => c.with(turned(0.06, 0.06, 0.1), |c| {
            Lin([-0.5, -1.4, 0.5, -0.7], [0xfff3b8, 0xf0bb3c, 0xa86e12]).fill(c, &curve(c, &[&[-0.56, -0.78], &[-0.64, -1.2], &[-0.3, -1.0], &[0.0, -1.38], &[0.3, -1.0], &[0.64, -1.2], &[0.56, -0.78], &[0.0, -0.92, -0.56, -0.78]], true)?)?;
            c.stroke(&curve(c, &[&[-0.57, -0.86], &[0.0, -1.0, 0.57, -0.86]], false)?, hex(0x784600).alpha(0.35), 0.04);
            for (x, y, r) in [(-0.64, -1.22, 0.075), (0.0, -1.4, 0.085), (0.64, -1.22, 0.075)] { bead(c, x, y, r, 0xffffff, 0xe8a92e)?; }
            if small { Ok(()) } else { bead(c, 0.0, -1.03, 0.075, 0xffb3d2, 0xd01e6a) }
        }),
        "witch" => c.with(Affine::rotate(-0.08), |c| {
            Lin([-0.5, -1.5, 0.6, -0.6], [0x9a74e0, 0x5a34a6, 0x2c1560]).fill(c, &curve(c, &[&[-0.58, -0.72], &[-0.42, -1.2, -0.1, -1.5], &[0.15, -1.72, 0.62, -1.5], &[0.3, -1.46, 0.3, -1.3], &[0.46, -1.0, 0.58, -0.74], &[0.0, -0.6, -0.58, -0.72]], true)?)?;
            Lin([-1.0, -0.9, 1.0, -0.5], [0x8a63d6, 0x4a2892, 0x25114f]).fill(c, &curve(c, &[&[-1.22, -0.6], &[-0.9, -0.9, -0.5, -0.82], &[0.0, -0.72, 0.5, -0.82], &[0.9, -0.9, 1.22, -0.6], &[0.6, -0.5, 0.0, -0.5], &[-0.6, -0.5, -1.22, -0.6]], true)?)?;
            c.fill(&curve(c, &[&[-0.54, -0.82], &[0.0, -0.68, 0.54, -0.82], &[0.48, -0.97], &[0.0, -0.83, -0.48, -0.97]], true)?, hex(0x1a0d38));
            if !small { c.stroke(&c.gfx.rrect(-0.09, -0.9, 0.18, 0.15, 0.0, 0.0)?, hex(0xf3bf45), 0.045); }
            Ok(())
        }),
        "santa" => {
            Lin([-0.6, -1.5, 0.8, -0.5], [0xff7a70, 0xdc2f35, 0x8c0f1f]).fill(c, &curve(c, &[&[-0.74, -0.68], &[-0.6, -1.45, 0.15, -1.5], &[0.95, -1.5, 1.16, -0.78], &[1.1, -0.66, 1.0, -0.72], &[0.86, -1.02, 0.62, -1.06], &[0.74, -0.9, 0.74, -0.68], &[0.0, -0.86, -0.74, -0.68]], true)?)?;
            c.stroke(&curve(c, &[&[0.62, -1.06], &[0.4, -1.2, 0.12, -1.18]], false)?, hex(0x5a000f).alpha(0.3), 0.04);
            Lin([0.0, -0.95, 0.0, -0.5], [0xffffff, 0xe7e9f3, 0xcfd3e6]).stroke(c, &curve(c, &[&[-0.74, -0.6], &[0.0, -0.88, 0.74, -0.6]], false)?, 0.25)?;
            bead(c, 1.09, -0.66, 0.17, 0xffffff, 0xc3c8de)
        }
        "party" => c.with(turned(0.05, 0.04, 0.12), |c| {
            let cone = curve(c, &[&[-0.46, -0.8], &[0.0, -1.52], &[0.46, -0.8], &[0.0, -0.94, -0.46, -0.8]], true)?;
            Lin([-0.4, -1.2, 0.45, -0.8], [0xb49bff, 0x7a4dff, 0x4320b0]).fill(c, &cone)?;
            let (stripes, step, lw): (&[u32], f32, f32) = if small { (&[0xffd45e, 0xff7cc0], 0.34, 0.16) } else { (&[0xffd45e, 0xff7cc0, 0x5fe3ff], 0.24, 0.1) };
            c.layer(&cone, 1.0, |c| -> Result<()> {
                for (i, k) in stripes.iter().enumerate() { let up = i as f32 * step; c.stroke(&curve(c, &[&[-0.6, -0.86 - up], &[0.6, -1.1 - up]], false)?, hex(*k), lw); }
                Ok(())
            })??;
            bead(c, 0.0, -1.52, 0.12, 0xfff6c9, 0xf0ab2a)
        }),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_ball_in_the_colour_it_is_given() {
        let t = Tint { color: Color::rgb(59, 130, 246), calm: false, dim: false };
        let px = paint(64, t, Color::rgb(236, 233, 246), false);
        let at = |x: usize, y: usize| &px[(y * 64 + x) * 4..][..4];
        assert_eq!((at(0, 0)[3], at(32, 32)[3]), (0, 255));
        assert!(at(28, 54)[0] as i32 > at(28, 54)[2] as i32 + 60, "his lower half glows blue: {:?}", at(28, 54));
        assert!(px.as_chunks::<4>().0.iter().all(|p| p[..3].iter().all(|c| *c <= p[3])), "premultiplied");
        for c in palette(Color::rgb(128, 128, 128)) { assert!(c.iter().all(|v| (v - c[0]).abs() < 0.01), "a grey theme stays grey") }
    }

    #[test]
    fn copper_stands_in_for_violet_only() {
        assert_eq!(resting_glow(Color::rgb(0x4f, 0x8c, 0xff)), Color::rgb(0x4f, 0x8c, 0xff));
        for id in ["default", "black", "graphite", "mist"] {
            let tok = pebble_core::theme::built_in(id).unwrap().tokens;
            assert_ne!(resting_glow(tok.color(&tok.accent)), tok.color(&tok.accent), "{id}");
        }
    }
}
