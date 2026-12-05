// Pip, drawn in code (app/renderer/island/pip.ts): a soft pebble with a dark visor, two eyes in the colour of what goes
// on, and a small gem on top. Every colour comes from the theme, so a theme restyles him completely. size = the body's
// height in app px; everything else scales from it.
use pebble_ui::gfx::{Affine, Canvas, Font};
use pebble_ui::Color;
use std::f32::consts::PI;
use windows::core::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood { Idle, Curious, Focused, Alert, Happy, Love, Sleepy, Dizzy, Grumpy, Dancing, Sad }

pub struct PipLook<'a> {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub mood: Mood,
    /// eyes and gem: the colour of what the agent does
    pub color: Color,
    pub body: Color,
    pub visor: Color,
    /// 0 = eyes closed … 1 = open (hello, goodbye, blinking)
    pub open: f32,
    pub wink: bool,
    /// where the eyes look, -1 … 1
    pub look_x: f32,
    pub look_y: f32,
    /// seconds, for moods that move (dizzy, dancing)
    pub t: f32,
    /// jelly squash: >0 wider and lower
    pub squash: f32,
    pub outfit: Option<&'a str>,
    /// your own outfit (an SVG from the outfits folder), drawn instead of a built-in
    pub custom: Option<&'a SvgOutfit>,
}

impl Default for PipLook<'_> {
    fn default() -> Self {
        PipLook {
            x: 0.0, y: 0.0, size: 16.0, mood: Mood::Idle, color: Color::rgb(0x53, 0xe4, 0xff), body: Color::rgb(0xec, 0xe9, 0xf6),
            visor: Color::rgb(0x15, 0x15, 0x1c), open: 1.0, wink: false, look_x: 0.0, look_y: 0.0, t: 0.0, squash: 0.0, outfit: None, custom: None,
        }
    }
}

const HEART: Color = Color::rgb(0xff, 0x5c, 0x8a);

/// Outfits that sit on top of the head (they need room above Pip).
pub const HATS: &[&str] = &["cap", "crown", "santa", "witch", "party"];

pub fn draw(c: &mut Canvas, p: &PipLook) -> Result<()> {
    let (s, w, h) = (p.size, p.size * 1.3, p.size);
    let mut tf = Affine::translate(p.x, p.y);
    if p.mood == Mood::Dancing {
        tf = tf.then(Affine::translate(0.0, (p.t * PI * 4.0).sin() * s * 0.06)).then(Affine::rotate((p.t * PI * 2.0).sin() * 0.08));
    }
    tf = tf.then(Affine::scale(1.0 + p.squash, 1.0 - p.squash));
    c.with(tf, |c| {
        // body: a pebble, rounder on top than at the bottom
        c.fill(&c.gfx.rrect(-w / 2.0, -h / 2.0, w, h, h * 0.56, h * 0.42)?, p.body);
        // visor
        let (vw, vh, vy) = (w * 0.78, h * 0.46, -h * 0.06);
        c.fill(&c.gfx.rrect(-vw / 2.0, vy - vh / 2.0, vw, vh, vh * 0.45, vh * 0.45)?, p.visor);
        eyes(c, p, w, vy, vh)?;
        brows(c, p, w, vy, vh)?;
        if p.mood == Mood::Sleepy { zzz(c, p, s, w, h)?; }
        match (p.custom, p.outfit) {
            (Some(svg), _) => svg.draw(c, w, h)?,
            (None, Some(o)) => outfit(c, o, s, w, h)?,
            _ => gem(c, p.color, s, h)?,
        }
        Ok(())
    })
}

fn eyes(c: &mut Canvas, p: &PipLook, w: f32, vy: f32, vh: f32) -> Result<()> {
    let (s, ew) = (p.size, p.size * 0.13);
    let (lx, ly) = (p.look_x * s * 0.05, p.look_y * s * 0.04);
    let lw = (s * 0.07).max(1.2);
    for side in [-1.0f32, 1.0] {
        let (cx, cy) = (side * w * 0.17 + lx, vy + ly);
        match p.mood {
            Mood::Happy | Mood::Dancing => {
                let mut b = c.gfx.path()?;
                b.move_to(cx - ew * 0.8, cy + vh * 0.12);
                b.quad_to(cx, cy - vh * 0.42, cx + ew * 0.8, cy + vh * 0.12);
                c.stroke_round(&b.finish()?, p.color, lw)?;
            }
            Mood::Love => heart(c, cx, cy, s * 0.17, HEART)?,
            Mood::Sleepy => {
                let mut b = c.gfx.path()?;
                b.move_to(cx - ew * 0.7, cy + vh * 0.05);
                b.line_to(cx + ew * 0.7, cy + vh * 0.05);
                c.stroke_round(&b.finish()?, p.color, lw)?;
            }
            Mood::Sad => {
                let mut b = c.gfx.path()?;
                b.move_to(cx - ew * 0.6, cy - ew * 0.6);
                b.line_to(cx + ew * 0.6, cy + ew * 0.6);
                b.move_to(cx + ew * 0.6, cy - ew * 0.6);
                b.line_to(cx - ew * 0.6, cy + ew * 0.6);
                c.stroke_round(&b.finish()?, p.color, lw)?;
            }
            Mood::Dizzy => {
                let (r, turn) = (ew * 0.95, p.t * 6.0 * side);
                let mut b = c.gfx.path()?;
                b.move_to(cx, cy);
                for i in 1..=40 {
                    let (a, rr) = (turn + i as f32 / 40.0 * PI * 4.0, i as f32 / 40.0 * r);
                    b.line_to(cx + a.cos() * rr, cy + a.sin() * rr);
                }
                c.stroke_round(&b.finish()?, p.color, (r * 0.28).max(1.0))?;
            }
            _ => {
                let tall = match p.mood { Mood::Focused => 0.62, Mood::Grumpy => 0.7, Mood::Alert => 1.15, Mood::Curious => 1.1, _ => 1.0 };
                let closed = if p.wink && side == 1.0 { 0.0 } else { 1.0 };
                let eh = (lw * 0.8).max(s * 0.26 * tall * p.open * closed);
                let down = if p.mood == Mood::Focused { vh * 0.08 } else { 0.0 };
                c.fill(&c.gfx.rrect(cx - ew / 2.0, cy - eh / 2.0 + down, ew, eh, ew / 2.0, ew / 2.0)?, p.color);
            }
        }
    }
    Ok(())
}

/// Raised brows when asking; slanted inward when grumpy. Drawn on the body, above the visor.
fn brows(c: &mut Canvas, p: &PipLook, w: f32, vy: f32, vh: f32) -> Result<()> {
    if p.mood != Mood::Alert && p.mood != Mood::Grumpy { return Ok(()) }
    let (s, y) = (p.size, vy - vh / 2.0 - p.size * 0.08);
    for side in [-1.0f32, 1.0] {
        let cx = side * w * 0.17;
        let mut b = c.gfx.path()?;
        if p.mood == Mood::Alert {
            b.move_to(cx - s * 0.08, y + s * 0.01);
            b.quad_to(cx, y - s * 0.06, cx + s * 0.08, y + s * 0.01);
        } else {
            b.move_to(cx - side * s * 0.1, y - s * 0.04); // inner end lower
            b.line_to(cx + side * s * 0.06, y + s * 0.03);
        }
        c.stroke_round(&b.finish()?, p.visor, (s * 0.06).max(1.2))?;
    }
    Ok(())
}

fn gem(c: &mut Canvas, color: Color, s: f32, h: f32) -> Result<()> {
    let (g, y) = (s * 0.11, -h / 2.0 - s * 0.11 * 0.55);
    let mut b = c.gfx.path()?;
    b.move_to(0.0, y - g);
    b.line_to(g * 0.8, y);
    b.line_to(0.0, y + g);
    b.line_to(-g * 0.8, y);
    b.close();
    c.fill(&b.finish()?, color);
    Ok(())
}

pub fn heart(c: &mut Canvas, x: f32, y: f32, size: f32, color: Color) -> Result<()> {
    let r = size / 2.0;
    let mut b = c.gfx.path()?;
    b.move_to(x, y + r * 0.9);
    b.cubic_to(x - r * 1.4, y - r * 0.1, x - r * 0.6, y - r * 1.2, x, y - r * 0.45);
    b.cubic_to(x + r * 0.6, y - r * 1.2, x + r * 1.4, y - r * 0.1, x, y + r * 0.9);
    b.close();
    c.fill(&b.finish()?, color);
    Ok(())
}

fn zzz(c: &mut Canvas, p: &PipLook, s: f32, w: f32, h: f32) -> Result<()> {
    let big = Font { weight: 700, ..Font::new("Segoe UI", (s * 0.34).round().max(1.0)) };
    let small = Font { weight: 700, ..Font::new("Segoe UI", (s * 0.24).round().max(1.0)) };
    c.line("z", &big, w * 0.42, -h * 0.42, p.color)?;
    c.line("z", &small, w * 0.62, -h * 0.68, p.color)?;
    Ok(())
}

// ---------- outfits: drawn from the top of the head (y = -h/2) ----------

fn cone(c: &mut Canvas, h: f32, base: f32, tall: f32, tilt: f32, fill: Color) -> Result<()> {
    let top = -h / 2.0;
    let mut b = c.gfx.path()?;
    b.move_to(-base / 2.0, top + h * 0.06);
    b.line_to(tilt, top - tall);
    b.line_to(base / 2.0, top + h * 0.06);
    b.close();
    c.fill(&b.finish()?, fill);
    Ok(())
}

fn ellipse(c: &mut Canvas, cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32, fill: Color) -> Result<()> {
    let mut b = c.gfx.path()?;
    b.arc(cx, cy, rx, ry, a0, a1);
    b.close();
    c.fill(&b.finish()?, fill);
    Ok(())
}

fn ring(c: &mut Canvas, cx: f32, cy: f32, r: f32, a0: f32, a1: f32, color: Color, width: f32) -> Result<()> {
    let mut b = c.gfx.path()?;
    b.arc(cx, cy, r, r, a0, a1);
    c.stroke(&b.finish()?, color, width);
    Ok(())
}

fn outfit(c: &mut Canvas, id: &str, s: f32, w: f32, h: f32) -> Result<()> {
    let white = Color::rgb(255, 255, 255);
    match id {
        "glasses" => {
            let (gold, lw) = (Color::rgb(0xd9, 0xb6, 0x5d), (s * 0.045).max(1.0));
            for side in [-1.0f32, 1.0] { ring(c, side * w * 0.17, -s * 0.06, s * 0.17, 0.0, 2.0 * PI, gold, lw)?; }
            let mut b = c.gfx.path()?;
            b.move_to(-w * 0.17 + s * 0.17, -s * 0.08);
            b.line_to(w * 0.17 - s * 0.17, -s * 0.08);
            c.stroke(&b.finish()?, gold, lw);
        }
        "cap" => {
            let (top, blue) = (-h / 2.0 + s * 0.05, Color::rgb(0x3b, 0x82, 0xf6));
            ellipse(c, 0.0, top, w * 0.38, s * 0.26, PI, 2.0 * PI, blue)?;
            c.fill(&c.gfx.rrect(w * 0.05, top - s * 0.04, w * 0.5, s * 0.09, s * 0.04, s * 0.04)?, blue); // brim
        }
        "headphones" => {
            let dark = Color::rgb(0x2b, 0x2b, 0x33);
            ring(c, 0.0, -s * 0.05, w * 0.52, PI * 1.08, PI * 1.92, dark, (s * 0.08).max(1.5))?;
            for side in [-1.0f32, 1.0] { c.fill(&c.gfx.rrect(side * w * 0.5 - s * 0.09, -s * 0.2, s * 0.18, s * 0.34, s * 0.07, s * 0.07)?, dark); }
        }
        "crown" => {
            let (top, cw, ch) = (-h / 2.0 + s * 0.04, w * 0.5, s * 0.3);
            let mut b = c.gfx.path()?;
            b.move_to(-cw / 2.0, top);
            for (x, y) in [(-cw / 2.0, top - ch), (-cw / 4.0, top - ch * 0.45), (0.0, top - ch), (cw / 4.0, top - ch * 0.45), (cw / 2.0, top - ch), (cw / 2.0, top)] { b.line_to(x, y); }
            b.close();
            c.fill(&b.finish()?, Color::rgb(0xf2, 0xc9, 0x4c));
        }
        "santa" => {
            cone(c, h, w * 0.66, s * 0.62, w * 0.28, Color::rgb(0xd9, 0x3a, 0x3a))?;
            c.fill(&c.gfx.rrect(-w * 0.36, -h / 2.0 - s * 0.02, w * 0.72, s * 0.13, s * 0.06, s * 0.06)?, white);
            c.circle(w * 0.28, -h / 2.0 - s * 0.62, s * 0.08, white);
        }
        "witch" => {
            let purple = Color::rgb(0x5b, 0x3a, 0x8c);
            ellipse(c, 0.0, -h / 2.0 + s * 0.04, w * 0.52, s * 0.07, 0.0, 2.0 * PI, purple)?;
            cone(c, h, w * 0.5, s * 0.66, -w * 0.12, purple)?;
        }
        "party" => {
            cone(c, h, w * 0.44, s * 0.6, 0.0, Color::rgb(0x7c, 0x5c, 0xff))?;
            c.circle(0.0, -h / 2.0 - s * 0.6, s * 0.08, Color::rgb(0xf2, 0xc9, 0x4c));
        }
        _ => {}
    }
    Ok(())
}

// ---------- looks and outfits (shared/pip.ts) ----------

/// Pip's colours: the theme's, one of the app icons', or your own (`pip.look`), in Electron's order.
pub const LOOKS: &[&str] = &["theme", "lavender", "cream", "graphite", "custom"];

/// (body, visor) for a look (pipColors); a custom colour that doesn't parse falls back to the theme's.
pub fn colors(look: &str, body: &str, visor: &str, tokens: &pebble_core::theme::Tokens) -> (Color, Color) {
    let theme = (tokens.color(&tokens.pip_body), tokens.color(&tokens.pip_visor));
    match look {
        "custom" => (Color::parse(body).unwrap_or(theme.0), Color::parse(visor).unwrap_or(theme.1)),
        "lavender" => (Color::rgb(0xe4, 0xdc, 0xff), Color::rgb(0x1c, 0x17, 0x30)),
        "cream" => (Color::rgb(0xf1, 0xe4, 0xcf), Color::rgb(0x1d, 0x16, 0x28)),
        "graphite" => (Color::rgb(0x4a, 0x49, 0x58), Color::rgb(0x08, 0x07, 0x0e)),
        _ => theme,
    }
}

/// The built-in outfits in Electron's order: (id, finished tasks that unlock it; None = worn in its season).
pub const OUTFITS: &[(&str, Option<u32>)] = &[
    ("glasses", Some(10)), ("cap", Some(25)), ("headphones", Some(50)), ("crown", Some(100)),
    ("witch", None), ("santa", None), ("party", None),
];

/// A seasonal outfit's dates, inclusive: (month, day) to (month, day); party crosses new year.
fn season(id: &str) -> Option<((u32, u32), (u32, u32))> {
    match id { "witch" => Some(((10, 24), (10, 31))), "santa" => Some(((12, 1), (12, 26))), "party" => Some(((12, 31), (1, 1))), _ => None }
}

/// `id` is in season on (month, day).
pub fn in_season(id: &str, (m, d): (u32, u32)) -> bool {
    let Some(((m1, d1), (m2, d2))) = season(id) else { return false };
    let (v, from, to) = (m * 100 + d, m1 * 100 + d1, m2 * 100 + d2);
    if from <= to { v >= from && v <= to } else { v >= from || v <= to }
}

/// Built-in outfits you can wear: earned by tasks, or in season on (month, day).
pub fn wearable(done: u32, date: (u32, u32)) -> Vec<&'static str> {
    OUTFITS.iter().filter(|(id, tasks)| tasks.is_some_and(|n| done >= n) || in_season(id, date)).map(|(id, _)| *id).collect()
}

/// The outfit to draw for `pip.outfit`: "none"; "auto" = the season's, else nothing; or an id you may wear (a built-in
/// you earned or in season, or one of your own).
pub fn outfit_for(setting: &str, done: u32, date: (u32, u32), custom: &[String]) -> Option<String> {
    match setting {
        "none" => None,
        "auto" => OUTFITS.iter().find(|(id, _)| in_season(id, date)).map(|(id, _)| id.to_string()),
        s if custom.iter().any(|c| c == s) || wearable(done, date).contains(&s) => Some(s.to_string()),
        _ => None,
    }
}

/// Your own outfit: the shapes of an SVG file, drawn on Pip's head like Electron's drawImage. Paths, circles, ellipses,
/// rects, polygons, polylines and lines with fill, stroke and opacity, inherited from groups.
/// shortcut: no transforms, gradients, text or CSS classes; rasterize with D2D's SVG document if people's files need them.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgOutfit {
    /// viewBox: x, y, width, height
    pub view: [f32; 4],
    #[allow(clippy::type_complexity)]
    shapes: Vec<(String, Option<Color>, Option<(Color, f32)>)>,
}

fn attrs(tag: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut rest = tag;
    while let Some(eq) = rest.find('=') {
        let name = rest[..eq].split_whitespace().last().unwrap_or("").to_string();
        let after = rest[eq + 1..].trim_start();
        let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else { break };
        let Some(end) = after[1..].find(q) else { break };
        let value = &after[1..1 + end];
        if name == "style" {
            for decl in value.split(';') { if let Some((k, v)) = decl.split_once(':') { out.push((k.trim().into(), v.trim().into())); } }
        } else { out.push((name, value.into())); }
        rest = &after[end + 2..];
    }
    out
}

fn paint(v: &str) -> Option<Option<Color>> {
    let v = v.trim();
    Some(match v {
        "none" | "transparent" => None,
        "white" => Some(Color::rgb(255, 255, 255)),
        _ => Some(Color::parse(v).unwrap_or(Color::rgb(0, 0, 0))), // shortcut: CSS names and rgb() draw black
    })
}

impl SvgOutfit {
    /// Reads an SVG file's text; None when it has nothing drawable.
    pub fn parse(svg: &str) -> Option<SvgOutfit> {
        let num = |a: &[(String, String)], k: &str| a.iter().rev().find(|(n, _)| n == k).and_then(|(_, v)| v.trim().trim_end_matches("px").parse::<f32>().ok());
        let mut view = None;
        let mut stack: Vec<Vec<(String, String)>> = vec![vec![]];
        let mut shapes = vec![];
        for part in svg.split('<').skip(1) {
            let Some(end) = part.find('>') else { continue };
            let tag = &part[..end];
            if let Some(close) = tag.strip_prefix('/') {
                if close.trim() == "g" && stack.len() > 1 { stack.pop(); }
                continue;
            }
            let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            let own = attrs(&tag[name.len()..]);
            let mut a: Vec<(String, String)> = stack.last().cloned().unwrap_or_default();
            a.retain(|(k, _)| !matches!(k.as_str(), "d" | "x" | "y" | "width" | "height" | "cx" | "cy" | "r" | "rx" | "ry" | "points" | "x1" | "y1" | "x2" | "y2" | "opacity"));
            let parent_opacity = num(stack.last().map_or(&[][..], |v| v.as_slice()), "opacity").unwrap_or(1.0);
            a.extend(own);
            let g = |k: &str| num(&a, k).unwrap_or(0.0);
            let d = match name.as_str() {
                "svg" => {
                    let vb: Vec<f32> = a.iter().find(|(k, _)| k == "viewBox").map(|(_, v)| v.split([' ', ',']).filter_map(|n| n.parse().ok()).collect()).unwrap_or_default();
                    view = if vb.len() == 4 { Some([vb[0], vb[1], vb[2], vb[3]]) } else { num(&a, "width").zip(num(&a, "height")).map(|(w, h)| [0.0, 0.0, w, h]) };
                    a.retain(|(k, _)| k != "width" && k != "height");
                    stack.push(a);
                    continue;
                }
                "g" => { if !tag.ends_with('/') { a.push(("opacity".into(), (parent_opacity * num(&a, "opacity").unwrap_or(1.0)).to_string())); stack.push(a); } continue }
                "path" => a.iter().rev().find(|(k, _)| k == "d").map(|(_, v)| v.clone()).unwrap_or_default(),
                "circle" | "ellipse" => {
                    let (cx, cy) = (g("cx"), g("cy"));
                    let (rx, ry) = if name == "circle" { (g("r"), g("r")) } else { (g("rx"), g("ry")) };
                    format!("M{} {}A{rx} {ry} 0 1 0 {} {}A{rx} {ry} 0 1 0 {} {}Z", cx - rx, cy, cx + rx, cy, cx - rx, cy)
                }
                "rect" => format!("M{} {}h{}v{}h{}Z", g("x"), g("y"), g("width"), g("height"), -g("width")),
                "line" => format!("M{} {}L{} {}", g("x1"), g("y1"), g("x2"), g("y2")),
                "polygon" | "polyline" => {
                    let pts = a.iter().rev().find(|(k, _)| k == "points").map(|(_, v)| v.clone()).unwrap_or_default();
                    format!("M{}{}", pts, if name == "polygon" { "Z" } else { "" })
                }
                _ => continue,
            };
            if d.trim().is_empty() { continue }
            let alpha = parent_opacity * num(&a, "opacity").unwrap_or(1.0);
            let get = |k: &str| a.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
            let default_fill = if name == "line" || name == "polyline" { None } else { Some(Color::rgb(0, 0, 0)) };
            let fill = get("fill").map_or(default_fill, |v| paint(v).flatten()).map(|c| c.alpha(alpha * num(&a, "fill-opacity").unwrap_or(1.0)));
            let stroke = get("stroke").and_then(|v| paint(v).flatten()).map(|c| (c.alpha(alpha * num(&a, "stroke-opacity").unwrap_or(1.0)), num(&a, "stroke-width").unwrap_or(1.0)));
            shapes.push((d, fill, stroke));
        }
        let view = view.filter(|v| v[2] > 0.0 && v[3] > 0.0)?;
        (!shapes.is_empty()).then_some(SvgOutfit { view, shapes })
    }

    /// On the head, a little over the top: as wide as Pip (w·1.05), its height from the picture's shape.
    fn draw(&self, c: &mut Canvas, w: f32, h: f32) -> Result<()> {
        let [vx, vy, vw, vh] = self.view;
        let ow = w * 1.05;
        let (k, oh) = (ow / vw, ow * vh / vw);
        c.with(Affine::translate(-ow / 2.0, -h / 2.0 - oh * 0.75).then(Affine::scale(k, k)).then(Affine::translate(-vx, -vy)), |c| {
            for (d, fill, stroke) in &self.shapes {
                let p = pebble_ui::svg::path(c.gfx, d)?;
                if let Some(f) = fill { c.fill(&p, *f); }
                if let Some((s, sw)) = stroke { c.stroke(&p, *s, *sw); }
            }
            Ok(())
        })
    }
}

fn luminance(c: Color) -> f32 {
    let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// Pip's eyes at rest: the theme's text colour, unless it is too close to the visor (shared/pip.ts restingEyes).
pub fn resting_eyes(text: Color, visor: Color) -> Color {
    let (a, b) = (luminance(text), luminance(visor));
    if (a.max(b) + 0.05) / (a.min(b) + 0.05) >= 3.0 { return text }
    if b < 0.4 { Color::rgb(0xf3, 0xf3, 0xf6) } else { Color::rgb(0x15, 0x15, 0x1c) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resting_eyes_stay_readable() {
        let dark = Color::rgb(0x15, 0x15, 0x1c);
        assert_eq!(resting_eyes(Color::rgb(0xf3, 0xf3, 0xf6), dark), Color::rgb(0xf3, 0xf3, 0xf6));
        assert_eq!(resting_eyes(Color::rgb(0x1d, 0x18, 0x30), dark), Color::rgb(0xf3, 0xf3, 0xf6)); // Mist's text on a dark visor
        assert_eq!(resting_eyes(Color::rgb(0xee, 0xee, 0xee), Color::rgb(0xff, 0xff, 0xff)), Color::rgb(0x15, 0x15, 0x1c));
    }

    #[test]
    fn outfits_follow_tasks_and_seasons() {
        assert_eq!(wearable(9, (6, 1)), Vec::<&str>::new());
        assert_eq!(wearable(25, (6, 1)), ["glasses", "cap"]);
        assert_eq!(wearable(0, (1, 1)), ["party"]); // the party crosses new year
        assert!(in_season("party", (12, 31)) && in_season("witch", (10, 24)) && !in_season("witch", (11, 1)));
        assert_eq!(outfit_for("auto", 0, (12, 5), &[]).as_deref(), Some("santa"));
        assert_eq!(outfit_for("auto", 500, (6, 1), &[]), None);
        assert_eq!(outfit_for("crown", 99, (6, 1), &[]), None);
        assert_eq!(outfit_for("crown", 100, (6, 1), &[]).as_deref(), Some("crown"));
        assert_eq!(outfit_for("bow", 0, (6, 1), &["bow".into()]).as_deref(), Some("bow"));
        assert_eq!(outfit_for("none", 0, (12, 5), &[]), None);
    }

    #[test]
    fn looks_pick_colours() {
        let tok = pebble_core::theme::built_in("graphite").unwrap().tokens;
        assert_eq!(colors("cream", "", "", &tok), (Color::rgb(0xf1, 0xe4, 0xcf), Color::rgb(0x1d, 0x16, 0x28)));
        assert_eq!(colors("custom", "#ff0000", "nope", &tok).0, Color::rgb(255, 0, 0));
        assert_eq!(colors("theme", "#ff0000", "", &tok).0, tok.color(&tok.pip_body));
    }

    #[test]
    fn reads_an_svg_outfit() {
        let o = SvgOutfit::parse(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 20"><g fill="#f00" opacity="0.5"><circle cx="5" cy="5" r="4"/><rect x="1" y="1" width="2" height="3" style="fill:none;stroke:#00f;stroke-width:2"/></g><path d="M0 0L4 4"/></svg>"##).unwrap();
        assert_eq!(o.view, [0.0, 0.0, 40.0, 20.0]);
        assert_eq!(o.shapes.len(), 3);
        assert_eq!(o.shapes[0].1, Some(Color::rgb(255, 0, 0).alpha(0.5)));
        assert_eq!(o.shapes[1].1, None);
        assert_eq!(o.shapes[1].2, Some((Color::rgb(0, 0, 255).alpha(0.5), 2.0)));
        assert_eq!(o.shapes[2].1, Some(Color::rgb(0, 0, 0)));
        assert!(SvgOutfit::parse("<svg width='10' height='10'></svg>").is_none());
    }

}
