// The open island's page row (PageNav.svelte) and the day's pages: Home, Music, Files, Clipboard, Notes and Focus
// (HomePage.svelte, MusicPage.svelte, …). They draw `Day` and send back `Do`; what a page itself remembers (Player or
// Lyrics, which note, the clipboard filter) is `Views`.
use crate::agents::{field, text_field};
use crate::day::{Day, Do, PageId, Pill, Power, View, Views};
use crate::icons;
use crate::surface::{FAST, SLOW};
use crate::ui::{Action, FieldId, SliderId, Style, Ui};
use crate::words;
use pebble_core::t;
use pebble_state::{Session, Status};
use pebble_ui::a11y::Role;
use pebble_ui::field::Field;
use pebble_ui::layout::Frame;
use pebble_ui::Color;
use pebble_ui::gfx::{Affine, Font, Path};
use std::collections::HashMap;
use windows::core::Result;

const PAD: f32 = 18.0;
/// where a page's own content starts, under the page row
pub const TOP: f32 = 48.0;

pub struct Ctx<'a> {
    pub day: &'a Day,
    pub views: &'a mut Views,
    pub fields: &'a mut HashMap<FieldId, Field>,
    pub now: i64,
    /// the island's clock, seconds
    pub t: f32,
    pub reduced: bool,
    pub chat: &'a crate::chat::Chat,
    /// the page's scroll (the wheel moves it): the day pages' long lists use it
    pub page: &'a mut crate::agents::Page,
    pub usage: &'a [(pebble_state::Agent, pebble_state::Usage)],
    /// the song's colour, from its cover
    pub album: Option<Color>,
    /// a page keeps a place for Pip while he thinks: its middle's y
    pub stage: Option<f32>,
}

/// A list that scrolls in a fixed height (wheel, thin bar), as the agents' questions do. Call `list_begin`, draw the
/// rows from `top - scroll` and hand where they ended to `list_end`; it returns the height shown.
pub(crate) fn list_begin(ui: &mut Ui, x: f32, top: f32, w: f32, h: f32) -> usize {
    ui.c.push_clip(x - 6.0, top, w + 12.0, h);
    ui.hits.len()
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn list_end(ui: &mut Ui, page: &mut crate::agents::Page, drawn: Result<f32>, x: f32, top: f32, w: f32, h: f32, first_hit: usize) -> Result<f32> {
    ui.c.pop_clip(); // before any error leaves: the clip must be popped in the same frame
    let content = drawn? + page.scroll - top;
    page.scroll_max = (content - h).max(0.0);
    page.scroll = page.scroll.min(page.scroll_max);
    let shown = content.min(h);
    // what scrolled out of the area can't be clicked or tabbed to
    let mut i = first_hit;
    while i < ui.hits.len() {
        let f = ui.hits[i].frame;
        if f.y + f.h / 2.0 < top || f.y + f.h / 2.0 > top + shown { ui.hits.remove(i); } else { i += 1; }
    }
    if page.scroll_max > 0.0 {
        let bar = shown * shown / content;
        ui.rect(x + w + 2.0, top + (shown - bar) * (page.scroll / page.scroll_max), 3.0, bar, 1.5, ui.pal.s3)?;
    }
    Ok(shown)
}

/// The pages in the row: all but the hidden ones (Home and Agents always stay), and the current one.
pub fn shown_pages(page: PageId, hidden: &[String]) -> Vec<PageId> {
    PageId::ALL.into_iter().filter(|p| *p == page || matches!(p, PageId::Home | PageId::Agents) || !hidden.iter().any(|h| h == p.key())).collect()
}

/// The page row: an icon per page, the current one with its name on a pill that slides to it. Returns its height.
/// hidden: pages you hid in Settings (`island.hiddenPages`; the current page always shows).
#[allow(clippy::too_many_arguments)]
pub fn nav(ui: &mut Ui, views: &mut Views, now: f32, reduced: bool, x: f32, y: f32, page: PageId, badges: &[PageId], hidden: &[String]) -> Result<f32> {
    let pal = ui.pal;
    let pages = shown_pages(page, hidden);
    let font = pal.font(0.92).semibold();
    let mut places = Vec::with_capacity(pages.len());
    let mut cx = if ui.c.turned() { 68.0 } else { 16.0 }; // Pip keeps his corner on the right
    for p in &pages {
        let bw = if *p == page { ui.layout(&t(&format!("i.page.{}", p.key()), &[]), &font, 160.0)?.width + 21.0 + 26.0 } else { 34.0 };
        if p.group_start() { cx += 12.0; }
        places.push((cx, bw));
        cx += bw + 4.0;
    }
    if let Some(to) = pages.iter().position(|p| *p == page).map(|i| places[i]) {
        let place = |p: Pill| {
            let k = 1.0 - (1.0 - ((now - p.at) / 0.38).clamp(0.0, 1.0)).powi(4);
            (p.from.0 + (p.to.0 - p.from.0) * k, p.from.1 + (p.to.1 - p.from.1) * k)
        };
        if views.pill.is_none_or(|p| p.to != to) {
            views.pill = Some(Pill { to, from: if reduced { to } else { views.pill.map_or(to, place) }, at: now });
            views.moves_until = views.moves_until.max(now + 0.4);
        }
        let (px, pw) = views.pill.map_or(to, place);
        pal.card(ui.c, Frame { x: x + px, y, w: pw, h: 30.0 }, 15.0, Some(pal.s2))?;
    }
    for (p, (px, bw)) in pages.iter().zip(places) {
        let f = Frame { x: x + px, y, w: bw, h: 30.0 };
        let name = t(&format!("i.page.{}", p.key()), &[]);
        let on = *p == page;
        let hover = ui.hovered(f);
        if hover && !on { ui.rect(f.x, f.y, f.w, f.h, 15.0, pal.s1)?; }
        let fg = if on || hover { pal.text } else { pal.muted };
        icons::draw(ui.c, p.icon(), f.x + if on { 12.0 } else { 9.5 }, y + 7.5, 15.0, fg)?;
        if on {
            let tt = ui.layout(&name, &font, 160.0)?;
            ui.c.text(&tt, f.x + 33.0, y + (30.0 - tt.height) / 2.0, fg);
        }
        if badges.contains(p) { ui.c.circle(f.x + bw - 9.0, y + 7.0, 3.0, pal.question); }
        let label = if badges.contains(p) { format!("{name} · {}", t("i.page.attention", &[])) } else { name };
        ui.hit(f, Action::Page(*p), &label, Role::Tab)?;
        ui.toggled(on);
    }
    Ok(32.0)
}

/// Draws `page` (not Agents) at (x, y), w wide; returns its height.
pub fn draw(ui: &mut Ui, cx: &mut Ctx, page: PageId, x: f32, y: f32, w: f32, sessions: &[Session]) -> Result<f32> {
    let (x0, inner) = (x + PAD, w - 2.0 * PAD);
    let mut h = match page {
        PageId::Home => home(ui, cx, x0, y, inner, sessions)?,
        PageId::Music => music(ui, cx, x0, y, inner)?,
        PageId::Files => files(ui, cx, x0, y, inner)?,
        PageId::Clipboard => clipboard(ui, cx, x0, y, inner)?,
        PageId::Notes => notes(ui, cx, x0, y, inner)?,
        PageId::Focus => focus(ui, cx, x0, y, inner)?,
        PageId::Chat => crate::chat::page(ui, cx, cx.chat, x0, y, inner)?,
        PageId::Widgets => {
            let top = y + 4.0;
            let first = list_begin(ui, x0, top, inner, HOME_H);
            let m = crate::widgets::Motion { age: cx.views.age(cx.t, cx.reduced), t: cx.t, reduced: cx.reduced, sure: cx.views.sure.as_ref(), left: &cx.views.left, spins: &cx.views.spins, seen: (top, top + HOME_H) };
            let drawn = crate::widgets::page(ui, &cx.day.widgets, &cx.day.trouble, &m, x0, y + 8.0 - cx.page.scroll, inner).map(|h| y + 8.0 - cx.page.scroll + h);
            4.0 + list_end(ui, cx.page, drawn, x0, top, inner, HOME_H, first)?
        }
        PageId::Agents => 0.0,
    };
    if let Some(tip @ ("tuck" | "drop")) = cx.views.tip {
        // a once-only tip and "Got it"
        let pal = ui.pal;
        let by = y + h + 4.0;
        let label = t("i.tip.ok", &[]);
        let bw = ui.layout(&label, &pal.font(0.93).semibold(), 200.0)?.width + 30.0;
        ui.card(Frame { x: x0, y: by, w: inner, h: 34.0 }, 17.0, true)?;
        ui.text(&t(&format!("i.tip.{tip}"), &[]), &pal.font(0.86), x0 + 14.0, by + 9.0, inner - bw - 28.0, pal.text)?;
        ui.button(&label, None, x0 + inner - bw - 4.0, by + 2.0, bw, Style::Normal, Action::View(View::TipOk))?;
        h += 42.0;
    }
    if let Some(msg) = &cx.day.undo {
        // an undo offer: what just happened, and Undo
        let pal = ui.pal;
        let by = y + h + 4.0;
        ui.card(Frame { x: x0, y: by, w: inner, h: 34.0 }, 17.0, true)?;
        ui.text(msg, &pal.font(0.9), x0 + 14.0, by + 8.0, inner - 120.0, pal.text)?;
        let label = t("i.common.undo", &[]);
        let bw = ui.layout(&label, &pal.font(0.93).semibold(), 200.0)?.width + 30.0;
        ui.button(&label, None, x0 + inner - bw - 4.0, by + 2.0, bw, Style::Likely, Action::Do(Do::Undo))?;
        h += 42.0;
    }
    Ok(h)
}

fn empty(ui: &mut Ui, icon: &str, text: &str, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    // its sign on a small pane of glass
    ui.card(Frame { x: x + w / 2.0 - 18.0, y: y + 14.0, w: 36.0, h: 36.0 }, 12.0, false)?;
    icons::draw(ui.c, icon, x + w / 2.0 - 9.0, y + 23.0, 18.0, pal.accent_text)?;
    let th = ui.layout(text, &pal.font(0.95).lines(3), w * 0.7)?;
    ui.c.text(&th, x + (w - th.width) / 2.0, y + 58.0, pal.muted);
    Ok(58.0 + th.height + 18.0)
}

pub(crate) fn span(s: u64) -> String {
    if s >= 3600 { t("i.day.h", &[("h", &(s / 3600).to_string()), ("m", &((s % 3600 + 30) / 60).to_string())]) } else { t("i.day.m", &[("m", &(s / 60).max(1).to_string())]) }
}

// ---------- Home (HomePage.svelte) ----------

const TILE: (f32, f32) = (108.0, 102.0);
const TILE_R: f32 = 18.0;
/// everything at once is taller than the island: then it scrolls
const HOME_H: f32 = 376.0;

/// A picture tile's place: it lifts a little under the mouse. action: where a click goes.
fn tile(ui: &mut Ui, x: f32, y: f32, action: Option<Action>, label: &str) -> Result<f32> {
    let f = Frame { x, y, w: TILE.0, h: TILE.1 };
    let Some(action) = action else { return Ok(y) };
    let y = if ui.hovered(f) { y - 2.0 } else { y };
    ui.hit(f, action, label, Role::Button)?;
    Ok(y)
}

/// A tile's picture is there: its edge over it, its shadow under it (art: a picture, light on its edge in any theme).
fn tile_edge(ui: &mut Ui, x: f32, y: f32, art: bool) -> Result<()> {
    let f = Frame { x, y, w: TILE.0, h: TILE.1 };
    if !art { return ui.pal.edge(ui.c, f, TILE_R) }
    let p = ui.c.gfx.rrect(x + 0.4, y + 0.4, f.w - 0.8, f.h - 0.8, TILE_R - 0.4, TILE_R - 0.4)?;
    let white = Color::rgb(255, 255, 255);
    ui.c.stroke_vertical(&p, y, white.alpha(0.36), y + 14.0, white.alpha(0.16), 0.8)
}

/// A tile filled with a colour that fades toward its foot.
fn tile_fill(ui: &mut Ui, x: f32, y: f32, top: Color, foot: Color) -> Result<()> {
    ui.pal.lift(ui.c, Frame { x, y, w: TILE.0, h: TILE.1 }, TILE_R)?;
    let p = ui.c.gfx.rrect(x, y, TILE.0, TILE.1, TILE_R, TILE_R)?;
    ui.c.fill_vertical(&p, y, top, y + TILE.1, foot)
}

/// A tile's two lines at its foot.
fn tile_text(ui: &mut Ui, x: f32, y: f32, big: (&str, f32), small: &str, fg: Color) -> Result<()> {
    let st = ui.layout(small, &ui.pal.font(0.86), TILE.0 - 22.0)?;
    let bt = ui.layout(big.0, &ui.pal.font(big.1).semibold(), TILE.0 - 22.0)?;
    let sy = y + TILE.1 - 9.0 - st.height;
    ui.c.text(&st, x + 11.0, sy, fg.alpha(if fg == ui.pal.text { 0.74 } else { 0.85 }));
    ui.c.text(&bt, x + 11.0, sy - bt.height + if big.1 > 1.0 { 3.0 } else { 0.0 }, fg);
    Ok(())
}

/// The weather as a small picture (WeatherArt.svelte), from the connector's own sign.
/// shortcut: a still picture, let it drift and rain when people ask for it (it would draw frames all the time)
fn weather_art(ui: &mut Ui, icon: &str, x: f32, y: f32) -> Result<()> {
    let has = |s: &str| s.chars().any(|c| icon.contains(c));
    let (sun, cloud, snow) = (has("☀⛅🌦"), !has("☀"), has("❄"));
    let hex = Color::rgb;
    let k = TILE.0 / 120.0;
    ui.c.upright(x, TILE.0, |c| c.with(Affine::translate(x, y).then(Affine::scale(k, k)), |c| -> Result<()> {
        let path = |d: &str| pebble_ui::svg::path(c.gfx, d);
        if sun { let (sx, sy, r) = if cloud { (86.0, 22.0, 14.0) } else { (78.0, 32.0, 19.0) }; c.circle(sx, sy, r, hex(255, 210, 122)); }
        if snow || has("🌧🌦⛈") {
            let drops = path("M58 48l-3 9 M72 48l-3 9 M86 48l-3 9 M100 48l-3 9")?;
            if snow { c.stroke_dashed(&drops, hex(255, 255, 255), 3.4, 0.1, 5.0, 0.0)?; } else { c.stroke_round(&drops, hex(188, 216, 255), 2.4)?; }
        }
        if has("⛈") { c.fill(&path("M82 44l-8 12h7l-4 11 13-16h-8l5-7z")?, hex(255, 210, 122)); }
        if has("🌫") { c.stroke_round(&path("M48 54h52 M56 62h40")?, hex(255, 255, 255).alpha(0.55), 2.4)?; }
        if cloud { c.fill(&path("M54 48a11 11 0 0 1 1-22 17 17 0 0 1 32-3 12.5 12.5 0 0 1 5 25z")?, hex(241, 245, 251)); }
        Ok(())
    }))
}

/// An arc from the top, `part` (0–1) of the way round (as a clock runs, on a turned page too).
fn ring(ui: &Ui, cx: f32, cy: f32, r: f32, part: f32) -> Result<Path> {
    let a0 = -std::f32::consts::FRAC_PI_2;
    let mut b = ui.c.gfx.path()?;
    b.arc(cx, cy, r, r, a0, a0 + if ui.c.turned() { -1.0 } else { 1.0 } * std::f32::consts::TAU * part.clamp(0.0001, 0.9999));
    b.finish()
}

/// Things side by side, on to the next row when one is full.
struct Flow { x: f32, w: f32, h: f32, gap: (f32, f32), at: (f32, f32) }
impl Flow {
    fn new(x: f32, y: f32, w: f32, h: f32, gap: (f32, f32)) -> Flow { Flow { x, w, h, gap, at: (x, y) } }
    fn next(&mut self, w: f32) -> (f32, f32) {
        if self.at.0 > self.x && self.at.0 + w > self.x + self.w { self.at = (self.x, self.at.1 + self.h + self.gap.1); }
        let at = self.at;
        self.at.0 += w + self.gap.0;
        at
    }
    /// Where the next thing below starts (the same place when there was nothing).
    fn bottom(&self) -> f32 { self.at.1 + if self.at.0 > self.x { self.h } else { 0.0 } }
}

fn home(ui: &mut Ui, cx: &mut Ctx, x: f32, y: f32, w: f32, sessions: &[Session]) -> Result<f32> {
    let (top, y0) = (y + 4.0, y + 8.0 - cx.page.scroll);
    // a tip or an undo offer (42 high) under it takes its room from it, inside the island's 420
    let under = u8::from(matches!(cx.views.tip, Some("tuck" | "drop"))) + u8::from(cx.day.undo.is_some());
    let h = if under == 0 { HOME_H } else { 356.0 - 42.0 * under as f32 };
    let first = list_begin(ui, x, top, w, h);
    let drawn = home_all(ui, cx, x, y0, w, sessions);
    Ok(list_end(ui, cx.page, drawn, x, top, w, h, first)? + 8.0)
}

/// Home's parts from y down; returns where they end.
fn home_all(ui: &mut Ui, cx: &mut Ctx, x: f32, y: f32, w: f32, sessions: &[Session]) -> Result<f32> {
    let pal = ui.pal;
    let d = cx.day;
    let weather = d.widgets.iter().find(|w| w.connector == "weather" && w.kind == crate::widgets::Kind::Card);
    let tiles_w = (3 + usize::from(weather.is_some())) as f32 * (TILE.0 + 8.0);
    let beside = w - tiles_w >= 150.0;

    // the big clock (AM and PM small), the date, an update
    let time = pebble_core::time::clock_time(cx.now);
    let (digits, half) = time.split_once(' ').filter(|(a, _)| a.contains(char::is_numeric)).unwrap_or((&time, ""));
    let size = pal.size * 4.3;
    let big = ui.layout(digits, &pal.display(4.3).spaced(-0.045), w)?;
    let ty = y + 4.0 - (big.height - size) / 2.0;
    ui.c.text(&big, x - 2.0, ty, pal.text);
    if !half.is_empty() { ui.c.line(half, &pal.display(1.12), x + big.width + 4.0, ty + big.baseline, pal.muted)?; }
    let mut cy = y + 4.0 + size + 8.0;
    cy += ui.text(&pebble_core::time::long_date(cx.now), &pal.font(1.0), x, cy, if beside { w - tiles_w } else { w }, pal.muted)?;
    if let Some(v) = &d.update {
        ui.button(&t("i.home.update", &[("version", v)]), Some("download"), x, cy + 8.0, 0.0, Style::Likely, Action::Do(Do::Update))?;
        cy += 38.0;
    }
    let (mut tx, tiles_y) = if beside { (x + w - tiles_w + 8.0, y) } else { (x, cy + 9.0) };

    // the pictures: the weather, the music, your agents, the focus timer
    if let Some(wd) = weather {
        let (temp, sky) = wd.text.split_once(" · ").unwrap_or((&wd.text, ""));
        let line = wd.lines.first().map(String::as_str).filter(|l| !l.is_empty()).unwrap_or(if sky.is_empty() { wd.title.as_deref().unwrap_or("") } else { sky });
        let ty = tile(ui, tx, tiles_y, wd.link.is_some().then(|| Action::Do(Do::WidgetOpen(wd.connector.clone(), wd.id.clone()))), &format!("{temp}, {line} · {}", t("i.common.open", &[])))?;
        tile_fill(ui, tx, ty, Color::rgb(93, 125, 168), Color::rgb(44, 66, 96))?;
        weather_art(ui, wd.icon.as_deref().unwrap_or(""), tx, ty)?;
        tile_edge(ui, tx, ty, true)?;
        tile_text(ui, tx, ty, (temp, 1.7), line, Color::rgb(255, 255, 255))?;
        tx += TILE.0 + 8.0;
    }
    let glyph = |ui: &mut Ui, name: &str, tx: f32, ty: f32| icons::draw(ui.c, name, tx + 11.0, ty + 14.0, 26.0, ui.pal.muted);

    let media = d.media.as_ref().filter(|_| d.music_on);
    let label = media.map_or_else(|| t("i.page.music", &[]), |m| format!("{}: {}", t("i.home.openMusic", &[]), m.title));
    let ty = tile(ui, tx, tiles_y, Some(Action::Page(PageId::Music)), &label)?;
    let cover = d.cover.as_ref().filter(|_| media.is_some());
    if let Some(img) = cover {
        pal.lift(ui.c, Frame { x: tx, y: ty, w: TILE.0, h: TILE.1 }, TILE_R)?;
        ui.c.image(img, tx, ty, TILE.0, TILE.1, TILE_R, 1.0)?;
        let p = ui.c.gfx.rrect(tx, ty, TILE.0, TILE.1, TILE_R, TILE_R)?;
        let (dark, from) = (Color::rgb(15, 10, 20), ty + TILE.1 * 0.3);
        ui.c.fill_vertical(&p, from, dark.alpha(0.0), from + TILE.1 * 0.7 * 0.72, dark.alpha(0.92))?;
        tile_edge(ui, tx, ty, true)?;
    } else {
        ui.card(Frame { x: tx, y: ty, w: TILE.0, h: TILE.1 }, TILE_R, true)?;
        glyph(ui, "music", tx, ty)?;
    }
    let fg = if cover.is_some() { Color::rgb(255, 255, 255) } else { pal.text };
    match media {
        Some(m) => tile_text(ui, tx, ty, (&m.title, 1.0), &m.artist, fg)?,
        None => tile_text(ui, tx, ty, (&t("i.page.music", &[]), 1.0), &t("i.home.nothingPlaying", &[]), fg)?,
    }
    if let Some(m) = media {
        // its own play and pause button, next to the tile (the keyboard reaches it too)
        round(ui, m.playing, &t(if m.playing { "i.common.pause" } else { "i.common.play" }, &[]), tx + TILE.0 - 38.0, tiles_y + 8.0, 30.0, Action::Do(Do::MediaToggle))?;
    }
    tx += TILE.0 + 8.0;

    let busy: Vec<&Session> = sessions.iter().filter(|s| matches!(s.status, Status::Running | Status::Question)).collect();
    let (b, line) = match (busy.first(), sessions.first()) {
        (Some(b), _) => (if busy.len() > 1 { t("i.home.working", &[("n", &busy.len().to_string())]) } else { b.project.clone() }, words::one_line(&words::detail_text(&b.detail))),
        (_, Some(s)) => (s.project.clone(), t("i.home.allDone", &[])),
        _ => (t("i.page.agents", &[]), t("i.home.quiet", &[])),
    };
    let ty = tile(ui, tx, tiles_y, Some(Action::Page(PageId::Agents)), &format!("{b}, {line}"))?;
    let running = pal.status(Status::Running);
    tile_fill(ui, tx, ty, running.alpha(0.32), running.alpha(0.1))?;
    tile_edge(ui, tx, ty, false)?;
    // the plan's usage: these five hours outside, the week inside
    let agent = busy.first().copied().or(sessions.first()).map_or(pebble_state::Agent::Claude, |s| s.agent);
    let k = 56.0 / 60.0;
    let (rx, ry) = (tx + 37.0, ty + 35.0);
    match cx.usage.iter().find(|(a, u)| *a == agent && (u.five_hour.is_some() || u.seven_day.is_some())) {
        Some((_, u)) => { let u = pebble_state::today::usage_now(u, cx.now); for (r, win, color) in [(24.0, u.five_hour, running), (16.0, u.seven_day, pal.text.mix(running, 0.55))] {
            ui.c.stroke(&ring(ui, rx, ry, r * k, 1.0)?, pal.s3, 5.5 * k);
            let used = ui.glide.to(&format!("ring {r}"), win.map_or(0.0, |w| w.used as f32 / 100.0), SLOW);
            if used > 0.0 { ui.c.stroke_round(&ring(ui, rx, ry, r * k, used)?, color, 5.5 * k)?; }
        } },
        None => glyph(ui, "agents", tx, ty)?,
    }
    tile_text(ui, tx, ty, (&b, 1.0), &line, pal.text)?;
    tx += TILE.0 + 8.0;

    let (b, line) = match &d.focus {
        Some(f) => (words::clock(f.left_s * 1000), t(if f.paused { "i.home.paused" } else { "i.page.focus" }, &[])),
        None => (t("i.page.focus", &[]), t("i.home.startTimer", &[])),
    };
    let ty = tile(ui, tx, tiles_y, Some(Action::Page(PageId::Focus)), &format!("{b}, {line}"))?;
    tile_fill(ui, tx, ty, pal.accent.alpha(0.36), pal.accent.alpha(0.12))?;
    tile_edge(ui, tx, ty, false)?;
    if let Some(f) = &d.focus {
        let (rx, r) = (tx + 37.0, 22.0 * k);
        let unit = std::f32::consts::TAU * r / 60.0;
        for (part, color) in [(1.0, pal.s3), (f.left_s as f32 / f.total_s.max(1) as f32, pal.accent_text)] {
            ui.c.stroke_dash_flat(&ring(ui, rx, ty + 35.0, r, part)?, color, 7.0 * k, 0.7 * unit, 1.8 * unit, 0.0)?;
        }
    } else { glyph(ui, "focus", tx, ty)?; }
    tile_text(ui, tx, ty, (&b, 1.0), &line, pal.text)?;
    cy = cy.max(tiles_y + TILE.1) + 9.0;

    let line = crate::today::day_line(d, cx.now);
    if !line.marks.is_empty() { cy += day_line(ui, &line, x, cy, w, cx.now)? + 9.0; }

    // the other connectors, the shelf, today's to-dos, the accessories' batteries
    let mut flow = Flow::new(x, cy, w, 28.0, (6.0, 6.0));
    let others = d.widgets.iter().filter(|w| w.kind == crate::widgets::Kind::Card && w.connector != "weather" && w.events.is_empty()).take(5);
    for wd in others {
        let label = format!("{}: {}", wd.title.as_deref().unwrap_or(&wd.connector), wd.text);
        let act = wd.link.is_some().then(|| Action::Do(Do::WidgetOpen(wd.connector.clone(), wd.id.clone())));
        chip(ui, &mut flow, wd.icon.as_deref().unwrap_or("grid"), &wd.text, "", &label, crate::widgets::tone_color(ui, wd.tone).unwrap_or(pal.muted), None, act)?;
    }
    let shelf = if d.shelf.is_empty() { t("i.page.files", &[]) } else { t("i.home.onShelf", &[("n", &d.shelf.len().to_string())]) };
    chip(ui, &mut flow, "files", &shelf, "", &format!("{shelf} · {}", t("i.home.dropHint", &[])), pal.muted, None, Some(Action::Page(PageId::Files)))?;
    let (done, total) = d.tasks_today();
    if total > 0 {
        let s = t("i.todo.today", &[("done", &done.to_string()), ("total", &total.to_string())]);
        chip(ui, &mut flow, "check", &s, "", &s, pal.muted, None, Some(Action::Page(PageId::Notes)))?;
    }
    for b in &d.batteries {
        let low = b.level <= crate::widgets::BATTERY_LOW && !b.charging;
        chip(ui, &mut flow, b.kind.icon(), &b.name, &format!("{}%", b.level), "", if low { pal.question } else { pal.muted }, Some((b.level, b.charging)), None)?;
    }
    cy = flow.bottom() + 9.0;

    // the day in numbers, each part only when there is one
    let mut flow = Flow::new(x, cy, w, 18.0, (14.0, 2.0));
    if let Some((today, a)) = &d.agents_day {
        use pebble_state::today::{Unit, spent_of};
        let label = t(if *today { "i.day.today" } else { "i.day.yesterday" }, &[]);
        let mut facts = vec![t("i.day.done", &[("n", &a.tasks.to_string())])];
        if a.seconds > 0 { facts.push(t("i.day.time", &[("time", &span(u64::from(a.seconds)))])); }
        if a.files > 0 { facts.push(t("i.day.files", &[("n", &a.files.to_string())])); }
        let mut spent: Vec<_> = a.spent.iter().map(|(ag, s)| (ag.name(), s.unit, spent_of(s))).filter(|x| x.2 > 0.0).collect();
        spent.sort_by(|p, q| p.0.cmp(q.0));
        for (name, unit, n) in spent {
            facts.push(match unit {
                Unit::Percent => t("i.day.week", &[("agent", name), ("n", &format!("{n:.0}"))]),
                Unit::Tokens => t("i.day.tokens", &[("agent", name), ("n", &if n >= 1e6 { format!("{:.1}M", n / 1e6) } else if n >= 1e3 { format!("{:.0}k", n / 1e3) } else { format!("{n:.0}") })]),
            });
        }
        fact(ui, &mut flow, "", &format!("{label}: {}", facts.join(" · ")), Some(Action::Page(PageId::Agents)))?;
    }
    if let Some((name, at)) = d.prayer.as_ref().filter(|_| !line.marks.iter().any(|m| m.kind == crate::today::Kind::Prayer)) {
        fact(ui, &mut flow, "moon", &t("i.prayer.next", &[("name", &t(&format!("prayer.{name}"), &[])), ("time", &pebble_core::time::clock_time(*at))]), None)?;
    }
    if let Some((app, s)) = d.screen.first() { fact(ui, &mut flow, "history", &t("i.screen.today", &[("apps", &format!("{app} {}", span(*s)))]), None)?; }
    if d.glasses > 0 { fact(ui, &mut flow, "water", &t("i.well.today", &[("n", &d.glasses.to_string())]), None)?; }
    if flow.bottom() > cy { cy = flow.bottom() + 9.0; }

    // quick controls: what you change often, one click away
    let mut qx = x;
    for (wifi, on) in [(true, d.wifi), (false, d.bluetooth)] {
        let Some(on) = on else { continue };
        quick(ui, (if wifi { "wifi" } else { "bluetooth" }, ""), false, &t(if wifi { "i.home.wifi" } else { "i.home.bluetooth" }, &[]), qx, cy, on, pal.muted, Action::Do(Do::Radio(wifi, !on)))?;
        ui.toggled(on);
        qx += 40.0;
    }
    if let Some((level, muted)) = d.volume {
        quick(ui, ("volume", "mute"), muted, &t(if muted { "i.quick.unmute" } else { "i.quick.mute" }, &[]), qx, cy, false, pal.muted, Action::Do(Do::Mute(!muted)))?;
        ui.toggled(muted);
        ui.slider(qx + 40.0, cy + 4.0, 100.0, level, &t("i.music.volume", &[]), &format!("{}%", (level * 100.0).round()), pal.accent, Action::Slider(SliderId::Volume))?;
        qx += 40.0 + 100.0 + 12.0;
    }
    if let Some(muted) = d.mic_muted {
        quick(ui, ("mic", "micoff"), muted, &t(if muted { "i.quick.micOn" } else { "i.quick.micOff" }, &[]), qx, cy, false, if muted { pal.error } else { pal.muted }, Action::Do(Do::MicToggle))?;
        ui.toggled(muted);
        qx += 40.0;
    }
    if let Some(p) = d.power {
        let items: Vec<(String, bool, Action)> = Power::ALL.iter().map(|m| (t(&format!("i.quick.{}", m.key()), &[]), *m == p, Action::Do(Do::Power(*m)))).collect();
        qx += ui.segmented(qx, cy + 3.0, &items)? + 8.0;
    }
    quick(ui, ("settings", ""), false, &t("i.home.settings", &[]), x + w - 32.0, cy, false, pal.muted, Action::Do(Do::Settings("")))?;
    let load = format!("{} {}% · {} {}%", t("i.home.cpuChip", &[]), d.cpu, t("i.home.ramChip", &[]), d.ram);
    let lt = ui.layout(&load, &pal.font(0.86), 220.0)?;
    if qx + lt.width < x + w - 40.0 { ui.c.text(&lt, x + w - 40.0 - lt.width, cy + (32.0 - lt.height) / 2.0, pal.muted); }
    Ok(cy + 32.0)
}

/// A round button in the text's colour: play, or pause while it plays.
fn round(ui: &mut Ui, playing: bool, label: &str, x: f32, y: f32, size: f32, action: Action) -> Result<()> {
    let f = Frame { x, y, w: size, h: size };
    let pal = ui.pal;
    pal.lift(ui.c, f, size / 2.0)?;
    ui.c.circle(x + size / 2.0, y + size / 2.0, size / 2.0, if ui.hovered(f) { pal.text.mix(pal.bg, 0.14) } else { pal.text });
    let k = (size * 0.43).round();
    ui.swap_icon("play", playing, ("pause", "play"), x + (size - k) / 2.0, y + (size - k) / 2.0, k, pal.bg)?;
    ui.hit(f, action, label, Role::Button)
}

/// A quick control: filled with the text's colour when it is on. icon: what it shows; other: what it shows in its other
/// state (they fade into each other).
#[allow(clippy::too_many_arguments)]
fn quick(ui: &mut Ui, (icon, other): (&str, &str), second: bool, label: &str, x: f32, y: f32, on: bool, fg: Color, action: Action) -> Result<()> {
    let f = Frame { x, y, w: 32.0, h: 32.0 };
    let pal = ui.pal;
    let hover = ui.hovered(f);
    let k = ui.glide.to(&format!("quick {icon}"), if on { 1.0 } else { 0.0 }, FAST);
    if k < 1.0 { ui.c.circle(x + 16.0, y + 16.0, 16.0, if hover { pal.s3 } else { pal.s2 }); pal.edge(ui.c, f, 16.0)?; }
    if k > 0.0 { pal.lift(ui.c, f, 16.0)?; ui.c.circle(x + 16.0, y + 16.0, 16.0, pal.text.alpha(k)); }
    let fg = if hover && fg == pal.muted { pal.text } else { fg }.mix(pal.bg, k);
    if other.is_empty() { icons::draw(ui.c, icon, x + 8.5, y + 8.5, 15.0, fg)?; } else { ui.swap_icon(icon, second, (other, icon), x + 8.5, y + 8.5, 15.0, fg)?; }
    ui.hit(f, action, label, Role::Button)
}

/// A chip: icon, words (cut when long), a value that always shows. battery: how full and whether it charges, a small
/// gauge that says it before the number does.
#[allow(clippy::too_many_arguments)]
fn chip(ui: &mut Ui, flow: &mut Flow, icon: &str, text: &str, value: &str, label: &str, tone: Color, battery: Option<(u8, bool)>, action: Option<Action>) -> Result<()> {
    const GAUGE: f32 = 18.0;
    let pal = ui.pal;
    let tt = ui.layout(text, &pal.font(0.88), 160.0)?;
    let vt = ui.layout(value, &pal.font(0.88), 60.0)?;
    let emoji = !icon.chars().all(|c| c.is_ascii_lowercase() || c == '-');
    let iw = if emoji { ui.layout(icon, &pal.font(13.0 / pal.size), 40.0)?.width + 6.0 } else { 19.0 };
    let gauge = if battery.is_some() { GAUGE + 12.0 } else { 0.0 };
    let w = 22.0 + iw + tt.width + gauge + vt.width;
    let (x, y) = flow.next(w);
    let f = Frame { x, y, w, h: 28.0 };
    pal.sheet(ui.c, f, 14.0, (action.is_some() && ui.hovered(f)).then_some(pal.s1))?;
    crate::widgets::icon(ui, Some(icon), x + 11.0, y + 7.5, 13.0, tone)?;
    let fg = if tone == pal.question { tone } else { pal.text };
    ui.c.text(&tt, x + 11.0 + iw, y + 14.0 - tt.height / 2.0, fg);
    let mut tx = x + 11.0 + iw + tt.width;
    if let Some((level, charging)) = battery {
        let full = if charging { pal.done } else if tone == pal.question { tone } else { pal.text.alpha(0.72) };
        let (gx, gy) = (tx + 6.0, y + 9.5);
        ui.rect(gx, gy, GAUGE, 9.0, 3.0, pal.s3)?;
        let part = GAUGE * ui.glide.to(&format!("battery {text}"), f32::from(level.min(100)) / 100.0, SLOW);
        ui.c.push_clip(gx, gy, part, 9.0);
        let drawn = ui.rect(gx, gy, GAUGE, 9.0, 3.0, full);
        ui.c.pop_clip(); // before an error leaves
        drawn?;
        tx += gauge;
    }
    ui.c.text(&vt, tx, y + 14.0 - vt.height / 2.0, fg);
    if let Some(a) = action { ui.hit(f, a, label, Role::Button)?; }
    Ok(())
}

fn fact(ui: &mut Ui, flow: &mut Flow, icon: &str, text: &str, action: Option<Action>) -> Result<()> {
    let pal = ui.pal;
    let iw = if icon.is_empty() { 0.0 } else { 17.0 };
    let tt = ui.layout(text, &pal.font(0.86), flow.w - iw)?;
    let (x, y) = flow.next(iw + tt.width);
    let f = Frame { x, y, w: iw + tt.width, h: 18.0 };
    if iw > 0.0 { icons::draw(ui.c, icon, x, y + 3.0, 12.0, pal.muted)?; }
    ui.c.text(&tt, x + iw, y + 9.0 - tt.height / 2.0, if action.is_some() && ui.hovered(f) { pal.text } else { pal.muted });
    if let Some(a) = action { ui.hit(f, a, text, Role::Button)?; }
    Ok(())
}

/// Your day as one line: what comes next in words, then each thing at its hour, and now. A click opens Notes.
fn day_line(ui: &mut Ui, line: &crate::today::DayLine, x: f32, y: f32, w: f32, now: i64) -> Result<f32> {
    use crate::today::{Kind, Mark};
    use pebble_core::time::clock_time;
    let pal = ui.pal;
    let name = |m: &Mark| match m.kind {
        Kind::Prayer => t(&format!("prayer.{}", m.text), &[]),
        Kind::Focus => t("i.page.focus", &[]),
        _ if m.text.is_empty() => t("i.timer.name", &[]),
        _ => m.text.clone(),
    };
    let place = |at: i64| x + w * ((at - line.from) as f32 / (line.to - line.from) as f32).clamp(0.0, 1.0);
    let mut cy = y;
    if let Some(m) = line.next.map(|i| &line.marks[i]) {
        let nt = ui.layout(&name(m), &pal.font(1.0).semibold(), w * 0.7)?;
        ui.c.text(&nt, x, cy, pal.text);
        let min = ((m.at - now + 30_000) / 60_000).max(1);
        let until = if min < 90 { t("i.home.inMin", &[("n", &min.to_string())]) } else { clock_time(m.at) };
        ui.text(&until, &pal.font(1.0), x + nt.width + 5.0, cy, 120.0, pal.muted)?;
        cy += nt.height + 9.0;
    }
    pal.well(ui.c, Frame { x, y: cy, w, h: 10.0 }, 5.0)?;
    ui.rect(x, cy, (place(now) - x).max(10.0), 10.0, 5.0, pal.s3)?;
    for (i, m) in line.marks.iter().enumerate() {
        let next = line.next == Some(i);
        let color = if m.done || (m.end.is_none() && m.at < now) { pal.text.alpha(0.38) } else {
            match m.kind { Kind::Task => pal.question, Kind::Prayer => pal.done, Kind::Focus => pal.accent.alpha(0.6), _ => pal.text.mix(pal.accent, 0.65) }
        };
        let (mx, mw) = match m.end { Some(end) => (place(m.at), (place(end) - place(m.at)).max(10.0)), None => (place(m.at) - 5.0, if next { 22.0 } else { 10.0 }) };
        if next {
            let glow = ui.c.gfx.rrect(mx - 14.0, cy - 14.0, mw + 28.0, 38.0, 19.0, 19.0)?;
            ui.c.fill_radial(&glow, mx + mw / 2.0, cy + 5.0, mw / 2.0 + 14.0, 19.0, &[(0.0, pal.accent.alpha(0.6)), (1.0, pal.accent.alpha(0.0))])?;
        }
        ui.rect(mx, cy, mw, 10.0, 5.0, color)?;
    }
    let nx = place(now) - 1.5;
    ui.rect(nx - 2.5, cy - 7.5, 8.0, 25.0, 4.0, pal.bg)?;
    ui.rect(nx, cy - 5.0, 3.0, 20.0, 1.5, pal.text)?;
    cy += 16.0;
    // an hour under the line every two hours (every three on a long day)
    let step = if line.to - line.from > 14 * 3_600_000 { 3 } else { 2 } * 3_600_000;
    let n = (line.to - line.from) / step;
    for i in 0..=n {
        let at = line.from + i * step;
        let hour: String = clock_time(at).chars().take_while(char::is_ascii_digit).collect();
        let ht = ui.layout(&hour, &pal.font(0.8), 40.0)?;
        let hx = place(at) - if i == 0 { 0.0 } else if i == n { ht.width } else { ht.width / 2.0 };
        ui.c.text(&ht, hx, cy, pal.muted);
    }
    cy += 14.0;
    let label = line.marks.iter().map(|m| format!("{} {}", clock_time(m.at), name(m))).collect::<Vec<_>>().join(", ");
    ui.hit(Frame { x, y, w, h: cy - y }, Action::Page(PageId::Notes), &label, Role::Button)?;
    Ok(cy - y)
}

// ---------- Music ----------

fn music(ui: &mut Ui, cx: &mut Ctx, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    let d = cx.day;
    let mut hx = x;
    hx += ui.button(&t("i.mixer.apps", &[]), Some("volume"), hx, y + 1.0, 0.0, if cx.views.mixer { Style::On } else { Style::Ghost }, Action::View(View::Mixer))? + 8.0;
    ui.toggled(cx.views.mixer);
    let m = d.media.as_ref();
    if m.is_some() && !d.lyrics.is_empty() && !cx.views.mixer {
        let l = cx.views.lyrics;
        hx += ui.segmented(hx, y, &[(t("i.music.player", &[]), !l, Action::View(View::Lyrics(false))), (t("i.music.lyrics", &[]), l, Action::View(View::Lyrics(true)))])? + 12.0;
    }
    let mut cy = y + 38.0;
    if cx.views.mixer {
        if d.apps.is_empty() { return Ok(cy - y + empty(ui, "volume", &t("i.mixer.none", &[]), x, cy, w)?) }
        for a in d.apps.iter().take(6) {
            let label = t(if a.muted { "i.quick.unmute" } else { "i.quick.mute" }, &[]);
            ui.icon_button(if a.muted { "mute" } else { "volume" }, &format!("{label} · {}", a.name), x, cy, 28.0, Style::Ghost, Action::Do(Do::AppMute(a.pid, !a.muted)))?;
            ui.toggled(a.muted);
            ui.text(&a.name, &pal.font(0.92), x + 36.0, cy + 5.0, 170.0, pal.text)?;
            let pct = format!("{}%", (a.volume * 100.0).round());
            ui.slider(x + 220.0, cy + 2.0, w - 220.0 - 56.0, a.volume, &a.name, &pct, pal.accent, Action::Slider(SliderId::App(a.pid)))?;
            ui.text(&pct, &pal.font(0.85), x + w - 44.0, cy + 6.0, 44.0, pal.muted)?;
            cy += 34.0;
        }
        return Ok(cy - y + 6.0);
    }
    let Some(m) = m.filter(|_| d.music_on) else { return Ok(cy - y + empty(ui, "music", &t("i.music.nothing", &[]), x, cy, w)?) };
    // the song's colour
    let song = cx.album.unwrap_or(pal.text);
    if m.playing { cx.views.wave.set(Some((ui.c.on_screen(hx, 33.0), y + 4.0, 7, 18.0, song))); }
    let ct = ui.layout(&pebble_core::time::clock_time(cx.now), &pal.font(1.0), 90.0)?;
    ui.c.text(&ct, x + w - ct.width, y + (26.0 - ct.height) / 2.0, pal.muted);
    let pos = m.position_now(cx.now);
    if cx.views.lyrics && !d.lyrics.is_empty() {
        // the words alone, wide and big
        lyrics_column(ui, cx, pos, m.can_seek, x, cy, w, true)?;
        return Ok(cy + 190.0 - y + 8.0);
    }
    let player_w = if d.lyrics.is_empty() { w } else { (w - 20.0) * 0.6 };
    // the cover leans toward the mouse, with the player it comes from on it
    let cover = 148.0;
    let place = Frame { x, y: cy, w: cover, h: cover };
    let to = ui.mouse.filter(|_| ui.hovered(place) && !cx.reduced).map_or((0.0, 0.0), |(mx, my)| ((mx - x) / cover * 2.0 - 1.0, (my - cy) / cover * 2.0 - 1.0));
    let (lx, ly, at) = cx.views.lean;
    let k = 1.0 - (-(cx.t - at).clamp(0.0, 0.1) / 0.08).exp();
    let (lx, ly) = (lx + (to.0 - lx) * k, ly + (to.1 - ly) * k);
    cx.views.lean = (lx, ly, cx.t);
    if (to.0 - lx).abs() + (to.1 - ly).abs() > 0.01 { cx.views.moves_until = cx.t + 0.1; }
    // shortcut: a lean without perspective (Direct2D's 2D matrix has none), a 3D effect if it ever looks flat
    let lean = Affine::translate(x + cover / 2.0, cy + cover / 2.0)
        .then(Affine { a: 1.0 - 0.02 * lx.abs(), b: 0.035 * lx, c: 0.035 * ly, d: 1.0 - 0.02 * ly.abs(), e: 2.0 * lx, f: 2.0 * ly })
        .then(Affine::translate(-x - cover / 2.0, -cy - cover / 2.0));
    let src = m.source();
    let (hits, mouse, focus, glide) = (&mut *ui.hits, ui.mouse, ui.focus, ui.glide);
    ui.c.with(lean, |c| -> Result<()> {
        let ui = &mut Ui { c, pal, hits, mouse, focus, pressed: None, glide };
        for i in 0..7 { let g = i as f32 * 2.5; ui.rect(x - g + 4.0, cy + 8.0 - g + 4.0, cover + 2.0 * g - 8.0, cover + 2.0 * g - 8.0, 20.0 + g, Color::rgb(0, 0, 0).alpha(0.05))?; }
        match &d.cover { Some(img) => ui.c.image(img, x, cy, cover, cover, 20.0, 1.0)?, None => { pal.sheet(ui.c, place, 20.0, Some(pal.s1))?; icons::draw(ui.c, "music", x + 57.0, cy + 57.0, 34.0, pal.muted)?; } }
        if !src.is_empty() {
            let st = ui.layout(&src, &Font::new(&pal.family, 10.0).semibold(), cover - 30.0)?;
            let (sw, sh) = (st.width + 14.0, st.height + 2.0);
            ui.rect(x + cover - 8.0 - sw, cy + cover - 8.0 - sh, sw, sh, sh / 2.0, cx.album.unwrap_or(Color::rgb(255, 255, 255)))?;
            ui.c.text(&st, x + cover - 1.0 - sw, cy + cover - 7.0 - sh, Color::rgb(17, 17, 17));
        }
        Ok(())
    })?;
    let ix = x + cover + 18.0;
    let iw = player_w - cover - 18.0;
    let by = if m.album.is_empty() { m.artist.clone() } else { format!("{} · {}", m.artist, m.album) };
    let th = ui.text(&m.title, &pal.display(1.45).spaced(-0.01).lines(2), ix, cy - 3.0, iw, pal.text)?;
    ui.text(&by, &pal.font(1.0), ix, cy - 3.0 + th, iw, pal.text.alpha(0.72))?;
    // from the bottom up: the controls and the volume, the times, the line you can click or drag to jump
    // (a player runs from left to right in every language)
    ui.upright(ix, iw, |ui| -> Result<()> {
        let ky = cy + cover - 42.0;
        for (on, icon, key, kx, act) in [(m.can_previous, "previous", "i.music.previous", ix - 6.0, Do::MediaPrevious), (m.can_next, "next", "i.music.next", ix + 76.0, Do::MediaNext)] {
            let f = Frame { x: kx, y: ky + 5.0, w: 32.0, h: 32.0 };
            if on && ui.hovered(f) { ui.c.circle(kx + 16.0, ky + 21.0, 16.0, pal.s2); }
            icons::draw(ui.c, icon, kx + 7.5, ky + 12.5, 17.0, pal.text.alpha(if on { 1.0 } else { 0.4 }))?;
            if on { ui.hit(f, Action::Do(act), &t(key, &[]), Role::Button)?; }
        }
        round(ui, m.playing, &t(if m.playing { "i.common.pause" } else { "i.common.play" }, &[]), ix + 30.0, ky, 42.0, Action::Do(Do::MediaToggle))?;
        let vw = (iw - 112.0 - 22.0).min(66.0);
        if let Some((level, _)) = d.volume.filter(|_| vw > 30.0) {
            let vx = ix + iw - vw;
            icons::draw(ui.c, "volume", vx - 20.0, ky + 14.0, 14.0, pal.muted)?;
            ui.slider(vx, ky + 9.0, vw, level, &t("i.music.volume", &[]), &format!("{}%", (level * 100.0).round()), pal.accent, Action::Slider(SliderId::Volume))?;
        }
        let tt = ui.layout(&words::clock(pos), &pal.font(0.82), 80.0)?;
        let ty = ky - 3.0 - tt.height;
        ui.c.text(&tt, ix, ty, pal.muted);
        if m.duration_ms > 0 {
            let tt = ui.layout(&words::clock(m.duration_ms), &pal.font(0.82), 80.0)?;
            ui.c.text(&tt, ix + iw - tt.width, ty, pal.muted);
        }
        let py = ty - 18.0;
        let frac = if m.duration_ms > 0 { pos as f32 / m.duration_ms as f32 } else { 0.0 };
        let wavy = m.playing && !cx.reduced; // flat when paused
        if m.can_seek && m.duration_ms > 0 {
            ui.slider_line(ix, py, iw, frac, &t("i.music.position", &[]), &words::clock(pos), (song, song.alpha(0.3)), Action::Slider(SliderId::Seek), wavy)?;
        } else {
            ui.line(ix, py + 12.0, iw, song.alpha(0.3), wavy)?;
            ui.line(ix, py + 12.0, iw * frac, song, wavy)?;
        }
        Ok(())
    })?;
    if !d.lyrics.is_empty() { lyrics_column(ui, cx, pos, m.can_seek, x + player_w + 20.0, cy, w - player_w - 20.0, false)?; }
    Ok(cy + cover - y + 14.0)
}

/// Every line in a column that follows the song: the one sung now bright (word by word), the others fading; a click
/// jumps there. wide: the words alone.
#[allow(clippy::too_many_arguments)]
fn lyrics_column(ui: &mut Ui, cx: &mut Ctx, pos: i64, can_seek: bool, x: f32, y: f32, w: f32, wide: bool) -> Result<()> {
    let pal = ui.pal;
    let d = cx.day;
    let line = d.lyric_at(pos);
    let now = line.unwrap_or(0);
    let h = if wide { 190.0 } else { 150.0 };
    let lay = |ui: &Ui, i: usize| ui.layout(Some(d.lyrics[i].1.trim()).filter(|s| !s.is_empty()).unwrap_or("♪"),
        &pal.display(if !wide { 1.3 } else if Some(i) == line { 1.4 } else { 1.12 }).wrapped(), w - 12.0);
    const GAP: f32 = 8.0;
    // a new line: the column glides from where it was
    let shift = match cx.views.sung { Some((i, off, at)) if i < d.lyrics.len() => { let k = ((cx.t - at) / 0.5).clamp(0.0, 1.0); (i, off * (1.0 - k).powi(3)) } _ => (now, 0.0) };
    let mut off = shift.1;
    if shift.0 != now || cx.views.sung.is_none() {
        let (a, b) = (shift.0.min(now), shift.0.max(now));
        off = if b - a > 6 || cx.reduced { 0.0 } else {
            let mut way = (lay(ui, b)?.height - lay(ui, a)?.height) / 2.0;
            for i in a..b { way += lay(ui, i)?.height + GAP; }
            off + if now > shift.0 { way } else { -way }
        };
        cx.views.sung = Some((now, off, cx.t));
    }
    if off.abs() > 0.3 { cx.views.moves_until = cx.t + 0.1; }
    ui.c.push_clip(x, y, w, h);
    let drawn = (|| -> Result<()> {
        let mid = lay(ui, now)?.height;
        let start = y + (h - mid) / 2.0 + off;
        // up from the line sung now, then down
        let mut cy = start;
        let mut from = now;
        while from > 0 && cy > y { from -= 1; cy -= lay(ui, from)?.height + GAP; }
        for i in from..d.lyrics.len() {
            if cy > y + h { break }
            let tt = lay(ui, i)?;
            let f = Frame { x, y: cy - 2.0, w, h: tt.height + 4.0 };
            // toward the top and the bottom the lines fade out
            // shortcut: a whole line fades at once, a gradient mask when it shows on long wrapped lines
            let at = (cy + tt.height / 2.0 - y) / h;
            let edge = (at.min(1.0 - at) / 0.3).clamp(0.0, 1.0);
            let on = Some(i) == line;
            if can_seek && ui.hovered(f) { ui.rect(f.x, f.y, f.w, f.h, 8.0, pal.s1)?; }
            let color = pal.text.alpha(edge * if on { 1.0 } else if line.is_some_and(|l| i < l) { 0.24 } else { 0.38 });
            let faint = if on && !cx.reduced { d.sung(i, pos) } else { vec![] };
            ui.c.text_faint(&tt, x + if wide { (w - tt.width) / 2.0 } else { 6.0 }, cy, color, &faint)?;
            if can_seek && at > 0.0 && at < 1.0 { ui.hit(f, Action::Do(Do::Seek(d.lyrics[i].0)), &d.lyrics[i].1, Role::Button)?; }
            cy += tt.height + GAP;
        }
        Ok(())
    })();
    ui.c.pop_clip();
    drawn
}

/// The sound wave: bars that follow the sound's level (still when motion is reduced).
#[allow(clippy::too_many_arguments)]
pub fn wave(c: &pebble_ui::gfx::Canvas, (x, y, bars, h): (f32, f32, usize, f32), color: Color, level: f32, t: f32, reduced: bool) -> Result<()> {
    for i in 0..bars {
        let bh = bar(i, h, level, t, reduced);
        c.fill(&c.gfx.rrect(x + i as f32 * 5.0, y + (h - bh) / 2.0, 3.0, bh, 1.5, 1.5)?, color);
    }
    Ok(())
}

/// How tall the wave's bar i is.
fn bar(i: usize, h: f32, level: f32, t: f32, reduced: bool) -> f32 {
    let k = if reduced { 0.5 } else { (0.25 + 0.75 * level.clamp(0.0, 1.0)) * (0.55 + 0.45 * (t * 7.0 + i as f32 * 1.7).sin().abs()) };
    (h * k).max(3.0)
}

/// The same wave right onto the pixels, without Direct2D (see `Surface::tint`).
pub fn wave_onto(s: &mut pebble_ui::Surface, scale: f32, (x, y, bars, h): (f32, f32, usize, f32), color: Color, level: f32, t: f32, reduced: bool) {
    let width = s.width as usize;
    for i in 0..bars {
        let (cx, cy, half) = (x + i as f32 * 5.0 + 1.5, y + h / 2.0, bar(i, h, level, t, reduced) / 2.0 - 1.5);
        let px = |a: f32| (a * scale).max(0.0) as usize;
        let across = px(cx - 1.5)..(px(cx + 1.5) + 1).min(width);
        s.tint(color, (px(cy - half - 1.5)..px(cy + half + 1.5) + 1).flat_map(|py| across.clone().map(move |px| (px, py))).map(|(px, py)| {
            let (dx, dy) = ((px as f32 + 0.5) / scale - cx, (py as f32 + 0.5) / scale - cy);
            let off = dx.hypot((dy.abs() - half).max(0.0));
            (py * width + px, ((1.5 - off) * scale + 0.5).clamp(0.0, 1.0) * color.a)
        }));
    }
}

// ---------- Files ----------

fn files(ui: &mut Ui, cx: &mut Ctx, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    let d = cx.day;
    let mut hx = x;
    hx += ui.button(&t("i.files.snip", &[]), Some("snip"), hx, y + 1.0, 0.0, Style::Ghost, Action::Do(Do::Snip))? + 4.0;
    if d.drop.is_none() { hx += ui.button(&t("i.files.phone", &[]), Some("phone"), hx, y + 1.0, 0.0, Style::Ghost, Action::Do(Do::DropStart))? + 4.0; }
    if !d.shelf.is_empty() { ui.button(&t("i.files.clearAll", &[]), Some("trash"), hx, y + 1.0, 0.0, Style::Ghost, Action::Do(Do::ShelfClear))?; }
    let mut cy = y + 38.0;
    if let Some(dr) = &d.drop { cy += phone_drop(ui, dr, x, cy, w, cx.now, cx.t, cx.reduced)? + 12.0; }
    if d.shelf.is_empty() {
        // the drop zone
        let h = 120.0;
        let p = ui.c.gfx.rrect(x + 0.75, cy + 0.75, w - 1.5, h - 1.5, 14.0, 14.0)?;
        ui.c.stroke_dashed(&p, pal.stroke.mix(pal.text, 0.12), 1.5, 4.5, 5.0, 0.0)?;
        icons::draw(ui.c, "download", x + w / 2.0 - 11.0, cy + 20.0, 22.0, pal.muted)?;
        let tt = ui.layout(&t("i.files.dropTitle", &[]), &pal.font(1.0).semibold(), w)?;
        ui.c.text(&tt, x + (w - tt.width) / 2.0, cy + 52.0, pal.text);
        let st = ui.layout(&t("i.files.dropSub", &[]), &pal.font(0.86).lines(2), w * 0.8)?;
        ui.c.text(&st, x + (w - st.width) / 2.0, cy + 76.0, pal.muted);
        return Ok(cy + h - y + 10.0);
    }
    let (fw, fh, gap) = (112.0, 104.0, 8.0);
    let per_row = ((w + gap) / (fw + gap)).floor().max(1.0) as usize;
    // two rows show; more scroll
    let (top, scroll) = (cy, cx.page.scroll);
    let first = list_begin(ui, x, top, w, 2.0 * (fh + gap));
    let drawn = (|| -> Result<f32> {
    for (i, f) in d.shelf.iter().enumerate() {
        let (fx, fy) = (x + (i % per_row) as f32 * (fw + gap), top - scroll + (i / per_row) as f32 * (fh + gap));
        let frame = Frame { x: fx, y: fy, w: fw, h: fh };
        let hover = ui.hovered(frame);
        ui.card(frame, 18.0, hover)?;
        match &f.icon {
            Some(img) => ui.c.image(img, fx + fw / 2.0 - 20.0, fy + 10.0, 40.0, 40.0, 6.0, 1.0)?,
            None => {
                icons::draw(ui.c, "read", fx + fw / 2.0 - 13.0, fy + 12.0, 26.0, pal.muted)?;
                let ext = f.name.rsplit_once('.').map(|(_, e)| e.to_uppercase()).filter(|e| e.len() <= 5).unwrap_or_default();
                if !ext.is_empty() { let et = ui.layout(&ext, &pal.font(0.62).bold(), 50.0)?; ui.c.text(&et, fx + (fw - et.width) / 2.0, fy + 40.0, pal.text); }
            }
        }
        let nt = ui.layout(&f.name, &pal.font(0.82), fw - 14.0)?;
        ui.c.text(&nt, fx + (fw - nt.width) / 2.0, fy + 58.0, pal.text);
        let st = ui.layout(&size(f.size), &pal.font(0.74), fw)?;
        ui.c.text(&st, fx + (fw - st.width) / 2.0, fy + 78.0, pal.muted);
        // the file itself: a click opens it, a drag takes it into any app
        ui.hit(frame, Action::Do(Do::ShelfOpen(f.path.clone())), &f.name, Role::Button)?;
        if hover {
            ui.icon_button("folder", &t("i.files.reveal", &[]), fx + 4.0, fy + 4.0, 24.0, Style::Normal, Action::Do(Do::ShelfReveal(f.path.clone())))?;
            ui.icon_button("close", &t("i.files.remove", &[]), fx + fw - 28.0, fy + 4.0, 24.0, Style::Normal, Action::Do(Do::ShelfRemove(f.path.clone())))?;
        }
    }
    Ok(top - scroll + d.shelf.len().div_ceil(per_row) as f32 * (fh + gap))
    })();
    cy += list_end(ui, cx.page, drawn, x, top, w, 2.0 * (fh + gap), first)?;
    Ok(cy - y + 4.0)
}

/// The phone drop: the QR code (soft radar rings while it waits), what to do, and Stop.
#[allow(clippy::too_many_arguments)]
fn phone_drop(ui: &mut Ui, dr: &crate::day::PhoneDrop, x: f32, y: f32, w: f32, now: i64, secs: f32, reduced: bool) -> Result<f32> {
    let pal = ui.pal;
    let q = 150.0;
    if !dr.connected && !reduced {
        for k in [0.0, 1.4] {
            let g = ((secs + k) % 2.8) / 2.8;
            let grow = 2.0 + g * 14.0;
            let p = ui.c.gfx.rrect(x - grow, y - grow, q + 2.0 * grow, q + 2.0 * grow, 18.0 + grow, 18.0 + grow)?;
            ui.c.stroke(&p, pal.running.alpha(1.0 - g), 2.0);
        }
    }
    ui.rect(x, y, q, q, 16.0, Color::rgb(255, 255, 255))?;
    let n = dr.qr.len().max(1) as f32;
    let cell = 134.0 / n;
    ui.upright(x, q, |ui| -> Result<()> {
        for (r, row) in dr.qr.iter().enumerate() {
            for (c, on) in row.iter().enumerate() {
                if *on { ui.rect(x + 8.0 + c as f32 * cell, y + 8.0 + r as f32 * cell, cell + 0.3, cell + 0.3, 0.0, Color::rgb(0, 0, 0))?; }
            }
        }
        Ok(())
    })?;
    if dr.connected {
        ui.c.circle(x + q - 14.0, y + 14.0, 12.0, pal.done);
        icons::draw(ui.c, "check", x + q - 23.0, y + 5.0, 18.0, Color::rgb(255, 255, 255))?;
    }
    let (tx, tw) = (x + q + 18.0, w - q - 18.0);
    let mut ty = y;
    if dr.help {
        ty += ui.text(&t("i.files.helpTitle", &[]), &pal.font(1.0).semibold(), tx, ty, tw, pal.text)? + 6.0;
        for (i, k) in ["wifi", "vpn", "android", "iphone", "firewall", "router", "again"].iter().enumerate() {
            ty += ui.text(&format!("{}. {}", i + 1, t(&format!("i.files.help.{k}"), &[])), &pal.font(0.82).wrapped(), tx, ty, tw, pal.muted)? + 3.0;
        }
        ty += 4.0;
        ty += ui.button(&t("i.common.close", &[]), None, tx, ty, 0.0, Style::Normal, Action::Do(Do::DropHelp)).map(|_| 30.0)?;
        return Ok((ty - y).max(q));
    }
    let title = t(if dr.connected { "i.files.connected" } else { "i.files.scan" }, &[]);
    ty += ui.text(&title, &pal.font(1.0).semibold(), tx, ty, tw, pal.text)? + 6.0;
    ty += ui.text(&t("i.files.how", &[]), &pal.font(0.86).wrapped(), tx, ty, tw, pal.muted)? + 8.0;
    if let (Some(b), false) = (dr.blocked, dr.connected) {
        let warn = t(if b == "public" { "i.files.public" } else { "i.files.firewall" }, &[]);
        ty += ui.text(&warn, &pal.font(0.86).wrapped(), tx, ty, tw, pal.question)? + 4.0;
        let (label, act) = if b == "public" { (t("i.files.makePrivate", &[]), Do::DropNetwork) } else { (t("i.files.allow", &[]), Do::DropAllow) };
        ui.button(&label, None, tx, ty, 0.0, Style::Normal, Action::Do(act))?;
        ty += 36.0;
    }
    let mut bx = tx;
    bx += ui.button(&t("i.common.stop", &[]), None, bx, ty, 0.0, Style::Normal, Action::Do(Do::DropStop))? + 6.0;
    ui.button(&t("i.files.notWorking", &[]), None, bx, ty, 0.0, Style::Ghost, Action::Do(Do::DropHelp))?;
    ty += 36.0;
    let mins = ((dr.expires_at_ms - now) as f64 / 60_000.0).round().max(1.0) as i64;
    let mut line = t("i.files.stops", &[("n", &mins.to_string())]);
    if dr.received > 0 { line = format!("{} · {line}", t("i.files.received", &[("n", &dr.received.to_string())])); }
    ty += ui.text(&line, &pal.font(0.8), tx, ty, tw, pal.muted)?;
    Ok((ty - y).max(q))
}

fn size(b: u64) -> String { if b > 1_048_576 { format!("{:.1} MB", b as f64 / 1_048_576.0) } else { format!("{} KB", (b / 1024).max(1)) } }

// ---------- Clipboard ----------

fn clipboard(ui: &mut Ui, cx: &mut Ctx, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    let d = cx.day;
    let hx = x;
    if !d.clips.is_empty() && d.clipboard_on { ui.button(&t("i.common.clear", &[]), Some("trash"), hx, y + 1.0, 0.0, Style::Ghost, Action::Do(Do::ClipClear))?; }
    if d.clips.iter().any(|c| c.text.is_none()) {
        let k = cx.views.clip_kind;
        let items: Vec<(String, bool, Action)> = [(0u8, "i.clip.all"), (1, "i.clip.text"), (2, "i.clip.pictures")].iter()
            .map(|(i, key)| (t(key, &[]), k == *i, Action::View(View::ClipKind(*i)))).collect();
        let sw: f32 = items.iter().map(|(l, _, _)| ui.layout(l, &pal.font(0.86), 200.0).map_or(60.0, |t| t.width + 20.0)).sum::<f32>() + 4.0;
        ui.segmented(x + w - sw, y, &items)?;
    }
    let cy = y + 38.0;
    if !d.clipboard_on {
        let h = empty(ui, "clipboard", &t("i.clip.off", &[]), x, cy, w)?;
        let label = t("i.chat.openSettings", &[]);
        let bw = ui.layout(&label, &pal.font(0.93), 220.0)?.width + 16.0;
        ui.button(&label, None, x + (w - bw) / 2.0, cy + h - 6.0, bw, Style::Ghost, Action::Do(Do::Settings("extras")))?;
        return Ok(cy + h + 30.0 - y);
    }
    if d.clips.is_empty() { return Ok(cy - y + empty(ui, "clipboard", &t("i.clip.empty", &[]), x, cy, w)?) }
    // the filter counts only while its switcher shows: the last picture gone, everything shows again
    let kind = if d.clips.iter().any(|c| c.text.is_none()) { cx.views.clip_kind } else { 0 };
    let shown = d.clips.iter().filter(|c| kind == 0 || (kind == 2) == c.text.is_none());
    // about seven show; more scroll
    let (top, scroll) = (cy, cx.page.scroll);
    let first = list_begin(ui, x, top, w, 280.0);
    let drawn = (|| -> Result<f32> {
    let mut cy = top - scroll;
    for c in shown {
        let rh = if c.thumb.is_some() { 44.0 } else { 34.0 };
        let f = Frame { x, y: cy, w: w - 64.0, h: rh };
        pal.sheet(ui.c, Frame { x, y: cy, w, h: rh }, 12.0, ui.hovered(f).then_some(pal.s1))?;
        let mut tx = x + 12.0;
        if let Some(img) = &c.thumb { ui.c.image(img, tx, cy + 5.0, 34.0, 34.0, 6.0, 1.0)?; tx += 44.0; }
        let text = c.text.clone().unwrap_or_else(|| format!("{} · {}", t("i.clip.picture", &[]), c.size));
        let copied = cx.views.copied.is_some_and(|(id, until)| id == c.id && cx.t < until);
        let when = if copied { t("i.clip.copied", &[]) } else { words::ago(c.at, cx.now) };
        let wt = ui.layout(&when, &pal.font(0.8), 120.0)?;
        ui.text(&text.replace('\n', " ⏎ "), &pal.font(0.92), tx, cy + (rh - pal.size * 0.92 * 1.33) / 2.0, x + w - 64.0 - wt.width - 14.0 - tx, if c.text.is_some() { pal.text } else { pal.muted })?;
        ui.c.text(&wt, x + w - 64.0 - wt.width - 6.0, cy + (rh - wt.height) / 2.0, if copied { pal.done } else { pal.muted });
        ui.hit(f, Action::Do(Do::ClipCopy(c.id)), &format!("{} · {}", t("i.clip.again", &[]), text), Role::Button)?;
        let pin = t(if c.pinned { "i.clip.unpin" } else { "i.clip.pin" }, &[]);
        ui.icon_button("pin", &pin, x + w - 58.0, cy + (rh - 26.0) / 2.0, 26.0, if c.pinned { Style::On } else { Style::Ghost }, Action::Do(Do::ClipPin(c.id)))?;
        ui.toggled(c.pinned);
        ui.icon_button("close", &t("i.clip.remove", &[]), x + w - 30.0, cy + (rh - 26.0) / 2.0, 26.0, Style::Ghost, Action::Do(Do::ClipRemove(c.id)))?;
        cy += rh + 4.0;
    }
    Ok(cy)
    })();
    let cy = top + list_end(ui, cx.page, drawn, x, top, w, 280.0, first)?;
    Ok(cy - y + 4.0)
}

// ---------- Notes and to-dos ----------

fn notes(ui: &mut Ui, cx: &mut Ctx, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    let d = cx.day;
    let mut hx = x;
    let (done, total) = d.tasks_today();
    let todo_label = if total > 0 { format!("{} · {done}/{total}", t("i.todo.title", &[])) } else { t("i.todo.title", &[]) };
    let todo = cx.views.todo;
    hx += ui.segmented(hx, y, &[(t("i.page.notes", &[]), !todo, Action::View(View::Todo(false))), (todo_label, todo, Action::View(View::Todo(true)))])? + 8.0;
    let current = cx.views.note.clone().filter(|id| d.notes.iter().any(|n| &n.id == id)).or_else(|| d.notes.first().map(|n| n.id.clone()));
    if !todo {
        hx += ui.button(&t("i.common.new", &[]), Some("plus"), hx, y + 1.0, 0.0, Style::Ghost, Action::Do(Do::NoteNew))? + 4.0;
        if let Some(id) = &current { ui.button(&t("i.common.delete", &[]), Some("trash"), hx, y + 1.0, 0.0, Style::Ghost, Action::Do(Do::NoteDelete(id.clone())))?; }
    }
    let cy = y + 38.0;
    if todo { return tasks(ui, cx, x, cy, w).map(|b| b - y) }
    if d.notes.is_empty() { return Ok(cy - y + empty(ui, "notes", &t("i.notes.none", &[]), x, cy, w)?) }
    // the list on the left, the note on the right
    let (lw, h) = (190.0, 230.0);
    let scroll = cx.page.scroll;
    let first = list_begin(ui, x, cy, lw, h);
    let drawn = (|| -> Result<f32> {
    let mut ly = cy - scroll;
    for n in d.notes.iter() {
        let on = Some(&n.id) == current.as_ref();
        let f = Frame { x, y: ly, w: lw, h: 36.0 };
        if on { ui.card(f, 10.0, false)?; } else if ui.hovered(f) { ui.rect(x, ly, lw, 36.0, 10.0, pal.s1)?; }
        let title = n.text.lines().next().map(str::trim).filter(|s| !s.is_empty()).map_or_else(|| t("i.notes.untitled", &[]), String::from);
        ui.text(&title, &pal.font(0.9), x + 10.0, ly + 3.0, lw - 20.0, pal.text)?;
        ui.text(&words::ago(n.at, cx.now), &pal.font(0.72), x + 10.0, ly + 20.0, lw - 20.0, pal.muted)?;
        ui.hit(f, Action::View(View::Note(n.id.clone())), &title, Role::Tab)?;
        ui.toggled(on);
        ly += 38.0;
    }
    Ok(ly)
    })();
    let ly = cy + list_end(ui, cx.page, drawn, x, cy, lw, h, first)?;
    if let Some(id) = current {
        // the editor holds this note; a different note replaces its text
        if cx.views.editing.as_deref() != Some(id.as_str()) {
            let text = d.notes.iter().find(|n| n.id == id).map(|n| n.text.clone()).unwrap_or_default();
            let f = cx.fields.entry(FieldId::Note).or_insert_with(|| Field::area(pal.font(1.0), "", 0.0, 0.0, 0.0, 0.0));
            f.edit = pebble_ui::edit::Edit::new(&text);
            f.edit.multiline = true;
            cx.views.editing = Some(id.clone());
        }
        text_field(ui, cx.fields, FieldId::Note, &t("i.notes.write", &[]), x + lw + 12.0, cy, w - lw - 12.0, h, true)?;
    }
    Ok(h.max(ly - cy) + cy - y + 8.0)
}

fn tasks(ui: &mut Ui, cx: &mut Ctx, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    let d = cx.day;
    // a new task: its words, a time, every day or once
    let (tw, bw) = (88.0, 32.0);
    let daily_w = ui.layout(&t("i.todo.daily", &[]), &pal.font(0.9), 200.0)?.width + 30.0;
    field(ui, cx.fields, FieldId::Task, &t("i.todo.new", &[]), x, y, w - tw - daily_w - bw - 24.0, 32.0)?;
    let mut ax = x + w - tw - daily_w - bw - 16.0;
    field(ui, cx.fields, FieldId::TaskTime, "--:--", ax, y, tw, 32.0)?;
    ax += tw + 8.0;
    ui.checkbox(ax, y + 5.0, cx.views.daily, &t("i.todo.daily", &[]), Action::View(View::Daily))?;
    ui.icon_button("plus", &t("i.todo.add", &[]), x + w - bw, y, bw, Style::Likely, Action::View(View::Minutes(-1)))?;
    let mut cy = y + 42.0;
    if d.tasks.is_empty() { return Ok(cy + empty(ui, "check", &t("i.todo.none", &[]), x, cy, w)?) }
    // seven show; more scroll
    let (top, scroll) = (cy, cx.page.scroll);
    let first = list_begin(ui, x, top, w, 7.0 * 32.0);
    let drawn = (|| -> Result<f32> {
    for (i, task) in d.tasks.iter().enumerate() {
        // when one leaves or is done, the others close the gap
        let ty = top - scroll + ui.glide.to(&format!("task {}", task.id), i as f32 * 32.0, FAST);
        let row = Frame { x, y: ty, w: w - 32.0, h: 30.0 };
        if ui.hovered(row) { ui.rect(x, ty, w, 30.0, 10.0, pal.s1)?; }
        ui.tick_box(x + 6.0, ty + 6.0, task.done, ui.hovered(row), &format!("tick {}", task.id))?;
        let mut right = x + w - 36.0;
        if let Some(due) = task.due.filter(|_| !task.done) {
            let mut when = pebble_core::time::clock_time(due);
            if task.daily { when += &format!(" · {}", t("i.todo.everyDay", &[])); }
            let wt = ui.layout(&when, &pal.font(0.8), 200.0)?;
            right -= wt.width;
            ui.c.text(&wt, right, ty + 15.0 - wt.height / 2.0, pal.accent_text);
        }
        // done: a line draws itself through the words
        let done = ui.glide.to(&format!("line {}", task.id), if task.done { 1.0 } else { 0.0 }, FAST);
        let tl = ui.layout(&task.text, &pal.font(1.0), right - 10.0 - (x + 34.0))?;
        ui.c.text(&tl, x + 34.0, ty + 15.0 - tl.height / 2.0, pal.text.mix(pal.muted, done));
        if done > 0.0 { ui.rect(x + 34.0, ty + 15.5, tl.width * done, 1.0, 0.0, pal.muted)?; }
        ui.hit(row, Action::Do(Do::TaskToggle(task.id.clone())), &task.text, Role::CheckBox)?;
        ui.toggled(task.done);
        ui.icon_button("close", &t("i.common.delete", &[]), x + w - 28.0, ty + 2.0, 26.0, Style::Ghost, Action::Do(Do::TaskRemove(task.id.clone())))?;
    }
    let cy = top - scroll + d.tasks.len() as f32 * 32.0;
    Ok(cy)
    })();
    cy = top + list_end(ui, cx.page, drawn, x, top, w, 7.0 * 32.0, first)?;
    Ok(cy + 4.0)
}

// ---------- Focus ----------

fn focus(ui: &mut Ui, cx: &mut Ctx, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    let d = cx.day;
    let (x, cy) = (x + 10.0, y + 14.0);
    // the dial: sixty marks that go out one by one, the time left in the middle
    let minutes = if cx.views.minutes > 0 { cx.views.minutes } else { 25 };
    let left = d.focus.as_ref().map_or(minutes * 60, |f| f.left_s);
    let lit = d.focus.as_ref().map_or(60, |f| ((left * 60 + f.total_s - 1) / f.total_s.max(1)).clamp(0, 60)) as usize;
    let k = 168.0 / 160.0;
    let (dx, dy) = (x + 84.0, cy + 84.0);
    let marks = |ui: &Ui, from: usize, to: usize, color: Color, width: f32| -> Result<()> {
        if from >= to { return Ok(()) }
        let mut b = ui.c.gfx.path()?;
        for i in from..to {
            let (s, c) = (i as f32 / 60.0 * std::f32::consts::TAU).sin_cos();
            b.move_to(dx + 75.0 * k * s, dy - 75.0 * k * c);
            b.line_to(dx + 64.0 * k * s, dy - 64.0 * k * c);
        }
        ui.c.stroke_round(&b.finish()?, color, width * k)
    };
    let head = usize::from(d.focus.is_some()).min(lit);
    ui.upright(x, 168.0, |ui| -> Result<()> {
        marks(ui, lit, 60, pal.s3, 2.6)?;
        marks(ui, 0, lit - head, pal.accent_text, 2.6)?;
        marks(ui, lit - head, lit, pal.text, 4.0)
    })?;
    let tt = ui.layout(&words::clock(left * 1000), &pal.display(if left >= 3600 { 2.2 } else { 3.0 }).spaced(-0.03), 150.0)?;
    ui.c.text(&tt, dx - tt.width / 2.0, dy - tt.height / 2.0, pal.text);

    // beside it, in the middle: drawn once to know how high it is (it only changes with what it says)
    let sx = x + 198.0;
    let sw = w - 218.0;
    let side_h: f32 = match (&d.focus, &d.focus_done) {
        (None, Some(n)) => 26.0 + if n.today > 0 { 28.0 } else { 0.0 } + 40.0,
        (Some(f), _) => 34.0 + if f.on_break { 0.0 } else { 84.0 } + 40.0,
        _ => 40.0 + 40.0 + 40.0,
    } + 34.0;
    let mut sy = cy + ((168.0 - side_h) / 2.0).max(-6.0);
    let title = pal.display(1.45);
    if let (None, Some(n)) = (&d.focus, &d.focus_done) {
        ui.text(&t(if n.was_break { "i.focus.breakOver" } else { "i.focus.roundDone" }, &[]), &title, sx, sy, sw, pal.text)?;
        sy += 30.0;
        if n.today > 0 { ui.text(&t("i.focus.today", &[("n", &n.today.to_string())]), &pal.font(1.0), sx, sy, sw, pal.muted)?; sy += 28.0; }
        let another = t("i.focus.another", &[("n", &(n.round_s / 60).to_string())]);
        let bw = ui.button(&another, None, sx, sy, 0.0, Style::Likely, Action::Do(Do::FocusStart { seconds: n.round_s, on_break: false }))?;
        if !n.was_break {
            let (key, min) = if n.long_break_due { ("i.focus.longBreak", 15) } else { ("i.focus.break", 5) };
            ui.button(&t(key, &[]), None, sx + bw + 8.0, sy, 0.0, Style::Normal, Action::Do(Do::FocusStart { seconds: min * 60, on_break: true }))?;
        }
        sy += 40.0;
    } else if let Some(f) = &d.focus {
        let status = if f.on_break { t("i.focus.onBreak", &[]) } else if f.paused { t("i.focus.paused", &[]) } else { t("i.focus.roundOf", &[("n", &(f.round + 1).to_string()), ("total", &f.rounds.to_string())]) };
        ui.text(&status, &title, sx, sy, sw, pal.text)?;
        sy += 34.0;
        if !f.on_break { stones(ui, f.round as usize, sx, sy)?; sy += 84.0; }
        let bw = if f.paused { ui.button(&t("i.common.resume", &[]), None, sx, sy, 0.0, Style::Likely, Action::Do(Do::FocusResume))? }
            else { ui.button(&t("i.common.pause", &[]), None, sx, sy, 0.0, Style::Normal, Action::Do(Do::FocusPause))? };
        ui.button(&t("i.common.stop", &[]), None, sx + bw + 8.0, sy + 3.0, 0.0, Style::Ghost, Action::Do(Do::FocusStop))?;
        sy += 40.0;
    } else {
        let mut px = sx;
        for p in [5, 15, 25, 45, 60] {
            px += ui.button(&t("i.focus.min", &[("n", &p.to_string())]), None, px, sy, 0.0, if minutes == p { Style::Likely } else { Style::Normal }, Action::View(View::Minutes(p)))? + 6.0;
            ui.toggled(minutes == p);
        }
        sy += 40.0;
        let or = ui.layout(&t("i.focus.or", &[]), &pal.font(1.0), 80.0)?;
        ui.c.text(&or, sx, sy + 6.0, pal.muted);
        field(ui, cx.fields, FieldId::Minutes, &minutes.to_string(), sx + or.width + 8.0, sy, 64.0, 30.0)?;
        ui.text(&t("i.focus.minutes", &[]), &pal.font(1.0), sx + or.width + 80.0, sy + 6.0, 120.0, pal.muted)?;
        sy += 40.0;
        ui.button(&t("i.focus.startFor", &[("n", &minutes.to_string())]), None, sx, sy, 0.0, Style::Likely, Action::Do(Do::FocusStart { seconds: minutes * 60, on_break: false }))?;
        sy += 40.0;
    }
    // a sound while the round runs (made by Pebble; it stops on breaks)
    let st = ui.layout(&t("i.focus.sound", &[]), &pal.font(0.86), 120.0)?;
    ui.c.text(&st, sx, sy + (26.0 - st.height) / 2.0, pal.muted);
    let items: Vec<(String, bool, Action)> = ["off", "rain", "deep", "waves"].iter()
        .map(|k| (t(&format!("i.focus.sound.{k}"), &[]), d.focus_sound == *k, Action::Do(Do::FocusSound(k.to_string())))).collect();
    ui.segmented(sx + st.width + 10.0, sy, &items)?;
    Ok((sy + 26.0).max(cy + 168.0) - y + 14.0)
}

/// The cycle: a stone for each finished round, this round's one waiting on top (108×74).
fn stones(ui: &mut Ui, done: usize, x: f32, y: f32) -> Result<()> {
    // from the bottom up: middle, height, half width, half height
    const STONES: [(f32, f32, f32, f32); 4] = [(46.0, 54.0, 42.0, 11.0), (49.0, 35.0, 31.0, 9.5), (46.0, 18.5, 21.0, 7.5), (48.0, 5.5, 12.0, 5.0)];
    let pal = ui.pal;
    for (i, (cx, cy, rx, ry)) in STONES.into_iter().enumerate() {
        let k = 108.0 / 96.0;
        let mut b = ui.c.gfx.path()?;
        b.arc(x + cx * k, y + cy * k, rx * k, ry * k, 0.0, std::f32::consts::TAU);
        b.close();
        let p = b.finish()?;
        if i < done { ui.c.fill(&p, pal.text.mix(pal.accent, if i % 2 == 1 { 0.36 } else { 0.6 })); }
        else { ui.c.stroke_dash_flat(&p, if i == done { pal.accent_text } else { pal.text.alpha(0.26) }, 1.3 * k, 3.0 * k, 3.0 * k, 0.0)?; }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn sizes_read_like_pebble() {
        assert_eq!(super::size(10), "1 KB");
        assert_eq!(super::size(2048), "2 KB");
        assert_eq!(super::size(3 * 1_048_576 + 1), "3.0 MB");
        assert_eq!(super::span(30), "1 min");
        assert_eq!(super::span(3_700), "1 h 2 min");
    }

    #[test]
    fn hidden_pages_leave_the_row() {
        use crate::day::PageId::*;
        let hidden = ["music".to_string(), "notes".into(), "home".into()];
        assert_eq!(super::shown_pages(Agents, &hidden), [Home, Agents, Chat, Files, Clipboard, Focus, Widgets]);
        assert!(super::shown_pages(Music, &hidden).contains(&Music)); // the current page stays
    }
}
