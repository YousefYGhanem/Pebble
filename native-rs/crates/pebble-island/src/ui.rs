// What the island's pages draw with: the theme's colours (tokens.css), and an immediate-mode layer that draws a
// control and remembers where it is (a hit) so a click, the Tab key or a screen reader can reach it next.
use crate::icons;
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
}

impl Pal {
    pub fn new(theme: &Theme) -> Pal {
        let t = &theme.tokens;
        let text = t.color(&t.text);
        let layer = |own: &Option<String>, k: f32| own.as_deref().map_or(text.alpha(k), |v| t.color(v));
        let accent = t.color(&t.accent);
        Pal {
            bg: t.color(&t.background), text, muted: t.color(&t.muted), accent, on_accent: t.color(&t.on_accent),
            accent_text: t.accent_text.as_deref().map_or(accent.mix(text, 0.3), |v| t.color(v)),
            s1: layer(&t.surface1, 0.05), s2: layer(&t.surface2, 0.09), s3: layer(&t.surface3, 0.13), stroke: layer(&t.stroke, 0.12),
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
}

/// Which text field (the island keeps their contents between frames).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FieldId { Reply, Feedback, Own(usize) }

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
}

/// A control drawn this frame: where it is (app px, window coordinates) and what it does.
#[derive(Clone, Debug)]
pub struct Hit { pub frame: Frame, pub action: Action, pub label: String, pub role: Role }

impl Hit {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let f = self.frame;
        x >= f.x && x <= f.x + f.w && y >= f.y && y <= f.y + f.h
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Style { #[default] Normal, Likely, Ghost, Tab, On }

/// One frame's drawing context for a page.
pub struct Ui<'a, 'b> {
    pub c: &'a mut Canvas<'b>,
    pub pal: &'a Pal,
    pub hits: &'a mut Vec<Hit>,
    /// the mouse, in window app px
    pub mouse: Option<(f32, f32)>,
    pub focus: Option<&'a Action>,
}

impl Ui<'_, '_> {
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

    fn hovered(&self, f: Frame) -> bool { self.mouse.is_some_and(|(x, y)| x >= f.x && x <= f.x + f.w && y >= f.y && y <= f.y + f.h) }

    /// Registers a control (and draws its focus ring when it has the keyboard).
    pub fn hit(&mut self, frame: Frame, action: Action, label: &str, role: Role) -> Result<()> {
        if self.focus == Some(&action) {
            let p = self.c.gfx.rrect(frame.x - 2.0, frame.y - 2.0, frame.w + 4.0, frame.h + 4.0, (frame.h / 2.0 + 2.0).min(12.0), (frame.h / 2.0 + 2.0).min(12.0))?;
            self.c.stroke(&p, self.pal.accent, 2.0);
        }
        self.hits.push(Hit { frame, action, label: label.into(), role });
        Ok(())
    }

    /// A pill button with an optional icon; w: a fixed width (0 = fit the label). Returns its width.
    pub fn button(&mut self, label: &str, icon: Option<&str>, x: f32, y: f32, w: f32, style: Style, action: Action) -> Result<f32> {
        let font = if style == Style::Likely { self.pal.font(0.93).semibold() } else { self.pal.font(0.93) };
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
            Style::Ghost | Style::Tab => (hover.then_some(self.pal.s2), if hover { self.pal.text } else { self.pal.muted }),
        };
        if let Some(fill) = fill { self.rect(x, y, bw, h, h / 2.0, fill)?; }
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
    match status {
        Status::Ready => { let p = c.gfx.path().and_then(|mut p| { p.arc(cx, cy, 3.6 * k, 3.6 * k, 0.0, std::f32::consts::TAU); p.close(); p.finish() })?; c.stroke(&p, color, 1.6 * k); }
        Status::Running => c.circle(cx, cy, 4.5 * k, color),
        _ => {
            c.circle(cx, cy, 5.0 * k, color);
            let d = match status { Status::Done => "M2.8 5.2 L4.4 6.8 L7.3 3.6", Status::Error => "M5 2.4 V5.6 M5 7.4 V7.5", _ => "M3.6 3.9 Q3.7 2.5 5 2.5 Q6.4 2.5 6.4 3.7 Q6.4 4.6 5 5.1 V5.8 M5 7.5 V7.6" };
            let p = pebble_ui::svg::path(c.gfx, d)?;
            c.with(pebble_ui::gfx::Affine::translate(x, y).then(pebble_ui::gfx::Affine::scale(k, k)), |c| c.stroke_round(&p, pal.bg, 1.5))?;
        }
    }
    Ok(())
}
