// The one material and the one motion every page and Settings use (tokens.css): a hairline round everything, light on its
// top edge, a short shadow; and `Glide`, which moves a value to its new place instead of letting it jump.
use crate::ui::Pal;
use pebble_ui::Color;
use pebble_ui::gfx::Canvas;
use pebble_ui::layout::Frame;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use windows::core::Result;

/// A press or a colour, a move, something large (seconds).
pub const QUICK: f32 = 0.15;
pub const FAST: f32 = 0.25;
pub const SLOW: f32 = 0.4;

/// The colours of the material, from the theme's own.
#[derive(Clone, Copy, Debug)]
pub struct Material { sheet: (Color, Color), edge: (Color, Color), shade: Color }

impl Material {
    pub fn new(bg: Color, text: Color, stroke: Color) -> Material {
        let white = Color::rgb(255, 255, 255);
        let light = bg.r + bg.g + bg.b > 1.5;
        if light {
            // on white glass the hairline is what shows; the shadow lifts
            return Material { sheet: (white.alpha(0.65), white.alpha(0.4)), edge: (stroke, stroke), shade: Color::rgb(0x1d, 0x18, 0x30).alpha(0.12) }
        }
        // a shadow on (nearly) black can't be seen: it isn't drawn
        let dark = bg.r.max(bg.g).max(bg.b) < 0.06;
        Material { sheet: (text.alpha(0.085), text.alpha(0.045)), edge: (text.alpha(0.2), stroke.alpha(0.7)), shade: Color::rgb(0, 0, 0).alpha(if dark { 0.0 } else { 0.4 }) }
    }
}

impl Pal {
    /// The hairline just inside a shape, lit on top.
    pub fn edge(&self, c: &Canvas, f: Frame, r: f32) -> Result<()> {
        let (top, rest) = self.glass.edge;
        self.rim(c, f, r, top, rest)
    }

    fn rim(&self, c: &Canvas, f: Frame, r: f32, top: Color, rest: Color) -> Result<()> {
        const W: f32 = 0.8;
        if f.w < 2.0 || f.h < 2.0 { return Ok(()) }
        let r = (r - W / 2.0).clamp(0.0, (f.h - W) / 2.0);
        let p = c.gfx.rrect(f.x + W / 2.0, f.y + W / 2.0, f.w - W, f.h - W, r, r)?;
        c.stroke_vertical(&p, f.y, top, f.y + r.max(4.0).min(f.h / 2.0), rest, W)
    }

    /// The short shadow under a card or a chosen thing.
    pub fn lift(&self, c: &Canvas, f: Frame, r: f32) -> Result<()> {
        let shade = self.glass.shade;
        if shade.a <= 0.0 { return Ok(()) }
        for (out, width, a) in [(0.6, 1.2, 0.7), (1.8, 2.4, 0.28)] {
            let p = c.gfx.rrect(f.x - out + 0.4, f.y - out + 1.0, f.w + 2.0 * out - 0.8, f.h + 2.0 * out - 0.6, r + out, r + out)?;
            c.stroke_vertical(&p, f.y + f.h * 0.45, shade.alpha(0.0), f.y + f.h, shade.alpha(a), width)?;
        }
        Ok(())
    }

    /// A pane of glass: lighter on top, with its edge. over: a colour behind it (under the mouse, chosen).
    pub fn sheet(&self, c: &Canvas, f: Frame, r: f32, over: Option<Color>) -> Result<()> {
        let p = c.gfx.rrect(f.x, f.y, f.w, f.h, r, r)?;
        if let Some(o) = over { c.fill(&p, o); }
        let (top, bottom) = self.glass.sheet;
        c.fill_vertical(&p, f.y, top, f.y + f.h, bottom)?;
        self.edge(c, f, r)
    }

    /// A card: the pane with its shadow.
    pub fn card(&self, c: &Canvas, f: Frame, r: f32, over: Option<Color>) -> Result<()> {
        self.lift(c, f, r)?;
        self.sheet(c, f, r, over)
    }

    /// The light on a filled button's top edge, and its shadow.
    pub fn raise(&self, c: &Canvas, f: Frame, r: f32) -> Result<()> {
        let white = Color::rgb(255, 255, 255);
        self.lift(c, f, r)?;
        self.rim(c, f, r, white.alpha(0.34), white.alpha(0.0))
    }

    /// A place things slide in (a track): pressed in, darker at its top.
    pub fn well(&self, c: &Canvas, f: Frame, r: f32) -> Result<()> {
        let p = c.gfx.rrect(f.x, f.y, f.w, f.h, r, r)?;
        c.fill(&p, self.s1);
        self.rim(c, f, r, Color { a: 0.26, ..self.glass.shade }.mix(self.stroke, 0.5), self.stroke.alpha(0.7))
    }

    /// The ring of a field you type in.
    pub fn focus_ring(&self, c: &Canvas, f: Frame, r: f32) -> Result<()> { pebble_ui::field::focus_ring(c, f, r, self.accent_text) }
}

struct Way { from: f32, to: f32, at: f32, seen: u64 }

/// What moved where: a control says where a thing belongs, and gets where it is on its way there. Something that was not
/// on screen a frame ago is there at once.
#[derive(Default)]
pub struct Glide { t: Cell<f32>, reduced: Cell<bool>, frame: Cell<u64>, until: Cell<f32>, ways: RefCell<HashMap<String, Way>> }

impl Glide {
    /// A new frame at t (seconds): what the last one did not draw is forgotten.
    pub fn begin(&self, t: f32, reduced: bool) {
        let last = self.frame.get();
        self.t.set(t);
        self.reduced.set(reduced);
        self.frame.set(last + 1);
        self.ways.borrow_mut().retain(|_, w| w.seen == last);
    }

    /// Where the thing `key` is on its way to v (`secs` long, fast at first).
    pub fn to(&self, key: &str, v: f32, secs: f32) -> f32 {
        let (t, frame) = (self.t.get(), self.frame.get());
        let mut ways = self.ways.borrow_mut();
        let Some(w) = ways.get_mut(key) else { ways.insert(key.into(), Way { from: v, to: v, at: -99.0, seen: frame }); return v };
        w.seen = frame;
        if self.reduced.get() { (w.from, w.to, w.at) = (v, v, -99.0); return v }
        let now = |w: &Way| w.from + (w.to - w.from) * crate::feel::ease_out((t - w.at) / secs);
        if (w.to - v).abs() > 0.001 { (w.from, w.to, w.at) = (now(w), v, t); }
        if t - w.at < secs { self.until.set(self.until.get().max(w.at + secs)); }
        now(w)
    }

    /// Something is still on its way.
    pub fn moving(&self, t: f32) -> bool { self.until.get() > t }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thing_glides_to_its_new_place_and_a_new_one_is_there_at_once() {
        let g = Glide::default();
        g.begin(1.0, false);
        assert_eq!(g.to("a", 10.0, 0.2), 10.0);
        assert!(!g.moving(1.0));
        g.begin(9.0, false); // nothing drew for a while: it is still the same thing
        assert_eq!(g.to("a", 20.0, 0.2), 10.0);
        assert!(g.moving(9.1));
        g.begin(9.1, false);
        assert!((10.1..20.0).contains(&g.to("a", 20.0, 0.2)));
        g.begin(9.3, false);
        assert_eq!(g.to("a", 20.0, 0.2), 20.0);
        assert!(!g.moving(9.3));
        g.begin(9.4, false); // off screen for a frame
        g.begin(9.5, false);
        assert_eq!(g.to("a", 0.0, 0.2), 0.0);
        g.begin(9.6, true); // less motion
        assert_eq!(g.to("a", 5.0, 0.2), 5.0);
    }
}
