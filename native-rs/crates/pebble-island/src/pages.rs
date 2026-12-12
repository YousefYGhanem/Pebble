// The open island's page row (PageNav.svelte) and the day's pages: Home, Music, Files, Clipboard, Notes and Focus
// (HomePage.svelte, MusicPage.svelte, …). They draw `Day` and send back `Do`; what a page itself remembers (Player or
// Lyrics, which note, the clipboard filter) is `Views`.
use crate::agents::{field, text_field};
use crate::day::{Day, Do, PageId, Power, View, Views};
use crate::icons;
use crate::ui::{Action, FieldId, SliderId, Style, Ui};
use crate::words;
use pebble_core::t;
use pebble_state::{Session, Status};
use pebble_ui::a11y::Role;
use pebble_ui::field::Field;
use pebble_ui::layout::Frame;
use pebble_ui::Color;
use std::collections::HashMap;
use windows::core::Result;

const PAD: f32 = 18.0;
/// Pip's corner at the top right
const PIP_ROOM: f32 = 62.0;
/// where a page's own content starts, under the page row
pub const TOP: f32 = 46.0;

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
}

/// A list that scrolls in a fixed height (wheel, thin bar), as the agents' questions do. Call `list_begin`, draw the
/// rows from `top - scroll` and hand where they ended to `list_end`; it returns the height shown.
fn list_begin(ui: &mut Ui, x: f32, top: f32, w: f32, h: f32) -> usize {
    ui.c.push_clip(x - 6.0, top, w + 12.0, h);
    ui.hits.len()
}
#[allow(clippy::too_many_arguments)]
fn list_end(ui: &mut Ui, page: &mut crate::agents::Page, drawn: Result<f32>, x: f32, top: f32, w: f32, h: f32, first_hit: usize) -> Result<f32> {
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

/// The page row: an icon per page, the current one an accent pill with its name. Returns its height.
/// hidden: pages you hid in Settings (`island.hiddenPages`; the current page always shows).
pub fn nav(ui: &mut Ui, x: f32, y: f32, w: f32, page: PageId, badges: &[PageId], hidden: &[String]) -> Result<f32> {
    let pal = ui.pal;
    let pages = shown_pages(page, hidden);
    let font = pal.font(0.86).semibold();
    let widths: Vec<f32> = pages.iter().map(|p| -> Result<f32> {
        Ok(if *p == page { ui.layout(&t(&format!("i.page.{}", p.key()), &[]), &font, 160.0)?.width + 15.0 + 28.0 } else { 32.0 })
    }).collect::<Result<_>>()?;
    let total: f32 = widths.iter().sum::<f32>() + 4.0 * (widths.len() as f32 - 1.0) + 24.0;
    // centred in the room left of Pip's corner
    let mut cx = x + PAD + ((w - 2.0 * PAD - PIP_ROOM) - total).max(0.0) / 2.0;
    for (p, bw) in pages.iter().zip(widths) {
        if p.group_start() { cx += 12.0; }
        let f = Frame { x: cx, y, w: bw, h: 28.0 };
        let name = t(&format!("i.page.{}", p.key()), &[]);
        let on = *p == page;
        let hover = ui.hovered(f);
        if on { ui.rect(f.x, f.y, f.w, f.h, 14.0, pal.accent)?; } else if hover { ui.rect(f.x, f.y, f.w, f.h, 14.0, pal.s1)?; }
        let fg = if on { pal.on_accent } else if hover { pal.text } else { pal.muted };
        icons::draw(ui.c, p.icon(), cx + if on { 10.0 } else { 8.5 }, y + 6.5, 15.0, fg)?;
        if on {
            let tt = ui.layout(&name, &font, 160.0)?;
            ui.c.text(&tt, cx + 31.0, y + (28.0 - tt.height) / 2.0, fg);
        }
        if badges.contains(p) { ui.c.circle(cx + bw - 7.0, y + 6.0, 3.0, pal.question); }
        let label = if badges.contains(p) { format!("{name} · {}", t("i.page.attention", &[])) } else { name };
        ui.hit(f, Action::Page(*p), &label, Role::Tab)?;
        ui.toggled(on);
        cx += bw + 4.0;
    }
    Ok(36.0)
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
            head(ui, &t("i.page.widgets", &[]), x0, y)?;
            34.0 + crate::widgets::page(ui, &cx.day.widgets, &cx.day.trouble, x0, y + 34.0, inner)?
        }
        PageId::Agents => 0.0,
    };
    if let Some(tip @ ("tuck" | "drop")) = cx.views.tip {
        // a once-only tip and "Got it"
        let pal = ui.pal;
        let by = y + h + 4.0;
        let label = t("i.tip.ok", &[]);
        let bw = ui.layout(&label, &pal.font(0.93).semibold(), 200.0)?.width + 30.0;
        ui.rect(x0, by, inner, 34.0, 17.0, pal.s2)?;
        ui.text(&t(&format!("i.tip.{tip}"), &[]), &pal.font(0.86), x0 + 14.0, by + 9.0, inner - bw - 28.0, pal.text)?;
        ui.button(&label, None, x0 + inner - bw - 4.0, by + 2.0, bw, Style::Normal, Action::View(View::TipOk))?;
        h += 42.0;
    }
    if let Some(msg) = &cx.day.undo {
        // an undo offer: what just happened, and Undo
        let pal = ui.pal;
        let by = y + h + 4.0;
        ui.rect(x0, by, inner, 34.0, 17.0, pal.s2)?;
        ui.text(msg, &pal.font(0.9), x0 + 14.0, by + 8.0, inner - 120.0, pal.text)?;
        let label = t("i.common.undo", &[]);
        let bw = ui.layout(&label, &pal.font(0.93).semibold(), 200.0)?.width + 30.0;
        ui.button(&label, None, x0 + inner - bw - 4.0, by + 2.0, bw, Style::Likely, Action::Do(Do::Undo))?;
        h += 42.0;
    }
    Ok(h)
}

fn head(ui: &mut Ui, title: &str, x: f32, y: f32) -> Result<f32> {
    let pal = ui.pal;
    let tt = ui.layout(title, &pal.font(1.05).bold(), 240.0)?;
    ui.c.text(&tt, x, y + (26.0 - tt.height) / 2.0, pal.text);
    Ok(tt.width + 14.0)
}

fn empty(ui: &mut Ui, icon: &str, text: &str, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    icons::draw(ui.c, icon, x + w / 2.0 - 14.0, y + 18.0, 28.0, pal.muted)?;
    let th = ui.layout(text, &pal.font(0.95).lines(3), w * 0.7)?;
    ui.c.text(&th, x + (w - th.width) / 2.0, y + 58.0, pal.muted);
    Ok(58.0 + th.height + 18.0)
}

fn span(s: u64) -> String {
    if s >= 3600 { t("i.day.h", &[("h", &(s / 3600).to_string()), ("m", &((s % 3600 + 30) / 60).to_string())]) } else { t("i.day.m", &[("m", &(s / 60).max(1).to_string())]) }
}

// ---------- Home ----------

fn home(ui: &mut Ui, cx: &mut Ctx, x: f32, y: f32, w: f32, sessions: &[Session]) -> Result<f32> {
    let pal = ui.pal;
    let d = cx.day;
    // the date and time; Wi-Fi, Bluetooth and Settings
    let big = ui.layout(&pebble_core::time::clock_time(cx.now), &pal.font(1.5).bold(), 200.0)?;
    ui.c.text(&big, x, y, pal.text);
    ui.text(&pebble_core::time::long_date(cx.now), &pal.font(0.95), x + big.width + 10.0, y + big.baseline - pal.size * 0.95 * 0.95, 260.0, pal.muted)?;
    let mut rx = x + w - PIP_ROOM - 32.0;
    ui.icon_button("settings", &t("i.home.settings", &[]), rx, y, 32.0, Style::Normal, Action::Do(Do::Settings("")))?;
    for (wifi, on) in [(false, d.bluetooth), (true, d.wifi)] {
        let Some(on) = on else { continue };
        rx -= 38.0;
        let label = t(if wifi { "i.home.wifi" } else { "i.home.bluetooth" }, &[]);
        ui.icon_button(if wifi { "wifi" } else { "bluetooth" }, &label, rx, y, 32.0, if on { Style::On } else { Style::Normal }, Action::Do(Do::Radio(wifi, !on)))?;
        ui.toggled(on);
    }
    if let Some(v) = &d.update {
        let label = t("i.home.update", &[("version", v)]);
        let bw = ui.layout(&label, &pal.font(0.93).semibold(), 240.0)?.width + 46.0;
        ui.button(&label, Some("download"), rx - 8.0 - bw, y + 1.0, bw, Style::Likely, Action::Do(Do::Update))?;
    }
    let mut cy = y + 44.0;

    // a tile for each part of Pebble with something going on
    let tw = (w - 3.0 * 8.0) / 4.0;
    let th = 92.0;
    let tile = |ui: &mut Ui, i: usize, icon: &str, label: &str, page: PageId| -> Result<(f32, f32)> {
        let tx = x + i as f32 * (tw + 8.0);
        let f = Frame { x: tx, y: cy, w: tw, h: th };
        ui.rect(tx, cy, tw, th, 16.0, if ui.hovered(f) { ui.pal.s2 } else { ui.pal.s1 })?;
        icons::draw(ui.c, icon, tx + 12.0, cy + 11.0, 13.0, ui.pal.muted)?;
        ui.text(label, &ui.pal.font(0.85), tx + 30.0, cy + 9.0, tw - 40.0, ui.pal.muted)?;
        ui.hit(f, Action::Page(page), label, Role::Button)?;
        Ok((tx + 12.0, cy + 34.0))
    };
    let value = |ui: &mut Ui, s: &str, x: f32, y: f32, muted: bool| ui.text(s, &ui.pal.font(1.0).semibold(), x, y, tw - 24.0, if muted { ui.pal.muted } else { ui.pal.text });
    let line = |ui: &mut Ui, s: &str, x: f32, y: f32| ui.text(s, &ui.pal.font(0.86).lines(2), x, y, tw - 24.0, ui.pal.muted);

    let (vx, vy) = tile(ui, 0, "agents", &t("i.page.agents", &[]), PageId::Agents)?;
    let busy: Vec<&Session> = sessions.iter().filter(|s| matches!(s.status, Status::Running | Status::Question)).collect();
    if let Some(b) = busy.first() {
        let h = value(ui, &t("i.home.working", &[("n", &busy.len().to_string())]), vx, vy, false)?;
        line(ui, &format!("{} · {}", b.project, words::one_line(&words::detail_text(&b.detail))), vx, vy + h + 2.0)?;
    } else if let Some(s) = sessions.first() {
        let h = value(ui, &t("i.home.allDone", &[]), vx, vy, false)?;
        line(ui, &s.project, vx, vy + h + 2.0)?;
    } else { value(ui, &t("i.home.quiet", &[]), vx, vy, true)?; }

    let (vx, vy) = tile(ui, 1, "music", &t("i.page.music", &[]), PageId::Music)?;
    if let Some(m) = d.media.as_ref().filter(|_| d.music_on) {
        let mut tx = vx;
        if let Some(img) = &d.cover { ui.c.image(img, vx, vy, 36.0, 36.0, 8.0, 1.0)?; tx += 44.0; }
        ui.text(&m.title, &pal.font(0.9).semibold(), tx, vy, tw - (tx - vx) - 24.0, pal.text)?;
        ui.text(&m.artist, &pal.font(0.84), tx, vy + 18.0, tw - (tx - vx) - 24.0, pal.muted)?;
        // its own play and pause button, next to the tile (the keyboard reaches it too)
        let bx = x + tw + 8.0 + tw - 36.0;
        let label = t(if m.playing { "i.common.pause" } else { "i.common.play" }, &[]);
        let f = Frame { x: bx, y: cy + 8.0, w: 28.0, h: 28.0 };
        ui.c.circle(bx + 14.0, cy + 22.0, 14.0, pal.text);
        icons::draw(ui.c, if m.playing { "pause" } else { "play" }, bx + 7.5, cy + 15.5, 13.0, pal.bg)?;
        ui.hit(f, Action::Do(Do::MediaToggle), &label, Role::Button)?;
    } else { value(ui, &t("i.home.nothingPlaying", &[]), vx, vy, true)?; }

    let (vx, vy) = tile(ui, 2, "focus", &t("i.page.focus", &[]), PageId::Focus)?;
    if let Some(f) = &d.focus {
        let h = value(ui, &words::clock(f.left_s * 1000), vx, vy, false)?;
        line(ui, &t(if f.paused { "i.home.paused" } else { "i.home.left" }, &[]), vx, vy + h + 2.0)?;
    } else { value(ui, &t("i.home.startTimer", &[]), vx, vy, true)?; }

    // always Files, in the same place
    let (vx, vy) = tile(ui, 3, "files", &t("i.page.files", &[]), PageId::Files)?;
    if d.shelf.is_empty() {
        let h = value(ui, &t("i.home.empty", &[]), vx, vy, true)?;
        line(ui, &t("i.home.dropHint", &[]), vx, vy + h + 2.0)?;
    } else { value(ui, &t("i.home.onShelf", &[("n", &d.shelf.len().to_string())]), vx, vy, false)?; }
    cy += th + 12.0;

    // up to four connector cards, then the accessories' batteries
    let cards: Vec<&crate::widgets::Widget> = d.widgets.iter().filter(|w| w.kind == crate::widgets::Kind::Card).take(4).collect();
    if !cards.is_empty() { cy += crate::widgets::cards(ui, &cards, x, cy, w, 4, 76.0)? + 10.0; }
    if !d.batteries.is_empty() { cy += crate::widgets::batteries(ui, &d.batteries, x, cy, w)? + 10.0; }

    // what your agents did today (yesterday's, until today has something); it opens Agents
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
        let f = Frame { x, y: cy, w, h: 36.0 };
        ui.rect(x, cy, w, f.h, 12.0, if ui.hovered(f) { pal.s2 } else { pal.s1 })?;
        icons::draw(ui.c, "agents", x + 12.0, cy + 11.5, 13.0, pal.muted)?;
        let lw = ui.layout(&label, &pal.font(0.85), w / 2.0)?.width;
        ui.text(&label, &pal.font(0.85), x + 30.0, cy + 9.5, lw + 2.0, pal.muted)?;
        ui.text(&facts.join(" · "), &pal.font(0.86), x + 42.0 + lw, cy + 9.5, w - lw - 54.0, pal.text)?;
        ui.hit(f, Action::Page(PageId::Agents), &format!("{label}: {}", facts.join(", ")), Role::Button)?;
        cy += f.h + 10.0;
    }

    // the day at a glance: prayer, screen time, water, each only when there is one
    let mut parts: Vec<(&str, String)> = vec![];
    if let Some((name, at)) = &d.prayer {
        parts.push(("moon", t("i.prayer.next", &[("name", &t(&format!("prayer.{name}"), &[])), ("time", &pebble_core::time::clock_time(*at))])));
    }
    if let Some((app, s)) = d.screen.first() { parts.push(("history", t("i.screen.today", &[("apps", &format!("{app} {}", span(*s)))]))); }
    if d.glasses > 0 { parts.push(("water", t("i.well.today", &[("n", &d.glasses.to_string())]))); }
    if !parts.is_empty() {
        let mut lx = x + 4.0;
        for (icon, s) in parts {
            icons::draw(ui.c, icon, lx, cy + 2.0, 13.0, pal.muted)?;
            let tt = ui.layout(&s, &pal.font(0.88), w / 2.0)?;
            ui.c.text(&tt, lx + 19.0, cy, pal.muted);
            lx += 19.0 + tt.width + 18.0;
        }
        cy += 24.0;
    }
    let (done, total) = d.tasks_today();
    if total > 0 {
        let mut s = t("i.todo.today", &[("done", &done.to_string()), ("total", &total.to_string())]);
        if let Some(n) = d.next_task() { s += &format!(" · {}", t("i.todo.next", &[("text", &n.text), ("time", &pebble_core::time::clock_time(n.due.unwrap_or(0)))])); }
        let f = Frame { x, y: cy - 2.0, w, h: 22.0 };
        if ui.hovered(f) { ui.rect(f.x, f.y, f.w, f.h, 8.0, pal.s1)?; }
        icons::draw(ui.c, "check", x + 4.0, cy + 2.0, 13.0, pal.text)?;
        ui.text(&s, &pal.font(0.88), x + 23.0, cy, w - 30.0, pal.text)?;
        ui.hit(f, Action::Page(PageId::Notes), &s, Role::Button)?;
        cy += 26.0;
    }

    // quick controls: what you change often, one click away
    cy += 4.0;
    let mut qx = x;
    if let Some((level, muted)) = d.volume {
        ui.icon_button(if muted { "mute" } else { "volume" }, &t(if muted { "i.quick.unmute" } else { "i.quick.mute" }, &[]), qx, cy, 28.0, Style::Normal, Action::Do(Do::Mute(!muted)))?;
        ui.toggled(muted);
        ui.slider(qx + 36.0, cy + 2.0, 110.0, level, &t("i.music.volume", &[]), &format!("{}%", (level * 100.0).round()), pal.accent, Action::Slider(SliderId::Volume))?;
        qx += 36.0 + 110.0 + 16.0;
    }
    if let Some(mic_muted) = d.mic_muted {
        let label = t(if mic_muted { "i.quick.micOn" } else { "i.quick.micOff" }, &[]);
        ui.icon_button(if mic_muted { "micoff" } else { "mic" }, &label, qx, cy, 28.0, Style::Normal, Action::Do(Do::MicToggle))?;
        ui.toggled(mic_muted);
        if mic_muted { ui.c.circle(qx + 23.0, cy + 5.0, 3.0, pal.error); }
        qx += 38.0;
    }
    if let Some(p) = d.power {
        let items: Vec<(String, bool, Action)> = Power::ALL.iter().map(|m| (t(&format!("i.quick.{}", m.key()), &[]), *m == p, Action::Do(Do::Power(*m)))).collect();
        qx += ui.segmented(qx, cy + 1.0, &items)? + 10.0;
    }
    let load = format!("{} {}% · {} {}%", t("i.home.cpuChip", &[]), d.cpu, t("i.home.ramChip", &[]), d.ram);
    let lt = ui.layout(&load, &pal.font(0.85), 220.0)?;
    if qx + lt.width < x + w { ui.c.text(&lt, x + w - lt.width, cy + (28.0 - lt.height) / 2.0, pal.muted); }
    cy += 36.0;
    Ok(cy - y)
}

// ---------- Music ----------

fn music(ui: &mut Ui, cx: &mut Ctx, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    let d = cx.day;
    let mut hx = x + head(ui, &t("i.page.music", &[]), x, y)?;
    hx += ui.button(&t("i.mixer.apps", &[]), Some("volume"), hx, y + 1.0, 0.0, if cx.views.mixer { Style::On } else { Style::Ghost }, Action::View(View::Mixer))? + 8.0;
    ui.toggled(cx.views.mixer);
    let m = d.media.as_ref();
    if m.is_some() && !d.lyrics.is_empty() && !cx.views.mixer {
        let l = cx.views.lyrics;
        ui.segmented(hx, y, &[(t("i.music.player", &[]), !l, Action::View(View::Lyrics(false))), (t("i.music.lyrics", &[]), l, Action::View(View::Lyrics(true)))])?;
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
    let pos = m.position_now(cx.now);
    let line = d.lyric_at(pos);
    if cx.views.lyrics && !d.lyrics.is_empty() {
        // the words alone, wide and big: the line sung now bright, the others fading
        cy = lyrics_column(ui, d, line, m.can_seek, x, cy, w, 7, 1.25)?;
        return Ok(cy - y + 8.0);
    }
    let player_w = if d.lyrics.is_empty() { w } else { w * 0.56 };
    // cover with the player it comes from
    let cover = 96.0;
    match &d.cover { Some(img) => ui.c.image(img, x, cy, cover, cover, 14.0, 1.0)?, None => { ui.rect(x, cy, cover, cover, 14.0, pal.s2)?; icons::draw(ui.c, "music", x + 34.0, cy + 34.0, 28.0, pal.muted)?; } }
    let src = m.source();
    if !src.is_empty() {
        let st = ui.layout(&src, &pal.font(0.72).semibold(), cover - 12.0)?;
        ui.rect(x + 6.0, cy + cover - st.height - 10.0, st.width + 10.0, st.height + 4.0, 6.0, pal.bg.alpha(0.75))?;
        ui.c.text(&st, x + 11.0, cy + cover - st.height - 8.0, pal.text);
    }
    let ix = x + cover + 16.0;
    let iw = player_w - cover - 16.0;
    let mut iy = cy + 2.0;
    iy += ui.text(&m.title, &pal.font(1.15).bold().lines(2), ix, iy, iw, pal.text)?;
    let by = if m.album.is_empty() { m.artist.clone() } else { format!("{} · {}", m.artist, m.album) };
    ui.text(&by, &pal.font(0.9), ix, iy + 2.0, iw, pal.muted)?;
    // controls, the wave while it plays, the volume
    let ky = cy + cover - 34.0;
    let mut kx = ix;
    if m.can_previous { ui.icon_button("previous", &t("i.music.previous", &[]), kx, ky, 32.0, Style::Ghost, Action::Do(Do::MediaPrevious))?; }
    kx += 36.0;
    ui.icon_button(if m.playing { "pause" } else { "play" }, &t(if m.playing { "i.common.pause" } else { "i.common.play" }, &[]), kx, ky, 34.0, Style::Normal, Action::Do(Do::MediaToggle))?;
    kx += 38.0;
    if m.can_next { ui.icon_button("next", &t("i.music.next", &[]), kx, ky, 32.0, Style::Ghost, Action::Do(Do::MediaNext))?; }
    kx += 42.0;
    if m.playing { wave(ui, kx, ky + 6.0, 7, 20.0, d.level, cx.t, cx.reduced)?; }
    kx += 7.0 * 5.0 + 12.0;
    if let Some((level, _)) = d.volume {
        let vw = (ix + iw - kx - 22.0).min(120.0);
        if vw > 40.0 {
            icons::draw(ui.c, "volume", kx, ky + 9.0, 14.0, pal.muted)?;
            ui.slider(kx + 20.0, ky + 4.0, vw, level, &t("i.music.volume", &[]), &format!("{}%", (level * 100.0).round()), pal.text, Action::Slider(SliderId::Volume))?;
        }
    }
    // the progress line you can click or drag to jump, and the times
    let py = cy + cover + 14.0;
    let frac = if m.duration_ms > 0 { pos as f32 / m.duration_ms as f32 } else { 0.0 };
    let wavy = m.playing && !cx.reduced; // flat when paused
    if m.can_seek && m.duration_ms > 0 {
        ui.slider_line(x, py, player_w, frac, &t("i.music.position", &[]), &words::clock(pos), pal.text, Action::Slider(SliderId::Seek), wavy)?;
    } else {
        ui.line(x, py + 12.0, player_w, pal.s3, wavy)?;
        ui.line(x, py + 12.0, player_w * frac, pal.text, wavy)?;
    }
    ui.text(&words::clock(pos), &pal.font(0.8), x, py + 24.0, 80.0, pal.muted)?;
    if m.duration_ms > 0 {
        let tt = ui.layout(&words::clock(m.duration_ms), &pal.font(0.8), 80.0)?;
        ui.c.text(&tt, x + player_w - tt.width, py + 24.0, pal.muted);
    }
    let bottom = py + 44.0;
    if !d.lyrics.is_empty() {
        let lx = x + player_w + 20.0;
        lyrics_column(ui, d, line, m.can_seek, lx, cy - 4.0, w - player_w - 20.0, 7, 0.95)?;
    }
    Ok(bottom - y + 6.0)
}

/// Lyrics around the line sung now; a click jumps there. Returns the bottom.
fn lyrics_column(ui: &mut Ui, d: &Day, line: Option<usize>, can_seek: bool, x: f32, y: f32, w: f32, rows: usize, em: f32) -> Result<f32> {
    let pal = ui.pal;
    let now = line.unwrap_or(0);
    let first = now.saturating_sub(rows / 2).min(d.lyrics.len().saturating_sub(rows));
    let mut cy = y;
    for (i, (at, text)) in d.lyrics.iter().enumerate().skip(first).take(rows) {
        let on = Some(i) == line;
        let font = if on { pal.font(em).bold() } else { pal.font(em) };
        let s = if text.is_empty() { "♪" } else { text };
        let tt = ui.layout(s, &font, w)?;
        let color = if on { pal.text } else if line.is_some_and(|l| i < l) { pal.muted.alpha(0.5) } else { pal.muted };
        ui.c.text(&tt, x, cy, color);
        if can_seek { ui.hit(Frame { x, y: cy, w, h: tt.height }, Action::Do(Do::Seek(*at)), s, Role::Button)?; }
        cy += tt.height + 6.0;
    }
    Ok(cy)
}

/// The sound wave: bars that follow the sound's level (still when motion is reduced).
pub fn wave(ui: &mut Ui, x: f32, y: f32, bars: usize, h: f32, level: f32, t: f32, reduced: bool) -> Result<()> {
    for i in 0..bars {
        let phase = i as f32 * 1.7;
        let k = if reduced { 0.5 } else { (0.25 + 0.75 * level.clamp(0.0, 1.0)) * (0.55 + 0.45 * (t * 7.0 + phase).sin().abs()) };
        let bh = (h * k).max(3.0);
        ui.rect(x + i as f32 * 5.0, y + (h - bh) / 2.0, 3.0, bh, 1.5, ui.pal.text)?;
    }
    Ok(())
}

// ---------- Files ----------

fn files(ui: &mut Ui, cx: &mut Ctx, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    let d = cx.day;
    let mut hx = x + head(ui, &t("i.page.files", &[]), x, y)?;
    hx += ui.button(&t("i.files.snip", &[]), Some("snip"), hx, y + 1.0, 0.0, Style::Ghost, Action::Do(Do::Snip))? + 4.0;
    if d.drop.is_none() { hx += ui.button(&t("i.files.phone", &[]), Some("phone"), hx, y + 1.0, 0.0, Style::Ghost, Action::Do(Do::DropStart))? + 4.0; }
    if !d.shelf.is_empty() { ui.button(&t("i.files.clearAll", &[]), Some("trash"), hx, y + 1.0, 0.0, Style::Ghost, Action::Do(Do::ShelfClear))?; }
    let mut cy = y + 38.0;
    if let Some(dr) = &d.drop { cy += phone_drop(ui, dr, x, cy, w, cx.now, cx.t, cx.reduced)? + 12.0; }
    if d.shelf.is_empty() {
        // the drop zone
        let h = 120.0;
        let p = ui.c.gfx.rrect(x, cy, w, h, 16.0, 16.0)?;
        ui.c.stroke(&p, pal.stroke.mix(pal.text, 0.2), 1.5);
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
        ui.rect(fx, fy, fw, fh, 14.0, if hover { pal.s2 } else { pal.s1 })?;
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
    for (r, row) in dr.qr.iter().enumerate() {
        for (c, on) in row.iter().enumerate() {
            if *on { ui.rect(x + 8.0 + c as f32 * cell, y + 8.0 + r as f32 * cell, cell + 0.3, cell + 0.3, 0.0, Color::rgb(0, 0, 0))?; }
        }
    }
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
    let hx = x + head(ui, &t("i.page.clipboard", &[]), x, y)?;
    if !d.clips.is_empty() && d.clipboard_on { ui.button(&t("i.common.clear", &[]), Some("trash"), hx, y + 1.0, 0.0, Style::Ghost, Action::Do(Do::ClipClear))?; }
    if d.clips.iter().any(|c| c.text.is_none()) {
        let k = cx.views.clip_kind;
        let items: Vec<(String, bool, Action)> = [(0u8, "i.clip.all"), (1, "i.clip.text"), (2, "i.clip.pictures")].iter()
            .map(|(i, key)| (t(key, &[]), k == *i, Action::View(View::ClipKind(*i)))).collect();
        let sw: f32 = items.iter().map(|(l, _, _)| ui.layout(l, &pal.font(0.86), 200.0).map_or(60.0, |t| t.width + 20.0)).sum::<f32>() + 4.0;
        ui.segmented(x + w - PIP_ROOM - sw, y, &items)?;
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
        ui.rect(x, cy, w, rh, 10.0, if ui.hovered(f) { pal.s2 } else { pal.s1 })?;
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
    let mut hx = x + head(ui, &t("i.page.notes", &[]), x, y)?;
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
        if on || ui.hovered(f) { ui.rect(x, ly, lw, 36.0, 10.0, if on { pal.s2 } else { pal.s1 })?; }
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
    let mut cy = top - scroll;
    for task in d.tasks.iter() {
        ui.checkbox(x + 4.0, cy + 4.0, task.done, &task.text, Action::Do(Do::TaskToggle(task.id.clone())))?;
        if let Some(due) = task.due.filter(|_| !task.done) {
            let mut when = pebble_core::time::clock_time(due);
            if task.daily { when += &format!(" · {}", t("i.todo.everyDay", &[])); }
            let wt = ui.layout(&when, &pal.font(0.8), 200.0)?;
            ui.c.text(&wt, x + w - 36.0 - wt.width, cy + 7.0, pal.muted);
        }
        ui.icon_button("close", &t("i.common.delete", &[]), x + w - 28.0, cy + 2.0, 26.0, Style::Ghost, Action::Do(Do::TaskRemove(task.id.clone())))?;
        cy += 32.0;
    }
    Ok(cy)
    })();
    cy = top + list_end(ui, cx.page, drawn, x, top, w, 7.0 * 32.0, first)?;
    Ok(cy + 4.0)
}

// ---------- Focus ----------

fn focus(ui: &mut Ui, cx: &mut Ctx, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    let d = cx.day;
    head(ui, &t("i.page.focus", &[]), x, y)?;
    let cy = y + 38.0;
    // the dial: the time left, and an arc of what's left
    let minutes = if cx.views.minutes > 0 { cx.views.minutes } else { 25 };
    let (left, progress) = match &d.focus { Some(f) => (f.left_s, f.left_s as f32 / f.total_s.max(1) as f32), None => (minutes * 60, 1.0) };
    let (dx, dy, r) = (x + 70.0, cy + 70.0, 58.0);
    let track = ui.c.gfx.path().and_then(|mut b| { b.arc(dx, dy, r, r, 0.0, std::f32::consts::TAU); b.finish() })?;
    ui.c.stroke(&track, pal.s3, 7.0);
    if progress > 0.001 {
        let a0 = -std::f32::consts::FRAC_PI_2;
        let arc = ui.c.gfx.path().and_then(|mut b| { b.arc(dx, dy, r, r, a0, a0 + std::f32::consts::TAU * progress.min(0.9999)); b.finish() })?;
        ui.c.stroke_round(&arc, if d.focus.as_ref().is_some_and(|f| f.on_break) { pal.done } else { pal.accent }, 7.0)?;
    }
    let tt = ui.layout(&words::clock(left * 1000), &pal.font(1.6).bold(), 140.0)?;
    ui.c.text(&tt, dx - tt.width / 2.0, dy - tt.height / 2.0, pal.text);

    let sx = x + 160.0;
    let sw = w - 160.0 - PIP_ROOM / 2.0;
    let mut sy = cy + 6.0;
    if let (None, Some(n)) = (&d.focus, &d.focus_done) {
        sy += ui.text(&t(if n.was_break { "i.focus.breakOver" } else { "i.focus.roundDone" }, &[]), &pal.font(1.1).bold(), sx, sy, sw, pal.text)? + 4.0;
        if n.today > 0 { sy += ui.text(&t("i.focus.today", &[("n", &n.today.to_string())]), &pal.font(0.9), sx, sy, sw, pal.muted)? + 8.0; }
        let another = t("i.focus.another", &[("n", &(n.round_s / 60).to_string())]);
        let bw = ui.button(&another, None, sx, sy, 0.0, Style::Likely, Action::Do(Do::FocusStart { seconds: n.round_s, on_break: false }))?;
        if !n.was_break {
            let (key, min) = if n.long_break_due { ("i.focus.longBreak", 15) } else { ("i.focus.break", 5) };
            ui.button(&t(key, &[]), None, sx + bw + 8.0, sy, 0.0, Style::Normal, Action::Do(Do::FocusStart { seconds: min * 60, on_break: true }))?;
        }
        sy += 40.0;
    } else if let Some(f) = &d.focus {
        let status = if f.on_break { t("i.focus.onBreak", &[]) } else if f.paused { t("i.focus.paused", &[]) } else { t("i.focus.roundOf", &[("n", &(f.round + 1).to_string()), ("total", &f.rounds.to_string())]) };
        sy += ui.text(&status, &pal.font(0.95), sx, sy, sw, pal.muted)? + 8.0;
        if !f.on_break {
            // the cycle: finished rounds full, this one filling, then the long break
            let seg = ((sw.min(300.0) - 60.0) / f.rounds.max(1) as f32 - 4.0).max(10.0);
            for i in 0..f.rounds {
                let gx = sx + i as f32 * (seg + 4.0);
                ui.rect(gx, sy, seg, 8.0, 4.0, pal.s3)?;
                let fill = if i < f.round { 1.0 } else if i == f.round { 1.0 - progress } else { 0.0 };
                if fill > 0.0 { ui.rect(gx, sy, seg * fill, 8.0, 4.0, pal.accent)?; }
            }
            ui.text(&t("i.focus.long", &[]), &pal.font(0.72), sx + f.rounds as f32 * (seg + 4.0), sy - 3.0, 60.0, pal.muted)?;
            sy += 20.0;
        }
        let bw = if f.paused { ui.button(&t("i.common.resume", &[]), None, sx, sy, 0.0, Style::Likely, Action::Do(Do::FocusResume))? }
            else { ui.button(&t("i.common.pause", &[]), None, sx, sy, 0.0, Style::Normal, Action::Do(Do::FocusPause))? };
        ui.button(&t("i.common.stop", &[]), None, sx + bw + 8.0, sy, 0.0, Style::Ghost, Action::Do(Do::FocusStop))?;
        sy += 40.0;
    } else {
        let mut px = sx;
        for p in [5, 15, 25, 45, 60] {
            px += ui.button(&t("i.focus.min", &[("n", &p.to_string())]), None, px, sy, 0.0, if minutes == p { Style::On } else { Style::Ghost }, Action::View(View::Minutes(p)))? + 4.0;
            ui.toggled(minutes == p);
        }
        sy += 32.0;
        let or = ui.layout(&t("i.focus.or", &[]), &pal.font(0.9), 80.0)?;
        ui.c.text(&or, sx, sy + 7.0, pal.muted);
        field(ui, cx.fields, FieldId::Minutes, &minutes.to_string(), sx + or.width + 8.0, sy, 64.0, 30.0)?;
        ui.text(&t("i.focus.minutes", &[]), &pal.font(0.9), sx + or.width + 80.0, sy + 7.0, 120.0, pal.muted)?;
        sy += 38.0;
        ui.button(&t("i.focus.startFor", &[("n", &minutes.to_string())]), None, sx, sy, 0.0, Style::Likely, Action::Do(Do::FocusStart { seconds: minutes * 60, on_break: false }))?;
        sy += 40.0;
    }
    // a sound while the round runs (made by Pebble; it stops on breaks)
    let st = ui.layout(&t("i.focus.sound", &[]), &pal.font(0.86), 120.0)?;
    ui.c.text(&st, sx, sy + (26.0 - st.height) / 2.0, pal.muted);
    let items: Vec<(String, bool, Action)> = ["off", "rain", "deep", "waves"].iter()
        .map(|k| (t(&format!("i.focus.sound.{k}"), &[]), d.focus_sound == *k, Action::Do(Do::FocusSound(k.to_string())))).collect();
    ui.segmented(sx + st.width + 10.0, sy, &items)?;
    sy += 36.0;
    Ok(sy.max(cy + 150.0) - y)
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
