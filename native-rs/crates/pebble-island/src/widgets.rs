// Connectors' widgets (WidgetCard.svelte, WidgetsPage.svelte) and the PC's readings the island shows: cards on Home and
// the Widgets page, a chip beside Pip, a live activity on the one-line island, accessory batteries, the game strip.
// The app turns pebble-connectors' and pebble-win's state into these; the island only draws them.
use crate::day::{Do, PageId};
use crate::icons;
use crate::ui::{Action, Ui};
use pebble_core::t;
use pebble_ui::a11y::Role;
use pebble_ui::gfx::Canvas;
use pebble_ui::layout::Frame;
use pebble_ui::Color;
use windows::core::Result;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind { #[default] Card, Chip, Activity }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone { #[default] Info, Ok, Warn, Error }

/// What you can do with a card's row; sure: a second press confirms it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Button { pub id: String, pub label: String, pub sure: bool }

/// One thing on a card (a pull request, a server).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub id: String,
    pub text: String,
    pub sub: String,
    pub tone: Tone,
    /// a click opens it in the browser
    pub link: bool,
    pub buttons: Vec<Button>,
    /// the button being carried out
    pub busy: Option<String>,
    /// why the last one did not work
    pub note: Option<String>,
}

/// What the cards' motion needs: seconds since the page came, the island's clock, and the button that asks "Sure?".
pub struct Motion<'a> { pub age: f32, pub t: f32, pub reduced: bool, pub sure: Option<&'a (Do, f32)>, pub left: &'a Left,
    /// where the turning rings go, and from where to where down the page they show (it scrolls)
    pub spins: &'a std::cell::RefCell<Vec<Spin>>, pub seen: (f32, f32) }

/// A ring that turns on a button while it works: its middle, its colour and the ring's under it.
#[derive(Clone, Copy, Debug)]
pub struct Spin { pub x: f32, pub y: f32, pub color: Color, pub rest: Color }
const SPIN_R: f32 = 5.5;

/// Where the ring's coloured quarter begins at t: eighteen steps a turn, as in Electron.
pub(crate) fn spin_at(t: f32) -> f32 { (t / 0.9 * 18.0).floor() % 18.0 / 18.0 * std::f32::consts::TAU }

/// A ring right onto the pixels, without Direct2D (see `Surface::tint`): the page under it is not drawn again.
pub(crate) fn spin_onto(s: &mut pebble_ui::Surface, scale: f32, spin: Spin, t: f32) {
    let (width, from) = (s.width as usize, spin_at(t));
    let px = |v: f32| ((v - SPIN_R - 1.5) * scale).max(0.0) as usize..=((v + SPIN_R + 1.5) * scale).max(0.0) as usize;
    for (color, quarter) in [(spin.rest, false), (spin.color, true)] {
        s.tint(color, px(spin.y).flat_map(|y| px(spin.x).map(move |x| (x, y))).filter(|p| p.0 < width).map(|(x, y)| {
            let (dx, dy) = ((x as f32 + 0.5) / scale - spin.x, (y as f32 + 0.5) / scale - spin.y);
            // how far into the quarter, in px along the ring from its nearer end
            let a = (dy.atan2(dx) - from).rem_euclid(std::f32::consts::TAU);
            let along = if quarter { (a.min(std::f32::consts::FRAC_PI_2 - a) * SPIN_R * scale + 0.5).clamp(0.0, 1.0) } else { 1.0 };
            (y * width + x, ((1.0 - (dx.hypot(dy) - SPIN_R).abs()) * scale + 0.5).clamp(0.0, 1.0) * along * color.a)
        }));
    }
}

/// The same ring with Direct2D.
pub(crate) fn spin(c: &Canvas, s: Spin, t: f32) -> Result<()> {
    let ring = |from: f32, part: f32| c.gfx.path().and_then(|mut p| { p.arc(s.x, s.y, SPIN_R, SPIN_R, from, from + std::f32::consts::TAU * part); p.finish() });
    c.stroke(&ring(0.0, 0.9999)?, s.rest, 2.0);
    c.stroke(&ring(spin_at(t), 0.25)?, s.color, 2.0);
    Ok(())
}

/// What just changed on the cards: rows that left them (they fold away) and buttons that worked (they show a tick).
#[derive(Clone, Debug, Default)]
pub struct Left { rows: Vec<Leaving>, did: Vec<(String, f32)> }

/// A row that left its card; at: since when (infinity until the next frame).
#[derive(Clone, Debug)]
struct Leaving { card: String, index: usize, row: Row, at: f32 }

/// How long a tick shows, how long it shows on a row before the row leaves, and how long that takes.
const DID: f32 = 1.1;
const WAIT: f32 = 0.55;
const FOLD: f32 = 0.32;

impl Left {
    /// The cards changed from `old` to `new`.
    pub fn changed(&mut self, old: &[Widget], new: &[Widget]) {
        for was in old {
            let card = was.chip_key();
            let Some(now) = new.iter().find(|w| w.connector == was.connector && w.id == was.id) else { continue };
            for (index, row) in was.rows.iter().enumerate() {
                match now.rows.iter().find(|r| r.id == row.id) {
                    None => self.rows.push(Leaving { card: card.clone(), index, row: row.clone(), at: f32::INFINITY }),
                    Some(r) => if let (Some(b), None, None) = (&row.busy, &r.busy, &r.note) { self.did.push((format!("{card}/{}/{b}", r.id), f32::INFINITY)); }
                }
            }
            self.rows.retain(|l| l.card != card || now.rows.iter().all(|r| r.id != l.row.id)); // it came back
        }
    }
    /// A frame at t: new ones begin, finished ones go.
    pub fn step(&mut self, t: f32) {
        for at in self.rows.iter_mut().map(|l| &mut l.at).chain(self.did.iter_mut().map(|d| &mut d.1)) { *at = at.min(t); }
        self.rows.retain(|l| t - l.at < l.wait() + FOLD);
        self.did.retain(|d| t - d.1 < DID);
    }
    pub fn moving(&self) -> bool { !self.rows.is_empty() || !self.did.is_empty() }
    fn on<'a>(&'a self, card: &'a str) -> impl Iterator<Item = &'a Leaving> { self.rows.iter().filter(move |l| l.card == card) }
}

impl Leaving {
    fn wait(&self) -> f32 { if self.row.busy.is_some() { WAIT } else { 0.0 } }
    /// How high and how clear it still is: it fades first, then its place closes.
    fn shape(&self, t: f32) -> (f32, f32) {
        let k = 1.0 - crate::feel::ease_out((t - self.at - self.wait()) / FOLD);
        ((k / 0.6).min(1.0), (1.0 - (1.0 - k) / 0.4).max(0.0))
    }
}

/// What a connector shows (shared/connectors.ts Widget).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Widget {
    pub connector: String,
    pub id: String,
    pub kind: Kind,
    pub title: Option<String>,
    pub text: String,
    /// a line icon's name ("agents"), or an emoji drawn as text
    pub icon: Option<String>,
    pub tone: Tone,
    /// a card's rows with buttons: such a card is as wide as the page
    pub rows: Vec<Row>,
    /// a card's extra lines
    pub lines: Vec<String>,
    /// 0–100, a progress line under an activity
    pub progress: Option<f32>,
    /// an activity counts the time since then (a call)
    pub since: Option<i64>,
    pub link: Option<String>,
    /// what happens at a time (a calendar's events): Home's day line shows them
    pub events: Vec<(String, i64)>,
}

impl Widget {
    /// The resting chip's setting for it: `widget:github/reviews`.
    pub fn chip_key(&self) -> String { format!("widget:{}/{}", self.connector, self.id) }
}

/// A connector that is on but needs something (a key, a city) or failed.
#[derive(Clone, Debug, PartialEq)]
pub struct Trouble { pub name: String, pub problem: String }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accessory { #[default] Device, Mouse, Keyboard, Headset, Controller }

impl Accessory {
    pub fn icon(self) -> &'static str {
        match self { Accessory::Mouse => "mouse", Accessory::Keyboard => "keyboard", Accessory::Headset => "headset", Accessory::Controller => "gamepad", Accessory::Device => "battery" }
    }
    pub fn key(self) -> &'static str {
        match self { Accessory::Mouse => "mouse", Accessory::Keyboard => "keyboard", Accessory::Headset => "headset", Accessory::Controller => "controller", Accessory::Device => "device" }
    }
}

/// A wireless accessory's battery.
#[derive(Clone, Debug, PartialEq)]
pub struct Battery { pub name: String, pub kind: Accessory, pub level: u8, pub charging: bool }

/// At or under this an accessory's battery is low (shared/extras BATTERY_LOW).
pub const BATTERY_LOW: u8 = 20;

/// The PC's readings for the game strip; a reading the PC doesn't give is None and is left out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sensors { pub gpu: Option<u8>, pub gpu_temp: Option<u8>, pub cpu_temp: Option<u8> }

pub(crate) fn tone_color(ui: &Ui, tone: Tone) -> Option<Color> {
    match tone { Tone::Ok => Some(ui.pal.done), Tone::Warn => Some(ui.pal.question), Tone::Error => Some(ui.pal.error), Tone::Info => None }
}

/// An emoji ("⚽") is drawn as text, a name ("agents") as a line icon. Returns the width taken.
pub(crate) fn icon(ui: &mut Ui, name: Option<&str>, x: f32, y: f32, size: f32, color: Color) -> Result<f32> {
    let Some(name) = name.filter(|n| !n.is_empty()) else { return Ok(0.0) };
    if name.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
        icons::draw(ui.c, name, x, y, size, color)?;
        return Ok(size + 6.0)
    }
    let tl = ui.layout(name, &ui.pal.font(size / ui.pal.size), 40.0)?;
    ui.c.text(&tl, x, y + (size - tl.height) / 2.0, color);
    Ok(tl.width + 6.0)
}

/// How wide an icon is drawn (an emoji may be wider than its size).
fn icon_width(ui: &Ui, name: &str, size: f32) -> Result<f32> {
    Ok(if name.chars().all(|c| c.is_ascii_lowercase() || c == '-') { size } else { ui.layout(name, &ui.pal.font(size / ui.pal.size), 40.0)?.width })
}

/// A card: title, value, a few lines; a click opens its link (no link: it can't be clicked).
pub fn card(ui: &mut Ui, w: &Widget, x: f32, y: f32, cw: f32, ch: f32) -> Result<()> {
    let f = Frame { x, y, w: cw, h: ch };
    let hover = w.link.is_some() && ui.hovered(f);
    ui.card(f, 18.0, hover)?;
    head(ui, w, x, y, cw, ch)
}

/// A card's words: title, value, a few lines.
fn head(ui: &mut Ui, w: &Widget, x: f32, y: f32, cw: f32, ch: f32) -> Result<()> {
    let pal = ui.pal;
    let f = Frame { x, y, w: cw, h: ch };
    let title = w.title.clone().unwrap_or_else(|| w.connector.clone());
    let go = if w.link.is_some() { 18.0 } else { 0.0 };
    // its icon on a small tile in the colour of its state
    let mut ix = 0.0;
    if let Some(name) = w.icon.as_deref().filter(|n| !n.is_empty()) {
        let tone = tone_color(ui, w.tone);
        let tile = Frame { x: x + 12.0, y: y + 11.0, w: 24.0, h: 24.0 };
        ui.rect(tile.x, tile.y, 24.0, 24.0, 8.0, tone.unwrap_or(pal.text).alpha(0.15))?;
        pal.edge(ui.c, tile, 8.0)?;
        let wide = icon_width(ui, name, 13.0)?;
        icon(ui, Some(name), tile.x + (24.0 - wide) / 2.0, tile.y + 5.5, 13.0, tone.unwrap_or(pal.muted).mix(pal.text, 0.22))?;
        ix = 32.0;
    }
    let tt = ui.layout(&title, &pal.font(0.85), cw - 24.0 - ix - go)?;
    ui.c.text(&tt, x + 12.0 + ix, y + 23.0 - tt.height / 2.0, pal.muted);
    if w.link.is_some() { icons::draw(ui.c, "jump", x + cw - 23.0, y + 17.5, 11.0, pal.muted.alpha(0.7))?; }
    let mut ly = y + if ix > 0.0 { 40.0 } else { 34.0 };
    ly += ui.text(&w.text, &pal.font(1.06).semibold(), x + 12.0, ly, cw - 24.0, pal.text)? + 1.0;
    for l in &w.lines {
        if ly + 16.0 > y + ch - 6.0 { break }
        ly += ui.text(l, &pal.font(0.84), x + 12.0, ly, cw - 24.0, pal.muted)? + 1.0;
    }
    if w.link.is_some() {
        let label = format!("{title}: {} · {}", w.text, t("i.common.open", &[]));
        ui.hit(f, Action::Do(Do::WidgetOpen(w.connector.clone(), w.id.clone())), &label, Role::Button)?;
    }
    Ok(())
}

const HEAD_W: f32 = 150.0;

/// A card with rows: what it is on the left, its rows with their buttons beside it. Returns its height.
fn rows_card(ui: &mut Ui, w: &Widget, m: &Motion, x: f32, y: f32, cw: f32) -> Result<f32> {
    let pal = ui.pal;
    let rx = x + 12.0 + HEAD_W + 14.0;
    let small = pal.font(0.84);
    // the rows that just left are still folding away in their old places
    let card = w.chip_key();
    let mut list: Vec<(&Row, f32, f32, bool)> = w.rows.iter().map(|r| (r, 1.0, 1.0, false)).collect();
    for l in m.left.on(&card) { let (high, clear) = l.shape(m.t); list.insert(l.index.min(list.len()), (&l.row, high, clear, true)); }
    // the words under each row first: they say how high it is
    let mut rows = vec![];
    for (r, high, clear, gone) in list {
        let mut bw = 0.0;
        for b in &r.buttons { bw += button_width(ui, b)? + 8.0; }
        let room = x + cw - 12.0 - bw - (rx + 16.0);
        let text = ui.layout(&r.text, &pal.font(1.0), room)?;
        let (sub, color) = match &r.note { Some(n) => (n, pal.error), None => (&r.sub, pal.muted) };
        let sub = (!sub.is_empty()).then(|| ui.layout(sub, &if r.note.is_some() { small.clone().lines(2) } else { small.clone() }, room)).transpose()?;
        let words = text.height + sub.as_ref().map_or(0.0, |s| s.height);
        rows.push((r, room, text, sub, color, words, (words + 6.0).max(36.0), high, clear, gone));
    }
    let h = (rows.iter().map(|r| (r.6 + 2.0) * r.7).sum::<f32>() - 2.0 + 20.0).max(84.0);
    ui.card(Frame { x, y, w: cw, h }, 18.0, false)?;
    head(ui, w, x, y, HEAD_W + 24.0, 84.0)?;

    let mut ry = y + 10.0;
    for (i, (r, room, text, sub, sub_color, words, rh, high, clear, gone)) in rows.iter().enumerate() {
        let k = crate::feel::ease_out((m.age - i as f32 * 0.03) / 0.24);
        let top = ry + 5.0 * (1.0 - k);
        let place = (rh + 2.0) * high;
        let first_hit = ui.hits.len();
        let draw = |ui: &mut Ui| -> Result<()> {
            let color = tone_color(ui, r.tone).unwrap_or(pal.running);
            let mid = top + rh / 2.0;
            // the line under the rows above, as long as there are any
            let above = rows[..i].iter().map(|r| r.8).fold(0.0, f32::max);
            if above > 0.0 { ui.rect(rx - 2.0, top - 1.4, x + cw - 12.0 - rx + 2.0, 0.8, 0.0, pal.stroke.alpha(above))?; }
            ui.c.circle(rx + 3.5, mid, 6.5, color.alpha(0.18));
            ui.c.circle(rx + 3.5, mid, 3.5, color);
            let f = Frame { x: rx + 12.0, y: top, w: room + 8.0, h: *rh };
            let ty = mid - words / 2.0;
            ui.c.text(text, rx + 16.0, ty, if r.link && ui.hovered(f) { pal.accent_text } else { pal.text });
            if let Some(s) = sub { ui.c.text(s, rx + 16.0, ty + text.height, *sub_color); }
            if r.link {
                let label = format!("{}{} · {}", r.text, r.note.as_ref().or(Some(&r.sub)).filter(|s| !s.is_empty()).map_or(String::new(), |s| format!(", {s}")), t("i.common.open", &[]));
                ui.hit(f, Action::Do(Do::RowOpen(w.connector.clone(), w.id.clone(), r.id.clone())), &label, Role::Button)?;
            }
            let mut bx = x + cw - 12.0;
            for b in r.buttons.iter().rev() {
                let bw = button_width(ui, b)?;
                bx -= bw;
                row_button(ui, w, r, b, m, Frame { x: bx, y: mid - 14.0, w: bw, h: 28.0 }, *gone)?;
                bx -= 8.0;
            }
            Ok(())
        };
        let shown = k * clear;
        if shown < 1.0 || *high < 1.0 {
            if shown > 0.0 || !gone { // (one that just came is there for a press and a screen reader already)
                let whole = ui.c.gfx.rrect(rx - 8.0, top - 6.0, x + cw - rx + 8.0, (place + 10.0).max(0.0), 0.0, 0.0)?;
                let Ui { c, pal, hits, mouse, focus, pressed, glide } = ui;
                c.layer(&whole, shown, |c| draw(&mut Ui { c, pal, hits, mouse: *mouse, focus: *focus, pressed: *pressed, glide }))??;
            }
        } else { draw(ui)?; }
        if *gone { ui.hits.truncate(first_hit); } // it is gone: nothing to press
        ry += place;
    }
    Ok(h)
}

fn button_label(b: &Button) -> String {
    match b.id.as_str() { "approve" | "merge" | "rerun" | "stop" => t(&format!("i.act.{}", b.id), &[]), _ => b.label.clone() }
}

/// Wide enough for its name and for "Sure?": it never changes width.
fn button_width(ui: &Ui, b: &Button) -> Result<f32> {
    let font = ui.pal.font(0.86).semibold();
    Ok((ui.layout(&button_label(b), &font, 160.0)?.width.max(ui.layout(&t("i.act.sure", &[]), &font, 160.0)?.width) + 42.0).max(84.0))
}

/// What cannot be taken back asks for a second press: the button says "Sure?" while its fill runs out.
fn row_button(ui: &mut Ui, w: &Widget, r: &Row, b: &Button, m: &Motion, f: Frame, gone: bool) -> Result<()> {
    let pal = ui.pal;
    let color = match b.id.as_str() { "approve" | "merge" => pal.done, "stop" => pal.error, _ => pal.text };
    let act = Do::WidgetAct { connector: w.connector.clone(), id: w.id.clone(), row: r.id.clone(), button: b.id.clone(), sure: b.sure };
    let asked = m.sure.filter(|(d, _)| *d == act).map(|(_, at)| if m.reduced { 1.0 } else { (1.0 - (m.t - at) / crate::day::SURE).clamp(0.0, 1.0) });
    let r2 = f.h / 2.0;
    if let Some(left) = asked {
        ui.rect(f.x, f.y, f.w, f.h, r2, color.alpha(0.14))?;
        ui.c.push_clip(f.x, f.y, f.w * left, f.h);
        let filled = ui.rect(f.x, f.y, f.w, f.h, r2, color.alpha(0.34));
        ui.c.pop_clip(); // before an error leaves
        filled?;
    } else { ui.rect(f.x, f.y, f.w, f.h, r2, if r.busy.is_none() && !gone && ui.hovered(f) { pal.s3 } else { pal.s2 })?; }
    pal.edge(ui.c, f, r2)?;
    if ui.pressed == Some(f) { ui.rect(f.x, f.y, f.w, f.h, r2, pal.text.alpha(0.14))?; }
    // its name, a spinner while it works, a tick when it did: all three in the same place, so it never changes size
    let key = format!("{}/{}/{}", w.chip_key(), r.id, b.id);
    let mine = r.busy.as_ref() == Some(&b.id);
    let did = (gone && mine) || m.left.did.iter().any(|d| d.0 == key);
    let busy = ui.glide.to(&format!("busy {key}"), if mine && !gone { 1.0 } else { 0.0 }, 0.2);
    let ok = ui.glide.to(&format!("did {key}"), if did { 1.0 } else { 0.0 }, 0.2);
    let (cx, cy) = (f.x + f.w / 2.0, f.y + r2);
    if busy > 0.01 {
        // (one that is half scrolled away is not drawn: it goes on top of the finished page, past the list's edge)
        if cy - 7.0 > m.seen.0 && cy + 7.0 < m.seen.1 { m.spins.borrow_mut().push(Spin { x: ui.c.on_screen(cx, 0.0), y: cy, color: color.alpha(busy), rest: pal.s3.alpha(busy) }); }
    }
    if ok > 0.01 { let s = 14.0 * (0.6 + 0.4 * ok); icons::draw(ui.c, "check", cx - s / 2.0, cy - s / 2.0, s, pal.done.alpha(ok))?; }
    let (label, font) = if asked.is_some() { (t("i.act.sure", &[]), pal.font(0.86).semibold()) } else { (button_label(b), pal.font(0.86)) };
    // (from the spinner straight to the tick, its name does not come back in between)
    let clear = (1.0 - ui.glide.to(&format!("name {key}"), if mine || did { 1.0 } else { 0.0 }, 0.2)) * if r.busy.is_some() && !mine { 0.5 } else { 1.0 };
    if clear > 0.01 {
        let tl = ui.layout(&label, &font, f.w)?;
        let tx = f.x + (f.w - tl.width - 18.0) / 2.0;
        let icon = match b.id.as_str() { "approve" => "check", "merge" => "merge", "rerun" => "history", "stop" => "stop", _ => "play" };
        icons::draw(ui.c, icon, tx, cy - 6.0, 12.0, color.alpha(clear))?;
        ui.c.text(&tl, tx + 18.0, cy - tl.height / 2.0, pal.text.alpha(clear));
    }
    // while one of this row's buttons works, the others wait
    if r.busy.is_none() && !did { ui.hit(f, Action::Do(act), &format!("{label} {}: {}", if asked.is_some() { button_label(b) } else { String::new() }, r.text).replace(" :", ":"), Role::Button)?; }
    Ok(())
}

/// Cards in rows of `per_row`, `ch` high; one with buttons takes the whole width. Returns the height used.
pub fn cards(ui: &mut Ui, list: &[&Widget], m: &Motion, x: f32, y: f32, w: f32, per_row: usize, ch: f32) -> Result<f32> {
    if list.is_empty() { return Ok(0.0) }
    let cw = (w - 8.0 * (per_row as f32 - 1.0)) / per_row as f32;
    let (mut col, mut cy) = (0, y);
    for wd in list {
        let wide = !wd.rows.is_empty() || m.left.on(&wd.chip_key()).next().is_some();
        if col == per_row || (col > 0 && wide) { (col, cy) = (0, cy + ch + 8.0); }
        if !wide { card(ui, wd, x + col as f32 * (cw + 8.0), cy, cw, ch)?; col += 1; } else { cy += rows_card(ui, wd, m, x, cy, w)? + 8.0; }
    }
    Ok(cy - y + if col > 0 { ch } else { -8.0 })
}

/// The Widgets page: every card, then the connectors in trouble with "Fix in Settings".
pub fn page(ui: &mut Ui, widgets: &[Widget], trouble: &[Trouble], m: &Motion, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    let list: Vec<&Widget> = widgets.iter().filter(|w| w.kind != Kind::Chip).collect();
    let mut cy = y;
    if list.is_empty() && trouble.is_empty() {
        icons::draw(ui.c, "grid", x + w / 2.0 - 14.0, cy + 18.0, 28.0, pal.muted)?;
        let th = ui.layout(&t("i.widgets.none", &[]), &pal.font(0.95).lines(4), w * 0.8)?;
        ui.c.text(&th, x + (w - th.width) / 2.0, cy + 58.0, pal.muted);
        cy += 58.0 + th.height + 12.0;
        let label = t("i.chat.openSettings", &[]);
        let bw = ui.layout(&label, &pal.font(0.93).semibold(), 200.0)?.width + 30.0;
        ui.button(&label, None, x + (w - bw) / 2.0, cy, bw, crate::ui::Style::Normal, Action::Do(Do::Settings("connectors")))?;
        return Ok(cy + 40.0 - y)
    }
    if !list.is_empty() { cy += cards(ui, &list, m, x, cy, w, 3, 84.0)? + 10.0; }
    for tr in trouble {
        let label = t("i.widgets.fix", &[]);
        let bw = ui.layout(&label, &pal.font(0.93).semibold(), 200.0)?.width + 30.0;
        let h = ui.text(&format!("{}: {}", tr.name, tr.problem), &pal.font(0.86).lines(2), x, cy + 6.0, w - bw - 12.0, pal.question)?;
        ui.button(&label, None, x + w - bw, cy, bw, crate::ui::Style::Normal, Action::Do(Do::Settings("connectors")))?;
        cy += h.max(30.0) + 8.0;
    }
    Ok(cy - y)
}

/// The one-line island while an activity lasts: icon, "title · text", a clock since it began, a progress line.
/// A click opens its link, else the Widgets page.
pub fn activity(ui: &mut Ui, a: &Widget, now: i64, x: f32, y: f32, w: f32, h: f32) -> Result<()> {
    let pal = ui.pal;
    let mid = y + h / 2.0;
    let ix = icon(ui, Some(a.icon.as_deref().unwrap_or("grid")), x + 16.0, mid - 7.0, 14.0, tone_color(ui, a.tone).unwrap_or(pal.accent))?;
    let count = a.since.map(|s| crate::words::clock(now - s));
    let ct = count.as_ref().map(|c| ui.layout(c, &pal.font(0.9), 100.0)).transpose()?;
    let prog_w = if a.progress.is_some() { 48.0 } else { 0.0 };
    let right = 56.0 + ct.as_ref().map_or(0.0, |c| c.width + 10.0) + prog_w;
    let text = match &a.title { Some(tl) => format!("{tl} · {}", a.text), None => a.text.clone() };
    let tl = ui.layout(&text, &pal.font(1.0).semibold(), w - (16.0 + ix) - right)?;
    ui.c.text(&tl, x + 16.0 + ix, mid - tl.height / 2.0, pal.text);
    let mut rx = x + w - 56.0;
    if let Some(p) = a.progress {
        rx -= 40.0;
        ui.rect(rx, mid - 2.0, 40.0, 4.0, 2.0, pal.s3)?;
        ui.rect(rx, mid - 2.0, 40.0 * (p / 100.0).clamp(0.0, 1.0), 4.0, 2.0, pal.accent)?;
        rx -= 8.0;
    }
    if let Some(ct) = ct { ui.c.text(&ct, rx - ct.width, mid - ct.height / 2.0, pal.muted); }
    let to = match &a.link { Some(_) => Action::Do(Do::WidgetOpen(a.connector.clone(), a.id.clone())), None => Action::Page(PageId::Widgets) };
    ui.hit(Frame { x, y, w: w - 56.0, h }, to, &text, Role::Button)?;
    Ok(())
}

/// One item of the game strip, or None when the PC doesn't give that reading (or nothing plays, no agent works).
pub fn strip_item(item: &str, now: i64, cpu: u8, ram: u8, s: Sensors, agent: Option<&str>, song: Option<&str>) -> Option<String> {
    let (cpu_w, ram_w, gpu_w) = (t("i.home.cpuChip", &[]), t("i.home.ramChip", &[]), t("i.strip.gpu", &[]));
    match item {
        "time" => Some(pebble_core::time::clock_time(now)),
        "cpu" => Some(format!("{cpu_w} {cpu}%")),
        "cpuTemp" => s.cpu_temp.map(|v| format!("{cpu_w} {v}°")),
        "ram" => Some(format!("{ram_w} {ram}%")),
        "gpu" => s.gpu.map(|v| format!("{gpu_w} {v}%")),
        "gpuTemp" => s.gpu_temp.map(|v| format!("{gpu_w} {v}°")),
        "agent" => agent.map(str::to_string),
        "music" => song.map(|m| format!("♪ {m}")),
        _ => None,
    }
}

/// The game strip's width: grows with what it shows (App.svelte: 50 + 66 per item, more for an agent or the song; max 640).
pub fn strip_width(items: &[String], long: bool) -> f32 { (50.0 + 66.0 * (items.len() as f32 + if long { 1.5 } else { 0.0 })).min(640.0) }

/// Draws the strip's items centred, 14 px apart, left of Pip (24 px high). Clicks are not caught: they go to the game.
pub fn strip(ui: &mut Ui, items: &[String], x: f32, y: f32, w: f32, h: f32) -> Result<()> {
    let pal = ui.pal;
    let font = pal.font(0.78).semibold();
    let laid: Vec<_> = items.iter().map(|s| ui.layout(s, &font, 180.0)).collect::<Result<_>>()?;
    let total: f32 = laid.iter().map(|l| l.width).sum::<f32>() + 14.0 * (laid.len().max(1) as f32 - 1.0);
    let room = w - 16.0 - 46.0;
    let mut lx = x + 16.0 + ((room - total) / 2.0).max(0.0);
    for l in &laid {
        ui.c.text(l, lx, y + (h - l.height) / 2.0, pal.muted);
        lx += l.width + 14.0;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_the_pc_does_not_give_is_left_out() {
        let s = Sensors { gpu: Some(40), gpu_temp: None, cpu_temp: None };
        assert_eq!(strip_item("gpu", 0, 10, 20, s, None, None).as_deref(), Some("GPU 40%"));
        assert_eq!(strip_item("gpuTemp", 0, 10, 20, s, None, None), None);
        assert_eq!(strip_item("cpuTemp", 0, 10, 20, s, None, None), None);
        assert_eq!(strip_item("music", 0, 10, 20, s, None, Some("Song")).as_deref(), Some("♪ Song"));
        assert_eq!(strip_item("agent", 0, 10, 20, s, None, None), None);
    }

    #[test]
    fn the_ring_looks_the_same_with_and_without_direct2d() {
        let gfx = pebble_ui::Gfx::new().unwrap();
        let ring = Spin { x: 16.0, y: 16.0, color: Color::rgb(255, 0, 0), rest: Color::rgb(0, 0, 255) };
        let sums = [false, true].map(|onto| {
            let mut s = pebble_ui::Surface::new(&gfx, 64, 64).unwrap();
            s.draw(&gfx, 2.0, |c| if onto { Ok(()) } else { spin(c, ring, 0.3) }).unwrap();
            if onto { spin_onto(&mut s, 2.0, ring, 0.3); }
            let mut px = vec![];
            s.keep(64, &mut px);
            px.as_chunks::<4>().0.iter().fold([0u32; 2], |n, p| [n[0] + p[0] as u32, n[1] + p[2] as u32])
        });
        for i in 0..2 { let (a, b) = (sums[0][i] as f32, sums[1][i] as f32); assert!(a > 0.0 && (a / b - 1.0).abs() < 0.08, "{sums:?}"); }
    }

    #[test]
    fn a_row_that_leaves_shows_its_tick_and_then_folds() {
        let row = |id: &str, busy: bool| Row { id: id.into(), busy: busy.then(|| "merge".into()), ..Row::default() };
        let card = |rows| vec![Widget { connector: "github".into(), id: "card".into(), rows, ..Widget::default() }];
        let mut left = Left::default();
        left.changed(&card(vec![row("a", true), row("b", true), row("c", false)]), &card(vec![row("b", false), row("c", false)]));
        assert_eq!((left.rows.len(), left.did.len()), (1, 1)); // a left, b's button worked
        left.step(5.0);
        assert_eq!(left.rows[0].shape(5.5), (1.0, 1.0));
        let (high, clear) = left.rows[0].shape(5.75);
        assert!(high < 1.0 && clear == 0.0);
        left.changed(&card(vec![row("b", false)]), &card(vec![row("a", false), row("b", false)]));
        assert!(left.rows.is_empty()); // it came back
        left.step(6.2);
        assert!(!left.moving());
    }

    #[test]
    fn the_strip_grows_with_what_it_shows() {
        let three: Vec<String> = vec!["a".into(), "b".into(), "c".into()];
        assert_eq!(strip_width(&three, false), 248.0);
        assert_eq!(strip_width(&vec!["x".to_string(); 20], true), 640.0);
    }

    #[test]
    fn a_chip_key_names_its_connector() {
        let w = Widget { connector: "github".into(), id: "reviews".into(), ..Widget::default() };
        assert_eq!(w.chip_key(), "widget:github/reviews");
    }
}
