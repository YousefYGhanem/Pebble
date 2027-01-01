// What the island's pages draw with: the theme's colours (tokens.css), and an immediate-mode layer that draws a
// control and remembers where it is (a hit) so a click, the Tab key or a screen reader can reach it next.
use crate::icons;
use crate::surface::{FAST, Glide};
use pebble_core::theme::Theme;
use pebble_state::Status;
use pebble_ui::a11y::Role;
use pebble_ui::gfx::{Canvas, Font, Text};
use pebble_ui::layout::Frame;
use pebble_ui::Color;
use windows::core::Result;

/// The theme's colours, with the derived layers of tokens.css (a theme may set its own).
#[derive(Clone, Debug)]
pub struct Pal {
    pub bg: Color, pub text: Color, pub muted: Color, pub accent: Color, pub on_accent: Color, pub accent_text: Color,
    pub s1: Color, pub s2: Color, pub s3: Color, pub stroke: Color,
    pub ready: Color, pub running: Color, pub done: Color, pub error: Color, pub question: Color,
    pub family: String,
    pub size: f32,
    /// what cards and controls are made of (surface.rs)
    pub glass: crate::surface::Material,
}

impl Pal {
    pub fn new(theme: &Theme) -> Pal {
        let t = &theme.tokens;
        let text = t.color(&t.text);
        let layer = |own: &Option<String>, k: f32| own.as_deref().map_or(text.alpha(k), |v| t.color(v));
        let accent = t.color(&t.accent);
        let (bg, stroke) = (t.color(&t.background), layer(&t.stroke, 0.12));
        Pal {
            glass: crate::surface::Material::new(bg, text, stroke),
            bg, text, muted: t.color(&t.muted), accent, on_accent: t.color(&t.on_accent),
            accent_text: t.accent_text.as_deref().map_or(accent.mix(text, 0.3), |v| t.color(v)),
            s1: layer(&t.surface1, 0.05), s2: layer(&t.surface2, 0.09), s3: layer(&t.surface3, 0.13), stroke,
            ready: t.color(&t.ready), running: t.color(&t.running), done: t.color(&t.done), error: t.color(&t.error), question: t.color(&t.question),
            family: theme.tokens.font_family(),
            size: if t.font_size > 0.0 { t.font_size } else { 14.0 },
        }
    }
    pub fn status(&self, s: Status) -> Color {
        match s { Status::Ready => self.ready, Status::Running => self.running, Status::Done => self.done, Status::Error => self.error, Status::Question => self.question }
    }
    /// The theme's font at em × its size.
    pub fn font(&self, em: f32) -> Font { Font::new(&self.family, self.size * em) }
    /// Big words and numbers.
    pub fn display(&self, em: f32) -> Font { Font::new("Segoe UI Variable Display", self.size * em).semibold() }
}

/// Which text field (the island keeps their contents between frames).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FieldId { Reply, Feedback, Own(usize), Note, Task, TaskTime, Minutes, Chat }

/// A slider the mouse can drag.
#[derive(Clone, Debug, PartialEq)]
pub enum SliderId { Volume, App(u32), Seek }

/// What a control does.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// the small island itself: opens it
    Open,
    Allow(String), Always(String), Deny(String),
    /// a question's option: (session, question, option)
    Pick(String, usize, usize),
    SendAnswers(String),
    Approve(String), KeepPlanning(String),
    /// open the island on this session (an answer that needs more room)
    OpenOn(String),
    Tab(String), History, Usage,
    SendReply(String),
    /// a suggested next step, by its index
    Suggest(String, usize),
    Jump(String), Hide(String),
    Field(FieldId),
    /// go to a page of the open island
    Page(crate::day::PageId),
    /// something for the app to do (Home, Music, Files, …)
    Do(crate::day::Do),
    Slider(SliderId),
    /// a choice that only changes what a page shows (its own state)
    View(crate::day::View),
}

/// A control drawn this frame: where it is (app px, window coordinates) and what it does.
#[derive(Clone, Debug)]
pub struct Hit { pub frame: Frame, pub action: Action, pub label: String, pub role: Role, pub toggled: Option<bool>, pub value: Option<String>, /** drawn as in a mirror (a slider fills from the right) */ pub turned: bool }

impl Hit {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let f = self.frame;
        x >= f.x && x <= f.x + f.w && y >= f.y && y <= f.y + f.h
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Style {
    #[default] Normal, Likely, Ghost, Tab, On,
    /// the yes to an agent's question, in its own colour, so the two answers never look the same: full when the tool
    /// only reads, soft when it can change things (you should read it first)
    Yes, SoftYes,
}

impl Style { pub fn yes(tool: &str) -> Style { if pebble_state::risky(tool) { Style::SoftYes } else { Style::Yes } } }

/// One frame's drawing context for a page.
pub struct Ui<'a, 'b> {
    pub c: &'a mut Canvas<'b>,
    pub pal: &'a Pal,
    pub hits: &'a mut Vec<Hit>,
    /// the mouse, in window app px
    pub mouse: Option<(f32, f32)>,
    pub focus: Option<&'a Action>,
    /// the control just pressed (for about 0.12 s): it shows a darker tint, as Electron's buttons give under the pointer
    pub pressed: Option<Frame>,
    /// what changes place moves there (surface.rs)
    pub glide: &'a Glide,
}

impl Hit {
    /// The same control on the other side of the middle of (x, w).
    fn turn(&mut self, x: f32, w: f32) { self.frame.x = 2.0 * x + w - self.frame.x - self.frame.w; self.turned = !self.turned; }
}

impl Ui<'_, '_> {
    /// `f` draws the box (x, w) as in a mirror: a page in a language written from right to left (`Canvas::turn`). The
    /// mouse and the controls go with it.
    pub fn turn<R>(&mut self, x: f32, w: f32, f: impl FnOnce(&mut Self) -> R) -> R {
        let (mouse, pressed, first) = (self.mouse, self.pressed, self.hits.len());
        self.mouse = mouse.map(|(mx, my)| (2.0 * x + w - mx, my));
        self.pressed = pressed.map(|p| Frame { x: 2.0 * x + w - p.x - p.w, ..p });
        self.c.turn(x, w);
        let r = f(self);
        self.c.turn(x, w);
        for h in self.hits.iter_mut().skip(first) { h.turn(x, w); }
        (self.mouse, self.pressed) = (mouse, pressed);
        r
    }

    /// `f` draws the box (x, w) from left to right on a turned page too: a player, a dial.
    pub fn upright<R>(&mut self, x: f32, w: f32, f: impl FnOnce(&mut Self) -> R) -> R { if self.c.turned() { self.turn(x, w, f) } else { f(self) } }

    pub fn layout(&self, s: &str, font: &Font, max_w: f32) -> Result<Text> { self.c.gfx.text(s, font, max_w) }

    /// Text with its top-left at (x, y), at most max_w wide; returns its height.
    pub fn text(&mut self, s: &str, font: &Font, x: f32, y: f32, max_w: f32, color: Color) -> Result<f32> {
        if s.is_empty() { return Ok(0.0) }
        let t = self.c.gfx.text(s, font, max_w)?;
        self.c.text(&t, x, y, color);
        Ok(t.height)
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) -> Result<()> {
        let p = self.c.gfx.rrect(x, y, w, h, r, r)?;
        self.c.fill(&p, color);
        Ok(())
    }

    /// A card, a little lighter under the mouse.
    pub fn card(&mut self, f: Frame, r: f32, hover: bool) -> Result<()> { self.pal.card(self.c, f, r, hover.then_some(self.pal.s1)) }

    /// One of two icons in the same place: they fade into each other when `on` changes.
    #[allow(clippy::too_many_arguments)]
    pub fn swap_icon(&mut self, key: &str, on: bool, (yes, no): (&str, &str), x: f32, y: f32, size: f32, color: Color) -> Result<()> {
        let k = self.glide.to(key, if on { 1.0 } else { 0.0 }, FAST);
        for (name, k) in [(yes, k), (no, 1.0 - k)] {
            if k > 0.01 { let s = size * (0.7 + 0.3 * k); icons::draw(self.c, name, x + (size - s) / 2.0, y + (size - s) / 2.0, s, color.alpha(k))?; }
        }
        Ok(())
    }

    /// A soft light round a shape, `spread` px out.
    pub fn glow(&mut self, f: Frame, r: f32, spread: f32, color: Color) -> Result<()> {
        const N: i32 = 10;
        for i in 1..=N {
            let d = spread * i as f32 / N as f32;
            self.rect(f.x - d, f.y - d, f.w + 2.0 * d, f.h + 2.0 * d, r + d, color.alpha(0.03 * (1.0 - 0.7 * i as f32 / N as f32)))?;
        }
        Ok(())
    }

    pub fn hovered(&self, f: Frame) -> bool { self.mouse.is_some_and(|(x, y)| x >= f.x && x <= f.x + f.w && y >= f.y && y <= f.y + f.h) }

    /// Registers a control (and draws its focus ring when it has the keyboard).
    pub fn hit(&mut self, frame: Frame, action: Action, label: &str, role: Role) -> Result<()> {
        if self.focus == Some(&action) {
            let p = self.c.gfx.rrect(frame.x - 2.0, frame.y - 2.0, frame.w + 4.0, frame.h + 4.0, (frame.h / 2.0 + 2.0).min(12.0), (frame.h / 2.0 + 2.0).min(12.0))?;
            self.c.stroke(&p, self.pal.accent, 2.0);
        }
        self.hits.push(Hit { frame, action, label: label.into(), role, toggled: None, value: None, turned: false });
        Ok(())
    }

    /// The last control registered is a toggle in this state.
    pub fn toggled(&mut self, on: bool) { if let Some(h) = self.hits.last_mut() { h.toggled = Some(on); } }

    /// A round button showing only an icon (label: its accessible name). size: its diameter.
    pub fn icon_button(&mut self, icon: &str, label: &str, x: f32, y: f32, size: f32, style: Style, action: Action) -> Result<f32> {
        let f = Frame { x, y, w: size, h: size };
        let hover = self.hovered(f);
        let (fill, fg) = match style {
            Style::Likely | Style::On => (Some(self.pal.accent), self.pal.on_accent),
            Style::Normal | Style::Yes | Style::SoftYes => (Some(if hover { self.pal.s3 } else { self.pal.s2 }), self.pal.text),
            Style::Ghost | Style::Tab => (hover.then_some(self.pal.s2), if hover { self.pal.text } else { self.pal.muted }),
        };
        if let Some(c) = fill {
            self.c.circle(x + size / 2.0, y + size / 2.0, size / 2.0, c);
            match style {
                Style::Likely | Style::On => self.pal.raise(self.c, f, size / 2.0)?,
                Style::Ghost | Style::Tab => {}
                _ => self.pal.edge(self.c, f, size / 2.0)?,
            }
        }
        if self.pressed == Some(f) { self.c.circle(x + size / 2.0, y + size / 2.0, size / 2.0, self.pal.text.alpha(0.14)); }
        let k = (size * 0.5).round();
        icons::draw(self.c, icon, x + (size - k) / 2.0, y + (size - k) / 2.0, k, fg)?;
        self.hit(f, action, label, Role::Button)?;
        Ok(size)
    }

    /// A segmented choice: (label, chosen, action) side by side in a pill. Returns its width.
    pub fn segmented(&mut self, x: f32, y: f32, items: &[(String, bool, Action)]) -> Result<f32> {
        let font = self.pal.font(0.86);
        let texts = items.iter().map(|(l, _, _)| self.layout(l, &font, 200.0)).collect::<Result<Vec<_>>>()?;
        let w: f32 = texts.iter().map(|t| t.width + 20.0).sum::<f32>() + 4.0;
        self.pal.well(self.c, Frame { x, y, w, h: 26.0 }, 13.0)?;
        if let Some(i) = items.iter().position(|i| i.1) {
            // the chosen one's plate slides
            let key = format!("seg {} {}", items.len(), items[0].0);
            let at = self.glide.to(&key, 2.0 + texts[..i].iter().map(|t| t.width + 20.0).sum::<f32>(), FAST);
            let wide = self.glide.to(&format!("{key} w"), texts[i].width + 20.0, FAST);
            self.pal.card(self.c, Frame { x: x + at, y: y + 2.0, w: wide, h: 22.0 }, 11.0, Some(self.pal.s2))?;
        }
        let mut cx = x + 2.0;
        for ((label, on, action), t) in items.iter().zip(texts) {
            let f = Frame { x: cx, y: y + 2.0, w: t.width + 20.0, h: 22.0 };
            self.c.text(&t, cx + 10.0, y + (26.0 - t.height) / 2.0, if *on || self.hovered(f) { self.pal.text } else { self.pal.muted });
            self.hit(f, action.clone(), label, Role::Button)?;
            self.toggled(*on);
            cx += f.w;
        }
        Ok(w)
    }

    /// A slider: value 0–1 along w; dragging it sends `action` (the island turns the mouse into a value).
    pub fn slider(&mut self, x: f32, y: f32, w: f32, value: f32, label: &str, shown: &str, color: Color, action: Action) -> Result<()> {
        self.slider_line(x, y, w, value, label, shown, (color, self.pal.s3), action, false)
    }

    /// A slider whose line is a still wave (the song's position while it plays, MusicPage.svelte `.wavy`).
    pub fn slider_line(&mut self, x: f32, y: f32, w: f32, value: f32, label: &str, shown: &str, (color, track): (Color, Color), action: Action, wavy: bool) -> Result<()> {
        let v = value.clamp(0.0, 1.0);
        let cy = y + 12.0;
        if wavy { self.line(x, cy, w, track, true)?; self.line(x, cy, w * v, color, true)?; } else {
            self.rect(x, cy - 2.0, w, 4.0, 2.0, track)?;
            self.pal.edge(self.c, Frame { x, y: cy - 2.0, w, h: 4.0 }, 2.0)?;
            self.rect(x, cy - 2.0, w * v, 4.0, 2.0, color)?;
        }
        self.c.circle(x + w * v, cy, 6.0, self.pal.text);
        self.hit(Frame { x: x - 4.0, y, w: w + 8.0, h: 24.0 }, action, label, Role::Slider)?;
        if let Some(h) = self.hits.last_mut() { h.value = Some(shown.into()); }
        Ok(())
    }

    /// A progress line from (x, cy), w long: flat and 4 px thick, or a still wave (18 px long, 5 px high) in step from x.
    pub fn line(&mut self, x: f32, cy: f32, w: f32, color: Color, wavy: bool) -> Result<()> {
        if w < 0.5 { return Ok(()) }
        if !wavy { return self.rect(x, cy - 2.0, w, 4.0, 2.0, color) }
        let mut b = self.c.gfx.path()?;
        b.move_to(x, cy);
        let (mut sx, mut up) = (x, true);
        while sx < x + w - 0.01 {
            // half a wave: a quadratic with its control 5 px off the line; the last one cut at the end (its first part)
            let k = ((x + w - sx) / 9.0).min(1.0);
            let c = cy + if up { -5.0 } else { 5.0 };
            let (cx1, cy1) = (sx + 4.5 * k, cy + (c - cy) * k);
            let (ex, ey) = (sx + 9.0 * k, (1.0 - k) * (1.0 - k) * cy + 2.0 * (1.0 - k) * k * c + k * k * cy);
            b.quad_to(cx1, cy1, ex, ey);
            sx += 9.0;
            up = !up;
        }
        let p = b.finish()?;
        self.c.stroke_round(&p, color, 2.4)
    }

    /// The box of a checkbox (18 px): its tick draws itself.
    pub fn tick_box(&mut self, x: f32, y: f32, on: bool, hover: bool, key: &str) -> Result<()> {
        let k = self.glide.to(key, if on { 1.0 } else { 0.0 }, FAST);
        if k < 1.0 { let p = self.c.gfx.rrect(x + 0.6, y + 0.6, 16.8, 16.8, 5.4, 5.4)?; self.c.stroke(&p, self.pal.text.alpha(if hover { 0.7 } else { 0.42 } * (1.0 - k)), 1.2); }
        if k <= 0.0 { return Ok(()) }
        self.rect(x, y, 18.0, 18.0, 6.0, self.pal.accent.alpha((k * 2.0).min(1.0)))?;
        self.c.push_clip(x, y, 3.0 + 12.0 * k, 18.0);
        let drawn = icons::draw(self.c, "check", x + 3.0, y + 3.0, 12.0, self.pal.on_accent);
        self.c.pop_clip(); // before an error leaves
        drawn
    }

    /// A checkbox with its label to the right. Returns its width.
    pub fn checkbox(&mut self, x: f32, y: f32, on: bool, label: &str, action: Action) -> Result<f32> {
        let t = self.layout(label, &self.pal.font(0.9), 240.0)?;
        let f = Frame { x, y, w: 26.0 + t.width, h: 22.0 };
        self.tick_box(x + 1.0, y + 2.0, on, self.hovered(f), &format!("tick {label}"))?;
        self.c.text(&t, x + 26.0, y + (22.0 - t.height) / 2.0, self.pal.text);
        self.hit(f, action, label, Role::CheckBox)?;
        self.toggled(on);
        Ok(f.w)
    }

    /// A pill button with an optional icon; w: a fixed width (0 = fit the label). Returns its width.
    pub fn button(&mut self, label: &str, icon: Option<&str>, x: f32, y: f32, w: f32, style: Style, action: Action) -> Result<f32> {
        let font = if matches!(style, Style::Likely | Style::Yes | Style::SoftYes) { self.pal.font(0.93).semibold() } else { self.pal.font(0.93) };
        let (pad, h) = if style == Style::Ghost || style == Style::Tab || style == Style::On { (8.0, 24.0) } else { (14.0, 30.0) };
        let iw = if icon.is_some() { 18.0 } else { 0.0 };
        let t = self.layout(label, &font, if w > 0.0 { w - 2.0 * pad - iw } else { 260.0 })?;
        let bw = if w > 0.0 { w } else { t.width + 2.0 * pad + iw };
        let f = Frame { x, y, w: bw, h };
        let hover = self.hovered(f);
        let (fill, fg) = match style {
            Style::Likely => (Some(if hover { self.pal.accent.mix(Color::rgb(255, 255, 255), 0.12) } else { self.pal.accent }), self.pal.on_accent),
            Style::Normal => (Some(if hover { self.pal.s3.mix(self.pal.text, 0.1) } else { self.pal.s3 }), self.pal.text),
            Style::On => (Some(self.pal.s2), self.pal.text),
            Style::Yes => (Some(self.pal.question), self.pal.bg),
            Style::SoftYes => (Some(self.pal.question.alpha(if hover { 0.36 } else { 0.24 })), self.pal.text.mix(self.pal.question, 0.55)),
            Style::Ghost | Style::Tab => (hover.then_some(self.pal.s2), if hover { self.pal.text } else { self.pal.muted }),
        };
        if style == Style::On { self.pal.card(self.c, f, h / 2.0, Some(self.pal.s1))?; }
        else if let Some(fill) = fill {
            self.rect(x, y, bw, h, h / 2.0, fill)?;
            match style { Style::Likely | Style::Yes => self.pal.raise(self.c, f, h / 2.0)?, Style::Normal | Style::SoftYes => self.pal.edge(self.c, f, h / 2.0)?, _ => {} }
        }
        if self.pressed == Some(f) { self.rect(x, y, bw, h, h / 2.0, self.pal.text.alpha(0.14))?; }
        let tx = x + (bw - t.width - iw) / 2.0;
        if let Some(name) = icon { icons::draw(self.c, name, tx, y + (h - 13.0) / 2.0, 13.0, fg)?; }
        self.c.text(&t, tx + iw, y + (h - t.height) / 2.0, fg);
        self.hit(f, action, label, if style == Style::Tab || style == Style::On { Role::Tab } else { Role::Button })?;
        Ok(bw)
    }
}

/// An agent's status as a shape as well as a colour (WCAG 1.4.1): ready ○, working ●, done ✓, stopped !, needs you ?
pub fn status_mark(c: &mut Canvas, status: Status, x: f32, y: f32, size: f32, pal: &Pal) -> Result<()> {
    let k = size / 10.0;
    let (cx, cy) = (x + 5.0 * k, y + 5.0 * k);
    let color = pal.status(status);
    c.upright(x, size, |c| match status {
        Status::Ready => { let p = c.gfx.path().and_then(|mut p| { p.arc(cx, cy, 3.6 * k, 3.6 * k, 0.0, std::f32::consts::TAU); p.close(); p.finish() })?; c.stroke(&p, color, 1.6 * k); Ok(()) }
        Status::Running => { c.circle(cx, cy, 4.5 * k, color); Ok(()) }
        _ => {
            c.circle(cx, cy, 5.0 * k, color);
            let d = match status { Status::Done => "M2.8 5.2 L4.4 6.8 L7.3 3.6", Status::Error => "M5 2.4 V5.6 M5 7.4 V7.5", _ => "M3.6 3.9 Q3.7 2.5 5 2.5 Q6.4 2.5 6.4 3.7 Q6.4 4.6 5 5.1 V5.8 M5 7.5 V7.6" };
            let p = pebble_ui::svg::path(c.gfx, d)?;
            c.with(pebble_ui::gfx::Affine::translate(x, y).then(pebble_ui::gfx::Affine::scale(k, k)), |c| c.stroke_round(&p, pal.bg, 1.5))
        }
    })
}
