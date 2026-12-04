// The island as it stands in M0: resting (Pip, blinking now and then) or open, on the island's springs, drawn in a
// window that never resizes (app/shared/island.ts). Modes, sessions and pages arrive in M1.
use crate::pip::{self, Mood, PipLook};
use crate::shape::{self, Box};
use pebble_core::settings::Settings;
use pebble_core::theme::Theme;
use pebble_ui::a11y::{Item, Role};
use pebble_ui::gfx::{Canvas, Font};
use pebble_ui::layout::Frame;
use pebble_ui::spring::{Rect, RectSpring, content_opacity};
use pebble_ui::Color;
use windows::core::Result;

/// Room around the biggest island: the split pill, the shadow and jelly overshoot.
const MARGIN: f32 = 72.0;
pub const WINDOW_HEIGHT: f32 = 480.0;
pub fn window_width(s: &Settings) -> f32 { (s.island.open_width.max(s.island.ask_width).max(s.island.width)) as f32 + 2.0 * MARGIN }

pub const A11Y_ROOT: u64 = 1;
pub const A11Y_ISLAND: u64 = 2;
const A11Y_PIP: u64 = 3;
const A11Y_TITLE: u64 = 4;

pub struct Island {
    pub settings: Settings,
    pub theme: Theme,
    pub open: bool,
    rect: RectSpring,
    /// seconds (the app's clock) of the last blink, and whether it was a wink
    pub blink_at: f32,
    pub wink: bool,
}

impl Island {
    pub fn new(settings: Settings, theme: Theme) -> Island {
        let mut i = Island { settings, theme, open: false, rect: RectSpring::new(Rect { w: 0.0, h: 0.0, r: 0.0 }), blink_at: -10.0, wink: false };
        i.rect.snap(i.size());
        i
    }

    fn size(&self) -> Rect {
        let s = &self.settings.island;
        if self.open { Rect { w: s.open_width as f32, h: 160.0, r: 30.0 } }
        else { Rect { w: s.resting_width as f32, h: s.resting_height as f32, r: s.resting_height as f32 / 2.0 } }
    }

    pub fn toggle(&mut self) { self.open = !self.open; self.rect.set_target(self.size()); }

    pub fn step(&mut self, dt: f32) { self.rect.step(dt, self.settings.motion.speed as f32) }

    /// Something still moves (frames are drawn only then).
    pub fn animating(&self, now: f32) -> bool { !self.rect.settled() || now - self.blink_at < 0.16 }

    /// The island's box in window px (app px at the window's top left).
    pub fn bounds(&self, window_w: f32) -> Box {
        let v = self.rect.value();
        let top = if self.settings.island.style == "floating" { self.settings.island.offset_top as f32 } else { 0.0 };
        Box { x: window_w / 2.0 - v.w / 2.0, y: top, w: v.w, h: v.h, r: v.r }
    }

    /// What the island shows, for screen readers: the island itself is a button that opens and closes it.
    pub fn a11y(&self, window_w: f32) -> Item {
        let b = self.bounds(window_w);
        let frame = Frame { x: b.x, y: b.y, w: b.w, h: b.h };
        let mut island = Item::button(A11Y_ISLAND, &pebble_core::t("m.tray.open", &[]), frame);
        let pip = Item::new(A11Y_PIP, Role::Image, &self.settings.pip.name, frame);
        island.children = if self.open { vec![pip, Item::new(A11Y_TITLE, Role::Heading, &pebble_core::t("i.page.agents", &[]), frame)] } else { vec![pip] };
        Item::new(A11Y_ROOT, Role::Window, "Pebble Native", Frame { x: 0.0, y: 0.0, w: window_w, h: WINDOW_HEIGHT }).with(vec![island])
    }

    pub fn render(&self, c: &mut Canvas, window_w: f32, now: f32) -> Result<()> {
        let tok = &self.theme.tokens;
        let b = self.bounds(window_w);
        let notch = self.settings.island.style == "notch";
        shape::draw(c, b, &shape::Look {
            notch, fill: tok.color(&tok.background), alpha: 1.0 - self.settings.island.see_through as f32 / 100.0,
            shadow: !notch, edge: Some(Color::rgb(255, 255, 255)),
        })?;

        let pip_size = (b.h * 0.62).clamp(10.0, 24.0).min(if self.open { 22.0 } else { 24.0 });
        let (px, py) = if self.open { (b.x + b.w - 34.0, b.y + 26.0) } else { (window_w / 2.0, b.y + b.h / 2.0) };
        let bt = (now - self.blink_at) / 0.14;
        let blink = (0.0..1.0).contains(&bt);
        let (body, visor) = (tok.color(&tok.pip_body), tok.color(&tok.pip_visor));
        let path = shape::path(c.gfx, b, notch)?;
        c.layer(&path, 1.0, |c| -> Result<()> {
            pip::draw(c, &PipLook {
                x: px, y: py, size: pip_size, mood: Mood::Idle, color: resting_eyes(tok.color(&tok.text), visor), body, visor,
                open: if blink && !self.wink { (1.0 - 2.0 * bt).abs() } else { 1.0 }, wink: blink && self.wink, t: now,
                ..Default::default()
            })?;
            let a = content_opacity(self.rect.progress(), 0.7) * if self.open { 1.0 } else { 0.0 };
            if a > 0.0 {
                let family = tok.font_family();
                let text = tok.color(&tok.text).alpha(a);
                c.line(&pebble_core::t("i.page.agents", &[]), &Font::new(&family, 15.0).semibold(), b.x + 24.0, b.y + 32.0, text)?;
                c.line("Pebble Native (experimental) · the island's pages come in milestone 1", &Font::new(&family, 13.0), b.x + 24.0, b.y + 60.0, tok.color(&tok.muted).alpha(a))?;
            }
            Ok(())
        })?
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
    fn the_window_fits_the_biggest_island() {
        assert_eq!(window_width(&Settings::default()), 680.0 + 144.0);
    }
}
