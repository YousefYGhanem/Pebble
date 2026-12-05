// Connectors' widgets (WidgetCard.svelte, WidgetsPage.svelte) and the PC's readings the island shows: cards on Home and
// the Widgets page, a chip beside Pip, a live activity on the one-line island, accessory batteries, the game strip.
// The app turns pebble-connectors' and pebble-win's state into these; the island only draws them.
use crate::day::{Do, PageId};
use crate::icons;
use crate::ui::{Action, Ui};
use pebble_core::t;
use pebble_ui::a11y::Role;
use pebble_ui::layout::Frame;
use pebble_ui::Color;
use windows::core::Result;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind { #[default] Card, Chip, Activity }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone { #[default] Info, Ok, Warn, Error }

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
    /// a card's extra lines
    pub lines: Vec<String>,
    /// 0–100, a progress line under an activity
    pub progress: Option<f32>,
    /// an activity counts the time since then (a call)
    pub since: Option<i64>,
    pub link: Option<String>,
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

fn tone_color(ui: &Ui, tone: Tone) -> Option<Color> {
    match tone { Tone::Ok => Some(ui.pal.done), Tone::Warn => Some(ui.pal.question), Tone::Error => Some(ui.pal.error), Tone::Info => None }
}

/// An emoji ("⚽") is drawn as text, a name ("agents") as a line icon. Returns the width taken.
fn icon(ui: &mut Ui, name: Option<&str>, x: f32, y: f32, size: f32, color: Color) -> Result<f32> {
    let Some(name) = name.filter(|n| !n.is_empty()) else { return Ok(0.0) };
    if name.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
        icons::draw(ui.c, name, x, y, size, color)?;
        return Ok(size + 6.0)
    }
    let tl = ui.layout(name, &ui.pal.font(size / ui.pal.size), 40.0)?;
    ui.c.text(&tl, x, y + (size - tl.height) / 2.0, color);
    Ok(tl.width + 6.0)
}

/// A card: title, value, a few lines; a click opens its link (no link: it can't be clicked).
pub fn card(ui: &mut Ui, w: &Widget, x: f32, y: f32, cw: f32, ch: f32) -> Result<()> {
    let pal = ui.pal;
    let f = Frame { x, y, w: cw, h: ch };
    let hover = w.link.is_some() && ui.hovered(f);
    ui.rect(x, y, cw, ch, 16.0, if hover { pal.s2 } else { pal.s1 })?;
    if let Some(c) = tone_color(ui, w.tone) { ui.rect(x, y + 10.0, 3.0, ch - 20.0, 1.5, c)?; }
    let title = w.title.clone().unwrap_or_else(|| w.connector.clone());
    let ix = icon(ui, w.icon.as_deref(), x + 12.0, y + 11.0, 13.0, pal.muted)?;
    let go = if w.link.is_some() { 18.0 } else { 0.0 };
    ui.text(&title, &pal.font(0.85), x + 12.0 + ix, y + 9.0, cw - 24.0 - ix - go, pal.muted)?;
    if w.link.is_some() { icons::draw(ui.c, "jump", x + cw - 23.0, y + 12.0, 11.0, pal.muted)?; }
    let mut ly = y + 30.0;
    ly += ui.text(&w.text, &pal.font(1.0).semibold(), x + 12.0, ly, cw - 24.0, pal.text)? + 2.0;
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

/// Cards in rows of `per_row`, `ch` high. Returns the height used.
pub fn cards(ui: &mut Ui, list: &[&Widget], x: f32, y: f32, w: f32, per_row: usize, ch: f32) -> Result<f32> {
    if list.is_empty() { return Ok(0.0) }
    let cw = (w - 8.0 * (per_row as f32 - 1.0)) / per_row as f32;
    for (i, wd) in list.iter().enumerate() {
        card(ui, wd, x + (i % per_row) as f32 * (cw + 8.0), y + (i / per_row) as f32 * (ch + 8.0), cw, ch)?;
    }
    let rows = list.len().div_ceil(per_row);
    Ok(rows as f32 * ch + (rows as f32 - 1.0) * 8.0)
}

/// The Widgets page: every card, then the connectors in trouble with "Fix in Settings".
pub fn page(ui: &mut Ui, widgets: &[Widget], trouble: &[Trouble], x: f32, y: f32, w: f32) -> Result<f32> {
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
    if !list.is_empty() { cy += cards(ui, &list, x, cy, w, 3, 84.0)? + 10.0; }
    for tr in trouble {
        let label = t("i.widgets.fix", &[]);
        let bw = ui.layout(&label, &pal.font(0.93).semibold(), 200.0)?.width + 30.0;
        let h = ui.text(&format!("{}: {}", tr.name, tr.problem), &pal.font(0.86).lines(2), x, cy + 6.0, w - bw - 12.0, pal.question)?;
        ui.button(&label, None, x + w - bw, cy, bw, crate::ui::Style::Normal, Action::Do(Do::Settings("connectors")))?;
        cy += h.max(30.0) + 8.0;
    }
    Ok(cy - y)
}

/// Accessory batteries, lowest first: icon, name, a bar, the level (red when low, a bolt while charging).
pub fn batteries(ui: &mut Ui, list: &[Battery], x: f32, y: f32, w: f32) -> Result<f32> {
    if list.is_empty() { return Ok(0.0) }
    let pal = ui.pal;
    let per_row = ((w - 24.0) / 200.0).floor().max(1.0) as usize;
    let cw = (w - 24.0 - 14.0 * (per_row as f32 - 1.0)) / per_row as f32;
    let rows = list.len().div_ceil(per_row);
    let h = 16.0 + rows as f32 * 20.0 + (rows as f32 - 1.0) * 6.0;
    ui.rect(x, y, w, h, 16.0, pal.s1)?;
    for (i, b) in list.iter().enumerate() {
        let (bx, by) = (x + 12.0 + (i % per_row) as f32 * (cw + 14.0), y + 8.0 + (i / per_row) as f32 * 26.0);
        let low = b.level <= BATTERY_LOW && !b.charging;
        let color = if low { pal.error } else { pal.text };
        icons::draw(ui.c, b.kind.icon(), bx, by + 3.0, 14.0, pal.muted)?;
        let level = format!("{}{}%", if b.charging { "⚡" } else { "" }, b.level);
        let lt = ui.layout(&level, &pal.font(0.86), 60.0)?;
        let bar_w = 40.0;
        let name_w = cw - 20.0 - bar_w - 8.0 - lt.width - 8.0;
        ui.text(&b.name, &pal.font(0.86), bx + 20.0, by + 1.0, name_w, pal.text)?;
        let bar_x = bx + cw - lt.width - 8.0 - bar_w;
        ui.rect(bar_x, by + 8.0, bar_w, 4.0, 2.0, pal.s3)?;
        ui.rect(bar_x, by + 8.0, bar_w * f32::from(b.level.min(100)) / 100.0, 4.0, 2.0, if low { pal.error } else { pal.done })?;
        ui.c.text(&lt, bx + cw - lt.width, by + 10.0 - lt.height / 2.0, color);
    }
    Ok(h)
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
