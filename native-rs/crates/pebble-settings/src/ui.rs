// What the Settings window draws with: an immediate-mode layer like the island's (each control is drawn and
// remembered as a hit, so the mouse, Tab and screen readers reach it), laid out as Settings' rows: a label with a hint
// on the left, its control on the right, rows grouped in rounded cards.
use crate::Act;
use pebble_island::ui::Pal;
use pebble_ui::a11y::Role;
use pebble_ui::field::Field;
use pebble_ui::gfx::{Canvas, Font, Text};
use pebble_ui::layout::Frame;
use pebble_ui::Color;
use std::collections::{HashMap, HashSet};
use windows::core::Result;

/// What a click on a control does.
#[derive(Clone, Debug, PartialEq)]
pub enum On {
    Act(Act),
    Tab(crate::Tab),
    /// give a text field the keyboard
    Field(String),
    /// open or close a list of choices
    Select(String),
    /// record a shortcut for this setting (`toggleShortcut`…)
    Record(String),
    Slider(String),
    Color(String),
    /// something only the window keeps (a folded part, a choice in the problem form)
    Local(String),
    /// a search result: its section, then the row with this label
    Go(crate::Tab, String),
}

#[derive(Clone, Debug)]
pub struct Hit { pub frame: Frame, pub on: On, pub label: String, pub role: Role, pub toggled: Option<bool>, pub value: Option<String>, pub disabled: bool }

impl Hit {
    pub fn contains(&self, x: f32, y: f32) -> bool { let f = self.frame; x >= f.x && x <= f.x + f.w && y >= f.y && y <= f.y + f.h }
    /// stable while the control stays (keyboard focus and screen readers follow it across frames)
    pub fn id(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        // a settings change hashes by its path, not its new value: a switch's id stays the same when it flips, so
        // keyboard and Narrator focus stay on it
        match &self.on {
            On::Act(Act::Set(v)) => {
                let mut path = String::from("set:");
                let mut v = v;
                while let Some((k, inner)) = v.as_object().filter(|o| o.len() == 1).and_then(|o| o.iter().next()) { path.push_str(k); path.push('.'); v = inner; }
                format!("{path}{}", self.label).hash(&mut h);
            }
            on => format!("{on:?}{}", self.label).hash(&mut h),
        }
        h.finish() | 1
    }
}

/// A slider's range and what its value saves as.
pub struct SliderSpec { pub min: f32, pub max: f32, pub step: f32, pub commit: Box<dyn Fn(f32) -> Act> }

/// What the window keeps between frames.
#[derive(Default)]
pub struct State {
    pub fields: HashMap<String, Field>,
    /// what a field's text saves as, set each frame by whoever draws it (None: nothing to save)
    pub commits: HashMap<String, Box<dyn Fn(&str) -> Option<Act>>>,
    pub sliders: HashMap<String, SliderSpec>,
    /// a slider being dragged: (id, value)
    pub dragging: Option<(String, f32)>,
    pub colors: HashMap<String, (Color, Box<dyn Fn(String) -> Act>)>,
    /// the list of choices that is open: its id
    pub select: Option<String>,
    /// how far the open list is scrolled (None: just opened, the chosen one is put in view)
    pub list_scroll: Option<f32>,
    pub recording: Option<String>,
    /// the field with the keyboard
    pub editing: Option<String>,
    pub local: HashSet<String>,
    /// fields whose saved value changed while you weren't typing in them are refilled
    pub seen: HashMap<String, String>,
    /// how high each card was, from the top; again: one changed, so this frame drew it wrong
    pub cards: Vec<f32>,
    pub again: bool,
}

/// A list of choices drawn over everything else, under its control.
pub struct Overlay { pub at: Frame, pub options: Vec<(String, bool, On)> }

pub struct Ui<'a, 'b> {
    pub c: &'a mut Canvas<'b>,
    pub pal: &'a Pal,
    pub hits: &'a mut Vec<Hit>,
    pub st: &'a mut State,
    pub mouse: Option<(f32, f32)>,
    pub focus: Option<u64>,
    pub caret_on: bool,
    /// the content column, window coordinates
    pub x: f32,
    pub w: f32,
    /// where the next thing goes (scrolling is already in it)
    pub y: f32,
    pub overlay: Option<Overlay>,
    /// rows drawn this frame: (label, top, height) — search results scroll to them
    pub rows: Vec<(String, f32, f32)>,
    /// a row to light up (a search result just opened)
    pub found: Option<(String, f32)>,
    /// the top of the open card
    card: Option<f32>,
    /// how many cards were closed
    cards: usize,
    /// the card has a row already (rows after the first get a divider)
    card_rows: usize,
}

pub const PAD: f32 = 16.0;
const CAP: f32 = 5.0;
const CARD_R: f32 = 18.0;

impl<'a, 'b> Ui<'a, 'b> {
    pub fn new(c: &'a mut Canvas<'b>, pal: &'a Pal, hits: &'a mut Vec<Hit>, st: &'a mut State, x: f32, w: f32, y: f32) -> Self {
        Ui { c, pal, hits, st, mouse: None, focus: None, caret_on: true, x, w, y, overlay: None, rows: vec![], found: None, card: None, cards: 0, card_rows: 0 }
    }

    pub fn layout(&self, s: &str, font: &Font, max_w: f32) -> Result<Text> { self.c.gfx.text(s, font, max_w) }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) -> Result<()> {
        let p = self.c.gfx.rrect(x, y, w, h, r, r)?;
        self.c.fill(&p, color);
        Ok(())
    }
    pub fn text(&mut self, s: &str, font: &Font, x: f32, y: f32, max_w: f32, color: Color) -> Result<f32> {
        if s.is_empty() { return Ok(0.0) }
        let t = self.layout(s, font, max_w)?;
        self.c.text(&t, x, y, color);
        Ok(t.height)
    }
    /// A place you type or choose in: a little darker than its card, with its edge.
    fn inset(&mut self, f: Frame, r: f32, lit: bool) -> Result<()> {
        self.rect(f.x, f.y, f.w, f.h, r, self.pal.text.alpha(if lit { 0.12 } else { 0.07 }))?;
        self.pal.edge(self.c, f, r)
    }
    pub fn hovered(&self, f: Frame) -> bool { self.mouse.is_some_and(|(x, y)| x >= f.x && x <= f.x + f.w && y >= f.y && y <= f.y + f.h) }

    /// Registers a control; draws its focus ring when it has the keyboard.
    pub fn hit(&mut self, frame: Frame, on: On, label: &str, role: Role) -> Result<()> {
        let h = Hit { frame, on, label: label.into(), role, toggled: None, value: None, disabled: false };
        if self.focus == Some(h.id()) {
            let r = (frame.h / 2.0 + 2.0).min(10.0);
            let p = self.c.gfx.rrect(frame.x - 2.0, frame.y - 2.0, frame.w + 4.0, frame.h + 4.0, r, r)?;
            self.c.stroke(&p, self.pal.accent, 2.0);
        }
        self.hits.push(h);
        Ok(())
    }
    fn last(&mut self) -> &mut Hit { self.hits.last_mut().expect("a hit was just added") }

    // ---------- headings and cards ----------

    pub fn h1(&mut self, s: &str, muted: Option<&str>) -> Result<()> {
        let f = self.pal.font(1.45).semibold();
        let t = self.layout(s, &f, self.w)?;
        self.c.text(&t, self.x, self.y, self.pal.text);
        if let Some(m) = muted { self.text(&format!("· {m}"), &self.pal.font(1.0), self.x + t.width + 8.0, self.y + t.height - self.pal.size * 1.45, self.w, self.pal.muted)?; }
        self.rows.push((s.to_string(), self.y, t.height));
        self.y += t.height + 14.0;
        Ok(())
    }

    /// A heading and what it is about, beside it or (a longer one) on its own lines below.
    pub fn h2(&mut self, s: &str, muted: Option<&str>) -> Result<()> {
        self.y += 18.0;
        let f = self.pal.font(1.0).semibold();
        let t = self.layout(s, &f, self.w)?;
        self.c.text(&t, self.x + 4.0, self.y, self.pal.text);
        let mut below = None;
        if let Some(m) = muted {
            let s = format!("{}· {m}", if self.c.turned() { "\u{200f}" } else { "" });
            let mt = self.layout(&s, &self.pal.font(0.93), f32::INFINITY)?;
            if mt.width <= self.w - t.width - 12.0 { self.c.text(&mt, self.x + t.width + 10.0, self.y + 1.0, self.pal.muted) } else { below = Some(m) }
        }
        self.rows.push((s.to_string(), self.y, t.height));
        self.y += t.height + if below.is_some() { 2.0 } else { 8.0 };
        if let Some(m) = below { self.note(m)?; }
        Ok(())
    }

    pub fn note(&mut self, s: &str) -> Result<()> {
        self.y += self.text(s, &self.pal.font(0.9).wrapped(), self.x + 4.0, self.y, self.w - 8.0, self.pal.muted)? + 10.0;
        Ok(())
    }

    /// A rounded card: rows go in it until `end`.
    pub fn card(&mut self) -> Result<()> {
        // how high it is comes from the last frame (the window draws a second one when that changed)
        let f = Frame { x: self.x, y: self.y, w: self.w, h: self.st.cards.get(self.cards).copied().unwrap_or(0.0) };
        if f.h > 0.0 { self.pal.card(self.c, f, CARD_R, None)?; }
        self.card = Some(self.y);
        self.y += CAP;
        self.card_rows = 0;
        Ok(())
    }
    pub fn end(&mut self) -> Result<()> {
        if let Some(top) = self.card.take() {
            self.y += CAP;
            let h = self.y - top;
            if self.st.cards.len() <= self.cards { self.st.cards.resize(self.cards + 1, 0.0); }
            if (self.st.cards[self.cards] - h).abs() > 0.1 { self.st.cards[self.cards] = h; self.st.again = true; }
            self.cards += 1;
            self.y += 8.0;
        }
        Ok(())
    }

    /// A row: label (and a hint under it) on the left, a control of (cw, ch) on the right. Draws the row's background
    /// and returns where the control goes.
    pub fn row(&mut self, label: &str, hint: Option<&str>, warn: Option<&str>, cw: f32, ch: f32) -> Result<Frame> {
        let lw = (self.w - 2.0 * PAD - if cw > 0.0 { cw + PAD } else { 0.0 }).max(80.0);
        let lt = self.layout(label, &self.pal.font(1.0).wrapped(), lw)?;
        let ht = match hint { Some(h) if !h.is_empty() => Some(self.layout(h, &self.pal.font(0.86).wrapped(), lw)?), _ => None };
        let wt = match warn { Some(h) => Some(self.layout(h, &self.pal.font(0.86).wrapped(), lw)?), None => None };
        let text_h = lt.height + ht.as_ref().map_or(0.0, |t| t.height + 2.0) + wt.as_ref().map_or(0.0, |t| t.height + 2.0);
        let h = text_h.max(ch) + 2.0 * 10.0;
        self.row_line()?;
        let found = self.found.as_ref().is_some_and(|(l, _)| l == label);
        if found { let a = self.found.as_ref().map_or(0.0, |f| f.1); self.rect(self.x + 4.0, self.y + 2.0, self.w - 8.0, h - 4.0, 8.0, self.pal.accent.alpha(0.26 * a))?; }
        let mut ty = self.y + (h - text_h) / 2.0;
        self.c.text(&lt, self.x + PAD, ty, self.pal.text);
        ty += lt.height + 2.0;
        if let Some(t) = ht { self.c.text(&t, self.x + PAD, ty, self.pal.muted); ty += t.height + 2.0; }
        if let Some(t) = wt { self.c.text(&t, self.x + PAD, ty, self.pal.question); }
        self.rows.push((label.to_string(), self.y, h));
        let f = Frame { x: self.x + self.w - PAD - cw, y: self.y + (h - ch) / 2.0, w: cw, h: ch };
        self.y += h;
        Ok(f)
    }

    /// In the open card: a divider from the row before.
    fn row_line(&mut self) -> Result<()> {
        if self.card.is_some() {
            if self.card_rows > 0 { self.rect(self.x + PAD, self.y, self.w - 2.0 * PAD, 0.8, 0.0, self.pal.stroke)?; }
            self.card_rows += 1;
        }
        Ok(())
    }

    /// A block taller than a row (a list, a text area), in the card: its label on top. Returns the inner frame.
    pub fn col(&mut self, label: &str, hint: Option<&str>, inner_h: f32) -> Result<Frame> {
        let lw = self.w - 2.0 * PAD;
        let lt = self.layout(label, &self.pal.font(1.0).wrapped(), lw)?;
        let lh = if label.is_empty() { -8.0 } else { lt.height };
        let ht = match hint { Some(h) if !h.is_empty() => Some(self.layout(h, &self.pal.font(0.86).wrapped(), lw)?), _ => None };
        let head = lh + ht.as_ref().map_or(0.0, |t| t.height + 2.0);
        let h = 10.0 + head + 8.0 + inner_h + 12.0;
        self.row_line()?;
        if !label.is_empty() { self.c.text(&lt, self.x + PAD, self.y + 10.0, self.pal.text); }
        if let Some(t) = ht { self.c.text(&t, self.x + PAD, self.y + 12.0 + lh, self.pal.muted); }
        self.rows.push((label.to_string(), self.y, h));
        let f = Frame { x: self.x + PAD, y: self.y + 10.0 + head + 8.0, w: lw, h: inner_h };
        self.y += h;
        Ok(f)
    }

    // ---------- controls ----------

    pub fn switch(&mut self, f: Frame, on: bool, label: &str, act: Act, disabled: bool) -> Result<()> { self.switch_on(f, on, label, On::Act(act), disabled) }
    /// A switch whose click is any `On` (a choice the window keeps itself).
    pub fn switch_on(&mut self, f: Frame, on: bool, label: &str, click: On, disabled: bool) -> Result<()> {
        let (w, h) = (40.0, 22.0);
        let (x, y) = (f.x + f.w - w, f.y + (f.h - h) / 2.0);
        let a = if disabled { 0.4 } else { 1.0 };
        self.rect(x, y, w, h, h / 2.0, if on { self.pal.accent.alpha(a) } else { self.pal.text.alpha(0.2 * a) })?;
        self.pal.edge(self.c, Frame { x, y, w, h }, h / 2.0)?;
        // the knob is white, or the theme's own colour on its accent (black on yellow)
        let knob = if on { self.pal.on_accent } else { Color::rgb(255, 255, 255).mix(self.pal.bg, 0.08) };
        let (kx, ky) = (if on { x + w - h / 2.0 } else { x + h / 2.0 }, y + h / 2.0);
        self.c.circle(kx, ky + 1.0, 8.4, Color::rgb(0, 0, 0).alpha(0.22 * a));
        self.c.circle(kx, ky, 8.0, knob.alpha(a));
        let on_click = if disabled { On::Local(String::new()) } else { click };
        self.hit(Frame { x, y, w, h }, on_click, label, Role::Switch)?;
        let hit = self.last();
        hit.toggled = Some(on);
        hit.disabled = disabled;
        Ok(())
    }
    pub const SWITCH: (f32, f32) = (40.0, 22.0);

    /// A segmented choice: (label, chosen, act). Its size first with `seg_size`.
    pub fn seg_size(&self, items: &[(String, bool, Act)]) -> Result<(f32, f32)> {
        let font = self.pal.font(0.9);
        let w = items.iter().map(|(l, _, _)| self.layout(l, &font, 220.0).map(|t| t.width + 22.0)).sum::<Result<f32>>()? + 4.0;
        Ok((w, 28.0))
    }
    pub fn seg(&mut self, f: Frame, items: Vec<(String, bool, Act)>) -> Result<()> {
        let font = self.pal.font(0.9);
        self.pal.well(self.c, Frame { h: 28.0, ..f }, 10.0)?;
        let mut cx = f.x + 2.0;
        for (label, on, act) in items {
            let t = self.layout(&label, &font, 220.0)?;
            let b = Frame { x: cx, y: f.y + 2.0, w: t.width + 22.0, h: 24.0 };
            if on { self.rect(b.x, b.y, b.w, b.h, 8.0, self.pal.accent)?; self.pal.raise(self.c, b, 8.0)?; }
            else if self.hovered(b) { self.rect(b.x, b.y, b.w, b.h, 8.0, self.pal.s2)?; }
            self.c.text(&t, cx + 11.0, b.y + (24.0 - t.height) / 2.0, if on { self.pal.on_accent } else { self.pal.text });
            self.hit(b, On::Act(act), &label, Role::Button)?;
            self.last().toggled = Some(on);
            cx += b.w;
        }
        Ok(())
    }

    /// A button; returns its width. `primary`: the accent colour.
    pub fn button_size(&self, label: &str) -> Result<f32> { Ok(self.layout(label, &self.pal.font(0.93), 400.0)?.width + 28.0) }
    pub fn button(&mut self, x: f32, y: f32, label: &str, on: On, primary: bool, disabled: bool) -> Result<f32> {
        let t = self.layout(label, &self.pal.font(0.93), 400.0)?;
        let f = Frame { x, y, w: t.width + 28.0, h: 30.0 };
        let hover = self.hovered(f) && !disabled;
        let (bg, fg) = if primary { (self.pal.accent, self.pal.on_accent) } else { (if hover { self.pal.s3.mix(self.pal.text, 0.08) } else { self.pal.s3 }, self.pal.text) };
        let a = if disabled { 0.45 } else { 1.0 };
        self.rect(f.x, f.y, f.w, f.h, 10.0, bg.alpha(a))?;
        if disabled { } else if primary { self.pal.raise(self.c, f, 10.0)?; } else { self.pal.edge(self.c, f, 10.0)?; }
        self.c.text(&t, x + 14.0, y + (30.0 - t.height) / 2.0, fg.alpha(a));
        self.hit(f, if disabled { On::Local(String::new()) } else { on }, label, Role::Button)?;
        self.last().disabled = disabled;
        Ok(f.w)
    }

    /// A text button on its own line (Show the welcome tour again…).
    pub fn link(&mut self, label: &str, on: On) -> Result<()> {
        let t = self.layout(label, &self.pal.font(0.93), self.w)?;
        let f = Frame { x: self.x + 4.0, y: self.y + 4.0, w: t.width + 8.0, h: t.height + 6.0 };
        let c = if self.hovered(f) { self.pal.text } else { self.pal.accent_text };
        self.c.text(&t, f.x + 4.0, f.y + 3.0, c);
        self.hit(f, on, label, Role::Link)?;
        self.y += f.h + 8.0;
        Ok(())
    }

    /// A dropdown: shows `current`; a click opens `options` under it (drawn last, over everything).
    pub fn select(&mut self, f: Frame, id: &str, label: &str, current: &str, options: Vec<(String, bool, Act)>) -> Result<()> {
        let open = self.st.select.as_deref() == Some(id);
        let hover = self.hovered(f);
        self.inset(f, 10.0, hover || open)?;
        let t = self.layout(current, &self.pal.font(0.93), f.w - 34.0)?;
        let clip = self.c.gfx.rrect(f.x, f.y, f.w - 24.0, f.h, 0.0, 0.0)?;
        self.c.layer(&clip, 1.0, |c| c.text(&t, f.x + 12.0, f.y + (f.h - t.height) / 2.0, self.pal.text))?;
        let chev = pebble_ui::svg::path(self.c.gfx, "M0 0 L4 4 L8 0")?;
        self.c.with(pebble_ui::gfx::Affine::translate(f.x + f.w - 20.0, f.y + f.h / 2.0 - 2.0), |c| c.stroke_round(&chev, self.pal.muted, 1.5))?;
        self.hit(f, On::Select(id.into()), label, Role::ComboBox)?;
        self.last().value = Some(current.into());
        if open { self.overlay = Some(Overlay { at: f, options: options.into_iter().map(|(l, on, a)| (l, on, On::Act(a))).collect() }); }
        Ok(())
    }

    /// The open list of choices, over everything; `bottom`: the lowest it may reach (it opens upwards past that).
    pub fn draw_overlay(&mut self, bottom: f32) -> Result<()> {
        let Some(o) = self.overlay.take() else { return Ok(()) };
        let font = self.pal.font(0.93);
        let row = 30.0;
        let h = (o.options.len() as f32 * row + 8.0).min(360.0);
        let w = o.options.iter().map(|(l, _, _)| self.layout(l, &font, 500.0).map(|t| t.width + 36.0)).collect::<Result<Vec<_>>>()?.into_iter().fold(o.at.w, f32::max);
        let x = (o.at.x + o.at.w - w).max(self.x);
        let y = if o.at.y + o.at.h + 4.0 + h > bottom { (o.at.y - 4.0 - h).max(4.0) } else { o.at.y + o.at.h + 4.0 };
        let list = Frame { x, y, w, h };
        self.pal.lift(self.c, list, 12.0)?;
        self.rect(x, y, w, h, 12.0, self.pal.bg.mix(self.pal.text, 0.06))?;
        self.pal.edge(self.c, list, 12.0)?;
        // the chosen one in view when the list is long
        let chosen = o.options.iter().position(|(_, on, _)| *on).unwrap_or(0) as f32;
        let most = (o.options.len() as f32 * row - (h - 8.0)).max(0.0);
        let skip = self.st.list_scroll.unwrap_or((chosen + 1.0) * row - (h - 8.0)).clamp(0.0, most);
        self.st.list_scroll = Some(skip); // the wheel and the arrow keys scroll on from here
        let clip = self.c.gfx.rrect(x, y + 4.0, w, h - 8.0, 0.0, 0.0)?;
        let mut hits = vec![];
        self.c.layer(&clip, 1.0, |c| -> Result<()> {
            for (i, (label, on, act)) in o.options.iter().enumerate() {
                let r = Frame { x: x + 4.0, y: y + 4.0 + i as f32 * row - skip, w: w - 8.0, h: row };
                // only rows that show inside the box can be clicked or focused
                if r.y + r.h / 2.0 < y + 4.0 || r.y + r.h / 2.0 > y + h - 4.0 { continue }
                let hover = self.mouse.is_some_and(|(mx, my)| mx >= r.x && mx <= r.x + r.w && my >= r.y && my <= r.y + r.h);
                if hover || *on { let p = c.gfx.rrect(r.x, r.y, r.w, r.h, 8.0, 8.0)?; c.fill(&p, if hover { self.pal.s3 } else { self.pal.s2 }); }
                let t = c.gfx.text(label, &font, r.w - 24.0)?;
                c.text(&t, r.x + 10.0, r.y + (row - t.height) / 2.0, if *on { self.pal.accent_text } else { self.pal.text });
                hits.push(Hit { frame: r, on: act.clone(), label: label.clone(), role: Role::ListItem, toggled: Some(*on), value: None, disabled: false });
            }
            Ok(())
        })??;
        self.hits.extend(hits);
        Ok(())
    }

    /// A text field (one line). `value`: what is saved; `commit` turns the text into what saves it.
    pub fn field(&mut self, f: Frame, id: &str, label: &str, value: &str, placeholder: &str, commit: impl Fn(&str) -> Option<Act> + 'static) -> Result<()> {
        self.field_of(f, id, label, value, placeholder, false, 0.0, commit)
    }
    /// The search field, with its sign.
    pub fn search(&mut self, f: Frame, id: &str, label: &str, value: &str) -> Result<()> {
        self.field_of(f, id, label, value, label, false, 20.0, |_| None)?;
        pebble_island::icons::draw(self.c, "search", f.x + 10.0, f.y + (f.h - 13.0) / 2.0, 13.0, self.pal.muted)
    }
    pub fn area(&mut self, f: Frame, id: &str, label: &str, value: &str, commit: impl Fn(&str) -> Option<Act> + 'static) -> Result<()> {
        self.field_of(f, id, label, value, "", true, 0.0, commit)
    }
    /// lead: room before the words
    #[allow(clippy::too_many_arguments)]
    fn field_of(&mut self, f: Frame, id: &str, label: &str, value: &str, placeholder: &str, area: bool, lead: f32, commit: impl Fn(&str) -> Option<Act> + 'static) -> Result<()> {
        let font = self.pal.font(0.93);
        let editing = self.st.editing.as_deref() == Some(id);
        let r = if area { 12.0 } else { 10.0 };
        self.inset(f, r, false)?;
        if editing { self.pal.focus_ring(self.c, f, r)?; }
        let field = self.st.fields.entry(id.to_string()).or_insert_with(|| {
            let mut fl = if area { Field::area(font.clone(), placeholder, f.x, f.y, f.w, f.h) } else { Field::new(font.clone(), placeholder, f.x, f.y, f.w, f.h) };
            fl.edit = pebble_ui::edit::Edit::new(value);
            fl.edit.multiline = area; // a fresh Edit is one line: an area must stay multiline
            fl
        });
        // the saved value changed (or was refused): show it again unless you are typing
        if !editing && self.st.seen.get(id).is_none_or(|s| s != value) {
            let multiline = field.edit.multiline; // an area stays an area (a fresh Edit is one line, drawn centred)
            field.edit = pebble_ui::edit::Edit::new(value);
            field.edit.multiline = multiline;
        }
        self.st.seen.insert(id.to_string(), value.to_string());
        field.placeholder = placeholder.to_string();
        (field.x, field.y, field.w, field.h) = (self.c.on_screen(f.x + lead, f.w - lead), f.y, f.w - lead, f.h);
        field.focused = editing;
        field.bare = true; // it sits on Settings' own plate
        field.draw(self.c, self.pal.s2, self.pal.text, self.pal.muted, self.pal.accent, self.caret_on)?;
        self.st.commits.insert(id.to_string(), Box::new(commit));
        self.hit(f, On::Field(id.into()), label, if area { Role::MultilineTextInput } else { Role::TextInput })?;
        self.last().value = Some(value.into());
        Ok(())
    }

    /// The keys of a shortcut, each on its cap, or "Press keys..." while recording it.
    pub fn keys(&mut self, f: Frame, name: &str, label: &str, shown: &str) -> Result<()> {
        let rec = self.st.recording.as_deref() == Some(name);
        let font = self.pal.font(0.86).semibold();
        let caps: Vec<Text> = if rec { vec![] } else { shown.split('+').filter(|k| !k.is_empty()).map(|k| self.layout(k, &font, f.w)).collect::<Result<_>>()? };
        let width = |t: &Text| (t.width + 14.0).max(28.0);
        let all = caps.iter().map(width).sum::<f32>() + 4.0 * caps.len().saturating_sub(1) as f32;
        let s = if rec { crate::t("general.pressKeys") } else { shown.to_string() };
        if rec || caps.len() < 2 && shown == crate::t("general.none") || all > f.w {
            // no keys yet, or more than fit
            self.inset(f, 10.0, self.hovered(f))?;
            if rec { self.pal.focus_ring(self.c, f, 10.0)?; }
            let t = self.layout(&s, &self.pal.font(0.9), f.w - 16.0)?;
            self.c.text(&t, f.x + (f.w - t.width) / 2.0, f.y + (f.h - t.height) / 2.0, if rec { self.pal.accent_text } else { self.pal.text });
        } else {
            let over = self.hovered(f).then_some(self.pal.s2).or(Some(self.pal.s1));
            // the keys stay in their order in every language
            let turned = self.c.turned();
            let mut x = if turned { f.x } else { f.x + f.w - all };
            if turned { self.c.turn(f.x, f.w); }
            for t in &caps {
                let k = Frame { x, y: f.y + 1.0, w: width(t), h: 26.0 };
                // the cap's foot, a hard line below it
                self.rect(k.x, k.y + 1.5, k.w, k.h, 7.0, self.pal.stroke)?;
                self.rect(k.x, k.y, k.w, k.h, 7.0, self.pal.bg)?;
                self.pal.sheet(self.c, k, 7.0, over)?;
                self.c.text(t, k.x + (k.w - t.width) / 2.0, k.y + (k.h - t.height) / 2.0, self.pal.text);
                x += k.w + 4.0;
            }
            if turned { self.c.turn(f.x, f.w); }
        }
        self.hit(f, On::Record(name.into()), label, Role::Button)?;
        self.last().value = Some(s);
        Ok(())
    }

    /// A slider from min to max; it saves when you let go.
    pub fn slider(&mut self, f: Frame, id: &str, label: &str, value: f32, min: f32, max: f32, step: f32, commit: impl Fn(f32) -> Act + 'static) -> Result<()> {
        let v = match &self.st.dragging { Some((d, v)) if d == id => *v, _ => value };
        let k = ((v - min) / (max - min)).clamp(0.0, 1.0);
        let cy = f.y + f.h / 2.0;
        self.rect(f.x, cy - 2.0, f.w, 4.0, 2.0, self.pal.s3)?;
        self.pal.edge(self.c, Frame { x: f.x, y: cy - 2.0, w: f.w, h: 4.0 }, 2.0)?;
        self.rect(f.x, cy - 2.0, f.w * k, 4.0, 2.0, self.pal.accent)?;
        self.c.circle(f.x + f.w * k, cy + 1.0, 8.4, Color::rgb(0, 0, 0).alpha(0.22));
        self.c.circle(f.x + f.w * k, cy, 8.0, self.pal.text);
        self.st.sliders.insert(id.to_string(), SliderSpec { min, max, step, commit: Box::new(commit) });
        self.hit(f, On::Slider(id.into()), label, Role::Slider)?;
        self.last().value = Some(format!("{v}"));
        Ok(())
    }

    /// A colour swatch; a click opens Windows' colour picker.
    pub fn swatch(&mut self, f: Frame, id: &str, label: &str, color: Color, commit: impl Fn(String) -> Act + 'static) -> Result<()> {
        self.rect(f.x, f.y, f.w, f.h, 8.0, color)?;
        self.pal.edge(self.c, f, 8.0)?;
        self.st.colors.insert(id.to_string(), (color, Box::new(commit)));
        self.hit(f, On::Color(id.into()), label, Role::ColorWell)?;
        Ok(())
    }

    /// A row with a switch: the most common one.
    pub fn switch_row(&mut self, label: &str, hint: Option<&str>, on: bool, act: Act) -> Result<()> { self.switch_row_off(label, hint, on, act, false) }
    pub fn switch_row_off(&mut self, label: &str, hint: Option<&str>, on: bool, act: Act, disabled: bool) -> Result<()> {
        let f = self.row(label, hint, None, Self::SWITCH.0, Self::SWITCH.1)?;
        self.switch(f, on, label, act, disabled)
    }
    pub fn seg_row(&mut self, label: &str, hint: Option<&str>, items: Vec<(String, bool, Act)>) -> Result<()> {
        let (w, h) = self.seg_size(&items)?;
        let f = self.row(label, hint, None, w, h)?;
        self.seg(f, items)
    }
    pub fn select_row(&mut self, label: &str, hint: Option<&str>, id: &str, options: Vec<(String, bool, Act)>) -> Result<()> {
        let current = options.iter().find(|o| o.1).map_or(String::new(), |o| o.0.clone());
        let f = self.row(label, hint, None, 240.0, 30.0)?;
        self.select(f, id, label, &current, options)
    }
    /// A number field that saves `path` within min…max.
    pub fn number_row(&mut self, label: &str, hint: Option<&str>, path: &str, value: f64, min: f64, max: f64) -> Result<()> {
        let f = self.row(label, hint, None, 90.0, 30.0)?;
        self.number(f, path, label, value, min, max)
    }
    pub fn number(&mut self, f: Frame, path: &str, label: &str, value: f64, min: f64, max: f64) -> Result<()> {
        let p = path.to_string();
        self.field(f, path, label, &num(value), "", move |s| {
            let n: f64 = s.trim().parse().ok()?;
            Some(crate::set(&p, serde_json::json!(n.clamp(min, max).round() as i64)))
        })
    }
}

/// 30 → "30", 0.5 → "0.5"
pub fn num(v: f64) -> String { if v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{v}") } }

#[cfg(test)]
mod tests {
    #[test]
    fn numbers_show_without_a_point_when_whole() {
        assert_eq!(super::num(30.0), "30");
        assert_eq!(super::num(0.5), "0.5");
    }
}
