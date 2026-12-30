// The Agents page (AgentsPage.svelte, AskView.svelte, DiffView.svelte), like a Live Activity: one tab per session.
// Left: what it does now, a live timer and the steps of this turn. Right: the code it changes, or its answer, with a
// reply box once it stopped. Questions, plans and permissions take the full width. Bottom: plan usage and context,
// and "jump to terminal". History and Usage are tabs of their own.
use crate::day::{By, Do, View, Views};
use crate::feel::ease_out;
use crate::icons;
use crate::pages::{list_begin, list_end, span};
use crate::surface::SLOW;
use crate::ui::{Action, FieldId, Pal, Style, Ui, status_mark};
use crate::words;
use pebble_core::settings::Settings;
use pebble_core::t;
use pebble_state::today::{Day, UsageWindow, cost_of, forecast, usage_now};
use pebble_state::{Agent, Ask, Diff, HistoryItem, Session, Status, Usage};
use pebble_ui::a11y::Role;
use pebble_ui::field::Field;
use pebble_ui::gfx::Font;
use pebble_ui::layout::Frame;
use pebble_ui::Color;
use std::collections::{BTreeMap, HashMap};
use windows::core::Result;

/// Which tab the page shows.
#[derive(Clone, Debug, Default)]
pub struct Page {
    pub selected: Option<String>,
    pub history: bool,
    pub usage: bool,
    /// how far the long card (an answer, a plan) is scrolled
    pub scroll: f32,
    pub(crate) scroll_max: f32,
}

impl Page {
    pub fn select(&mut self, id: &str) {
        if self.selected.as_deref() != Some(id) { self.scroll = 0.0; }
        self.selected = Some(id.into());
        self.history = false;
        self.usage = false;
    }
    pub fn toggle_history(&mut self) { self.history = !self.history; self.usage = false; self.scroll = 0.0; }
    pub fn toggle_usage(&mut self) { self.usage = !self.usage; self.history = false; self.scroll = 0.0; }
    /// The session shown: the one picked, else the busiest.
    pub fn current(&self, shown: &[Session]) -> Option<String> {
        self.selected.as_ref().filter(|id| shown.iter().any(|s| &s.id == *id)).cloned().or_else(|| shown.first().map(|s| s.id.clone()))
    }
    /// The mouse wheel over the page (app px; down is positive).
    pub fn wheel(&mut self, dy: f32) { self.scroll = (self.scroll + dy).clamp(0.0, self.scroll_max); }
}

pub struct State<'a> {
    pub page: &'a mut Page,
    pub fields: &'a mut HashMap<FieldId, Field>,
    pub picked: &'a BTreeMap<(String, usize), Vec<usize>>,
    pub views: &'a Views,
    /// the last seven days, oldest first
    pub week: &'a [(i64, Day)],
    /// the island's clock, seconds
    pub t: f32,
    pub reduced: bool,
}

const PAD: f32 = 18.0;

/// Draws the page at (x, y), w wide; returns its height.
pub fn page(ui: &mut Ui, st: &mut State, x: f32, y: f32, w: f32, shown: &[Session], usage: &[(Agent, Usage)], history: &[HistoryItem], now: i64, settings: &Settings) -> Result<f32> {
    let pal = ui.pal;
    let (x0, inner) = (x + PAD, w - 2.0 * PAD);
    let current = st.page.current(shown);
    let s = current.as_ref().and_then(|id| shown.iter().find(|s| &s.id == id));
    // header: one tab per session, History, Usage; the time; room for Pip
    let mut tx = x0;
    let tab_y = y + 10.0;
    let session_tab = !st.page.history && !st.page.usage;
    for x_ in shown {
        let on = session_tab && Some(&x_.id) == current.as_ref();
        let label_w = ui.layout(&x_.project, &pal.font(0.93), 160.0)?.width;
        let bw = label_w + 16.0 + 15.0;
        if tx + bw > x0 + inner - 200.0 { break } // shortcut: tabs that don't fit are left out (no scrolling tab row yet)
        if on { pal.card(ui.c, Frame { x: tx, y: tab_y, w: bw, h: 24.0 }, 12.0, Some(pal.s1))?; }
        status_mark(ui.c, x_.status, tx + 8.0, tab_y + 7.5, 9.0, pal)?;
        let t_ = ui.layout(&x_.project, &pal.font(0.93), 160.0)?;
        ui.c.text(&t_, tx + 23.0, tab_y + (24.0 - t_.height) / 2.0, if on { pal.text } else { pal.muted });
        ui.hit(Frame { x: tx, y: tab_y, w: bw, h: 24.0 }, Action::Tab(x_.id.clone()), &format!("{} · {}", x_.project, words::status(x_.status)), Role::Tab)?;
        tx += bw + 4.0;
    }
    tx += ui.button(&t("i.agents.history", &[]), Some("history"), tx, tab_y, 0.0, if st.page.history { Style::On } else { Style::Tab }, Action::History)? + 4.0;
    let nearest = usage.iter().flat_map(|(_, u)| limits(u, now).into_iter().map(|l| l.used)).fold(0.0, f64::max);
    let uw = ui.button(&t("i.usage.tab", &[]), Some("focus"), tx, tab_y, 0.0, if st.page.usage { Style::On } else { Style::Tab }, Action::Usage)?;
    if nearest >= 75.0 { ui.c.circle(tx + uw - 6.0, tab_y + 6.0, 3.0, tone(pal, nearest)); }
    let time = pebble_core::time::clock_time(now);
    let tt = ui.layout(&time, &pal.font(1.0), 100.0)?;
    let pip = if ui.c.turned() { 0.0 } else { 64.0 }; // his corner is the right one
    ui.c.text(&tt, x0 + inner - pip - tt.width, tab_y + (24.0 - tt.height) / 2.0, pal.muted);
    let mut cy = y + 44.0 + 6.0;

    if st.page.usage {
        cy = scrolled(ui, st, x0, cy, inner, |ui, st, y| usage_tab(ui, st.views.age(st.t, st.reduced), x0, y, inner, usage, now))?;
        return Ok(cy - y + 12.0);
    }
    if st.page.history {
        cy = scrolled(ui, st, x0, cy, inner, |ui, st, y| history_tab(ui, st, x0, y, inner, history, now))?;
        return Ok(cy - y + 12.0);
    }
    let Some(s) = s else {
        cy += ui.text(&t("i.agents.none", &[]), &pal.font(1.0).lines(3), x0, cy, inner, pal.muted)? + 12.0;
        return Ok(cy - y);
    };
    cy = if s.ask.is_some() { ask_view(ui, st, s, x0, cy, inner, settings)? } else { session_view(ui, st, s, x0, cy, inner, now)? };
    cy = footer(ui, s, x0, cy + 10.0, inner, usage, now, settings.features.keep_awake)?;
    Ok(cy - y + 12.0)
}

/// The most a tab's list takes of the island's height; more scrolls.
const LIST_H: f32 = 310.0;

/// Draws a tab from its scrolled top; returns where it ends on screen.
fn scrolled(ui: &mut Ui, st: &mut State, x: f32, top: f32, w: f32, draw: impl FnOnce(&mut Ui, &mut State, f32) -> Result<f32>) -> Result<f32> {
    let first = list_begin(ui, x, top - 6.0, w, LIST_H + 6.0);
    let y = top - st.page.scroll;
    let drawn = draw(ui, st, y);
    Ok(list_end(ui, st.page, drawn, x, top - 6.0, w, LIST_H + 6.0, first)? + top - 6.0)
}

fn tone(pal: &Pal, used: f64) -> Color { if used >= 90.0 { pal.error } else if used >= 75.0 { pal.question } else { pal.text } }

struct Limit { key: &'static str, used: f64, resets_at: i64, name: Option<String>, extra: Option<String> }

fn limits(u: &Usage, now: i64) -> Vec<Limit> {
    let u = usage_now(u, now);
    let mut out = vec![];
    if let Some(w) = u.five_hour { out.push(Limit { key: "fiveHour", used: w.used, resets_at: w.resets_at, name: None, extra: None }); }
    if let Some(w) = u.seven_day { out.push(Limit { key: "sevenDay", used: w.used, resets_at: w.resets_at, name: None, extra: None }); }
    if let Some(s) = u.spend {
        let extra = s.usd.zip(s.limit_usd).filter(|(_, l)| *l > 0.0).map(|(a, l)| format!("${a:.0} / ${l:.0}"));
        out.push(Limit { key: "spend", used: s.used, resets_at: s.resets_at, name: None, extra });
    }
    for e in &u.extra { out.push(Limit { key: "sevenDay", used: e.used, resets_at: e.resets_at, name: Some(e.name.clone()), extra: None }); }
    out
}

fn tokens(n: u64) -> String {
    if n >= 1_000_000 { format!("{:.1}M", n as f64 / 1e6) } else if n >= 1000 { format!("{}k", (n as f64 / 1e3).round()) } else { n.to_string() }
}

/// Every plan limit of every CLI that reported one: how much is used, where it is heading (the faint part), and when it
/// starts over. age: seconds since the tab came (the bars fill then).
fn usage_tab(ui: &mut Ui, age: f32, x: f32, mut y: f32, w: f32, usage: &[(Agent, Usage)], now: i64) -> Result<f32> {
    let pal = ui.pal;
    if usage.is_empty() { return Ok(y + ui.text(&t("i.usage.none", &[]), &pal.font(1.0).lines(2), x, y, w, pal.muted)? + 4.0) }
    let f = pal.font(0.9);
    for (agent, u) in usage {
        let ls = limits(u, now);
        if u.note.as_deref() == Some("expired") && ls.is_empty() { y += ui.text(&t("i.usage.expired", &[]), &f.clone().lines(2), x, y, w, pal.muted)? + 10.0; }
        for l in ls {
            let name = format!("{} · {}{}", agent.name(), t(&format!("i.usage.{}", l.key), &[]), l.name.as_ref().map_or(String::new(), |n| format!(" ({n})")));
            let c = tone(pal, l.used);
            ui.text(&name, &f, x, y, 180.0, pal.muted)?;
            let (bx, bw) = (x + 192.0, (w - 192.0 - 260.0).max(60.0));
            let window = match l.key { "fiveHour" => UsageWindow::FiveHour, "sevenDay" => UsageWindow::SevenDay, _ => UsageWindow::Spend };
            let ahead = forecast(Some(pebble_state::Window { used: l.used, resets_at: l.resets_at }), window, now);
            let part = |n: f64, k: f32| (bw * n.min(100.0) as f32 / 100.0 * ease_out(k)).max(10.0);
            pal.well(ui.c, Frame { x: bx, y: y + 4.0, w: bw, h: 10.0 }, 5.0)?;
            if let Some(a) = ahead { ui.rect(bx, y + 4.0, part(a.at_reset, (age - 0.18) / 0.6), 10.0, 5.0, c.alpha(0.26))?; }
            if l.used > 0.0 {
                let fill = Frame { x: bx, y: y + 4.0, w: part(l.used, age / 0.6), h: 10.0 };
                ui.glow(fill, 5.0, 8.0, c)?;
                let p = ui.c.gfx.rrect(fill.x, fill.y, fill.w, fill.h, 5.0, 5.0)?;
                ui.c.fill_vertical(&p, fill.y, c.mix(Color::rgb(255, 255, 255), 0.14), fill.y + fill.h, c)?;
            }
            let val = format!("{}%{}", l.used.round(), l.extra.map_or(String::new(), |e| format!(" · {e}")));
            ui.text(&val, &f.clone().semibold(), bx + bw + 12.0, y, 110.0, c)?;
            if l.resets_at > 0 {
                let r = ui.layout(&t("i.usage.resets", &[("when", &words::soon_or_day(l.resets_at, now))]), &f, 130.0)?;
                ui.c.text(&r, x + w - r.width, y, pal.muted);
            }
            if let Some(a) = ahead {
                let (line, color) = match a.full_at {
                    Some(at) => (t("i.usage.full", &[("when", &words::soon_or_day(at, now))]), pal.question),
                    None => (t("i.usage.pace", &[("n", &a.at_reset.round().to_string())]), pal.muted),
                };
                y += 18.0;
                ui.text(&line, &pal.font(0.8), bx, y, w - 192.0, color)?;
            }
            y += 28.0;
        }
        if let Some(tk) = u.tokens {
            ui.text(&format!("{} · {}", agent.name(), t("i.usage.tokens", &[])), &f, x, y, 180.0, pal.muted)?;
            ui.text(&t("i.agents.tokens", &[("session", &tokens(tk.session)), ("week", &tokens(tk.week))]), &f, x + 192.0, y, w - 192.0, pal.text)?;
            y += 22.0;
        }
    }
    Ok(y)
}

fn part_of(a: &pebble_state::today::AgentDay, by: By) -> f64 { match by { By::Tasks => a.tasks.into(), By::Time => a.seconds.into(), By::Cost => a.cost } }
fn count_of(d: &Day, by: By) -> f64 { match by { By::Tasks => d.tasks.into(), By::Time => d.seconds.into(), By::Cost => cost_of(d) } }
fn count_text(n: f64, by: By) -> String {
    match by {
        By::Tasks => format!("{n:.0}"),
        By::Time if n < 1.0 => t("i.day.m", &[("m", "0")]),
        By::Time => span(n as u64),
        By::Cost if n >= 100.0 => format!("${n:.0}"),
        By::Cost => format!("${n:.2}"),
    }
}

/// The last seven days: a bar a day, the total in large digits, each agent's part. A day you point at (or tab to) takes
/// the digits over (WeekView.svelte). Returns its height.
fn week_view(ui: &mut Ui, st: &State, x: f32, y: f32, w: f32) -> Result<f32> {
    const SUM_W: f32 = 170.0;
    const COL_H: f32 = 84.0;
    let pal = ui.pal;
    let (week, by, age) = (st.week, st.views.week_by, st.views.age(st.t, st.reduced));
    let weekday = pebble_core::time::weekday;
    let small = pal.font(0.88);

    // what the bars count
    let priced = week.iter().any(|(_, d)| cost_of(d) > 0.0);
    let items: Vec<_> = [(By::Tasks, "tasks"), (By::Time, "time"), (By::Cost, "cost")].into_iter().filter(|(b, _)| *b != By::Cost || priced)
        .map(|(b, k)| (t(&format!("i.week.{k}"), &[]), b == by, Action::View(View::WeekBy(b)))).collect();
    let seg_w: f32 = items.iter().map(|(l, ..)| ui.layout(l, &pal.font(0.86), 200.0).map(|t| t.width + 20.0)).sum::<Result<f32>>()? + 4.0;
    ui.segmented(x + w - seg_w, y, &items)?;
    if by == By::Cost {
        let note = ui.layout(&t("i.week.estimate", &[]), &pal.font(0.8), w - SUM_W - 30.0 - seg_w)?;
        ui.c.text(&note, x + w - seg_w - 12.0 - note.width, y + (26.0 - note.height) / 2.0, pal.muted);
    }

    // the bars; a change of what they count glides from one height to the other
    let (bx, bw, top) = (x + SUM_W + 18.0, (w - SUM_W - 18.0) / 7.0, y + 34.0);
    let share = |i: usize, by: By| {
        let most = week.iter().map(|(_, d)| count_of(d, by)).fold(0.0, f64::max);
        if most > 0.0 { (count_of(&week[i].1, by) / most) as f32 } else { 0.0 }
    };
    let glide = if st.reduced || st.views.week_was.1 == 0.0 { 1.0 } else { ease_out((st.t - st.views.week_was.1) / 0.45) };
    let mut over = None;
    for (i, (at, d)) in week.iter().enumerate() {
        let f = Frame { x: bx + i as f32 * bw, y: top, w: bw, h: COL_H + 20.0 };
        let action = Action::View(View::WeekDay(i));
        let on = ui.hovered(f) || ui.focus == Some(&action);
        if on { over = Some(i); }
        let k = ease_out((age - i as f32 * 0.028) / 0.5);
        let was = share(i, st.views.week_was.0);
        let (now_h, today) = (share(i, by), i + 1 == week.len());
        let cx = f.x + bw / 2.0 - 12.0;
        if count_of(d, by) <= 0.0 && glide >= 1.0 {
            ui.rect(cx, top + COL_H - 4.0, 24.0, 4.0, 2.0, pal.s3)?;
        } else {
            let h = ((was + (now_h - was) * glide) * COL_H).max(4.0) * (0.04 + 0.96 * k);
            let bar = Frame { x: cx, y: top + COL_H - h, w: 24.0, h };
            let of_bg = |k: f32| pal.bg.mix(pal.running, k);
            let (light, color) = if on { (pal.running.mix(pal.text, 0.3), pal.running.mix(pal.text, 0.3)) } else if today { (pal.running.mix(pal.text, 0.16), pal.running) } else { (of_bg(0.66), of_bg(0.34)) };
            if today { ui.glow(bar, 7.0, 10.0, pal.running)?; }
            let shape = ui.c.gfx.rrect(bar.x, bar.y, bar.w, h, 8.0_f32.min(h / 2.0), 4.0_f32.min(h / 2.0))?;
            ui.c.fill_vertical(&shape, bar.y, light, bar.y + h, color)?;
            pal.edge(ui.c, bar, 7.0)?;
        }
        let nt = ui.layout(&pebble_core::time::date(*at, "ddd"), &pal.font(0.8), bw)?;
        ui.c.text(&nt, f.x + (bw - nt.width) / 2.0, top + COL_H + 5.0, if on || today { pal.text } else { pal.muted });
        let cost = cost_of(d);
        let label = format!("{}: {}, {}{}", weekday(*at), t("i.day.done", &[("n", &d.tasks.to_string())]), count_text(d.seconds.into(), By::Time), if cost > 0.0 { format!(", {}", count_text(cost, By::Cost)) } else { String::new() });
        ui.hit(f, action, &label, Role::Button)?;
    }

    // what the digits show: the week, or the day you point at
    let days = match over { Some(i) => &week[i..=i], None => week };
    let title = match over { None => t("i.week.title", &[]), Some(6) => t("i.week.today", &[]), Some(i) => weekday(week[i].0) };
    let mut sy = y + 4.0;
    sy += ui.text(&title, &small, x, sy, SUM_W, pal.muted)?;
    // the total rolls to the new one (what it counts changed: it is there at once)
    let total: f64 = days.iter().map(|(_, d)| count_of(d, by)).sum();
    let rolled = f64::from(ui.glide.to(&format!("week {by:?}"), total as f32, SLOW));
    let digits = count_text(if ui.glide.moving(st.t) { rolled } else { total }, by);
    let font = |em: f32| pal.display(em).spaced(-0.035);
    let mut big = ui.layout(&digits, &font(2.4), 600.0)?;
    if big.width > SUM_W { big = ui.layout(&digits, &font(2.4 * SUM_W / big.width), 600.0)?; }
    ui.c.text(&big, x - 1.0, sy, pal.text);
    sy += big.height + 6.0;
    let mut agents: Vec<(Agent, f64)> = vec![];
    for (a, p) in days.iter().flat_map(|(_, d)| &d.agents) {
        match agents.iter_mut().find(|x| x.0 == *a) { Some(x) => x.1 += part_of(p, by), None => agents.push((*a, part_of(p, by))) }
    }
    agents.retain(|a| a.1 > 0.0);
    agents.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.name().cmp(b.0.name())));
    for (a, n) in agents.into_iter().take(3) {
        let v = ui.layout(&count_text(n, by), &small, SUM_W)?;
        ui.c.text(&v, x + SUM_W - v.width, sy, pal.text);
        sy += ui.text(a.name(), &small, x, sy, SUM_W - v.width - 10.0, pal.muted)?;
    }
    Ok((top + COL_H + 22.0).max(sy) - y)
}

fn history_tab(ui: &mut Ui, st: &State, x: f32, mut y: f32, w: f32, history: &[HistoryItem], now: i64) -> Result<f32> {
    let pal = ui.pal;
    if st.week.iter().any(|(_, d)| d.tasks > 0 || cost_of(d) > 0.0) { y += week_view(ui, st, x, y, w)? + 8.0; }
    if history.is_empty() { return Ok(y + ui.text(&t("i.agents.historyEmpty", &[]), &pal.font(1.0), x, y, w, pal.muted)? + 4.0) }
    for h in history.iter().take(20) { // shortcut: the newest 20 (each is laid out every frame), more when someone looks for older ones
        ui.rect(x, y, w, 1.0, 0.0, pal.stroke)?;
        y += 7.0;
        let files = match h.files { 0 => String::new(), 1 => format!(" · {}", t("i.agents.file", &[])), n => format!(" · {}", t("i.agents.files", &[("n", &n.to_string())])) };
        let meta = format!("{} · {}{} · {}", h.agent.name(), words::turn_clock(h.seconds as i64 * 1000), files, words::ago(h.at, now));
        let pw = ui.layout(&h.project, &pal.font(1.0).semibold(), 220.0)?;
        ui.c.text(&pw, x, y, pal.text);
        ui.text(&meta, &pal.font(0.85), x + pw.width + 10.0, y + 2.0, w - pw.width - 10.0, pal.muted)?;
        y += pw.height;
        y += ui.text(&h.prompt, &pal.font(1.0), x, y, w, pal.text)?;
        if let Some(first) = h.result.lines().next().filter(|l| !l.is_empty()) { y += ui.text(first, &pal.font(0.9), x, y, w, pal.muted)?; }
        y += 7.0;
    }
    Ok(y)
}

/// A text field at a place; made on first use, kept between frames.
/// A text field (one line, or an area when `multiline`); the island keeps its text between frames.
pub(crate) fn field(ui: &mut Ui, fields: &mut HashMap<FieldId, Field>, id: FieldId, placeholder: &str, x: f32, y: f32, w: f32, h: f32) -> Result<()> {
    text_field(ui, fields, id, placeholder, x, y, w, h, false)
}

pub(crate) fn text_field(ui: &mut Ui, fields: &mut HashMap<FieldId, Field>, id: FieldId, placeholder: &str, x: f32, y: f32, w: f32, h: f32, multiline: bool) -> Result<()> {
    let pal = ui.pal;
    let f = fields.entry(id.clone()).or_insert_with(|| if multiline { Field::area(pal.font(1.0), placeholder, x, y, w, h) } else { Field::new(pal.font(1.0), placeholder, x, y, w, h) });
    (f.x, f.y, f.w, f.h) = (ui.c.on_screen(x, w), y, w, h);
    f.placeholder = placeholder.into();
    if !f.bare { pal.sheet(ui.c, Frame { x, y, w, h }, if multiline { 12.0 } else { (h / 2.0).min(12.0) }, None)?; }
    f.draw(ui.c, Color::rgb(0, 0, 0).alpha(0.0), pal.text, pal.muted, pal.accent_text, true)?;
    let value = Some(f.edit.text.clone());
    ui.hits.push(crate::ui::Hit { frame: Frame { x, y, w, h }, action: Action::Field(id), label: placeholder.into(), role: Role::TextInput, toggled: None, value, turned: false });
    Ok(())
}

enum Body { Text(pebble_ui::gfx::Text), Md(crate::md::Laid) }
impl Body { fn height(&self) -> f32 { match self { Body::Text(t) => t.height, Body::Md(l) => l.h } } }

/// A card of text that may be long: clipped, scrolled with the wheel. Returns its height.
fn long_card(ui: &mut Ui, page: &mut Page, text: &str, x: f32, y: f32, w: f32, max_h: f32, color: Color) -> Result<f32> {
    long_card_as(ui, page, text, false, x, y, w, max_h, color)
}

/// The same card; `markdown`: the text is Markdown (a plan).
fn long_card_as(ui: &mut Ui, page: &mut Page, text: &str, markdown: bool, x: f32, y: f32, w: f32, max_h: f32, color: Color) -> Result<f32> {
    let pal = ui.pal;
    let body = if markdown { Body::Md(crate::md::lay(ui.c.gfx, &pal.font(1.0), text, w - 24.0)?) } else { Body::Text(ui.layout(text, &pal.font(1.0).wrapped(), w - 24.0)?) };
    let h = (body.height() + 20.0).min(max_h);
    page.scroll_max = (body.height() + 20.0 - h).max(0.0);
    page.scroll = page.scroll.min(page.scroll_max);
    ui.card(Frame { x, y, w, h }, 14.0, false)?;
    let clip = ui.c.gfx.rrect(x, y + 4.0, w, h - 8.0, 8.0, 8.0)?;
    let scroll = page.scroll;
    ui.c.layer(&clip, 1.0, |c| match &body {
        Body::Text(t) => { c.text(t, x + 12.0, y + 10.0 - scroll, color); Ok(()) }
        Body::Md(l) => crate::md::draw(c, l, x + 12.0, y + 10.0 - scroll, color, pal.bg.alpha(0.5), &[]),
    })??;
    if page.scroll_max > 0.0 {
        // a thin bar says there is more
        let bar = h * h / (body.height() + 20.0);
        ui.rect(x + w - 5.0, y + 4.0 + (h - 8.0 - bar) * (scroll / page.scroll_max), 3.0, bar, 1.5, pal.s3)?;
    }
    Ok(h)
}

/// The lines an agent changes, like an editor: red out, green in, with line numbers.
fn diff_view(ui: &mut Ui, d: &Diff, x: f32, y: f32, w: f32, max_h: f32) -> Result<f32> { ui.upright(x, w, |ui| diff_lines(ui, d, x, y, w, max_h)) }
fn diff_lines(ui: &mut Ui, d: &Diff, x: f32, y: f32, w: f32, max_h: f32) -> Result<f32> {
    let pal = ui.pal;
    let mono = Font::new("Cascadia Mono", 11.5);
    let row = 17.0;
    let rows = d.removed.len() + d.added.len();
    let h = (24.0 + rows as f32 * row).min(max_h);
    let shape = ui.c.gfx.rrect(x, y, w, h, 10.0, 10.0)?;
    ui.c.fill(&shape, Color::rgb(0x0b, 0x0b, 0x0e));
    ui.c.layer(&shape, 1.0, |c| -> Result<()> {
        let head = c.gfx.rrect(x, y, w, 24.0, 0.0, 0.0)?;
        c.fill(&head, pal.s1);
        let name = format!("{}:{}", pebble_state::basename(&d.file), d.line);
        let t_ = c.gfx.text(&name, &pal.font(0.86), w - 20.0)?;
        c.text(&t_, x + 10.0, y + (24.0 - t_.height) / 2.0, pal.muted);
        let lines = d.removed.iter().map(|l| (false, l)).chain(d.added.iter().map(|l| (true, l)));
        let (mut ry, mut n_out, mut n_in) = (y + 24.0, d.line, d.line);
        for (added, l) in lines {
            if ry > y + h { break }
            let (bg, fg) = if added { (Color::rgb(0x30, 0xd1, 0x58).alpha(0.11), Color::rgb(0xa9, 0xf0, 0xbb)) } else { (Color::rgb(0xff, 0x45, 0x3a).alpha(0.12), Color::rgb(0xff, 0xb4, 0xae)) };
            c.fill(&c.gfx.rrect(x, ry, w, row, 0.0, 0.0)?, bg);
            let n = if added { n_in += 1; n_in - 1 } else { n_out += 1; n_out - 1 };
            let num = c.gfx.text(&n.to_string(), &mono, 30.0)?;
            c.text(&num, x + 30.0 - num.width, ry + 1.0, Color::rgb(0x9a, 0x9a, 0xa6)); // the box is dark in every theme, Mist too
            c.line(if added { "+" } else { "-" }, &mono, x + 38.0, ry + 13.0, fg)?;
            let body = c.gfx.text(&l.replace('\t', "    "), &mono, w - 60.0)?;
            c.text(&body, x + 52.0, ry + 1.0, fg);
            ry += row;
        }
        Ok(())
    })??;
    Ok(h)
}

fn session_view(ui: &mut Ui, st: &mut State, s: &Session, x: f32, y: f32, w: f32, now: i64) -> Result<f32> {
    let pal = ui.pal;
    let left_w = 250.0;
    let (rx, rw) = (x + left_w + 16.0, w - left_w - 16.0);
    // left: the status, the prompt, this turn's steps
    let mut ly = y;
    let status = words::status(s.status);
    let st_t = ui.layout(&status, &pal.font(1.35).bold(), left_w)?;
    ui.c.text(&st_t, x, ly, pal.status(s.status).mix(pal.text, if s.status == Status::Ready { 1.0 } else { 0.0 }));
    if s.status == Status::Running && let Some(start) = s.started_at {
        ui.text(&words::turn_clock(now - start), &pal.font(0.95), x + st_t.width + 8.0, ly + st_t.baseline - pal.size * 0.95 * 0.95, 90.0, pal.muted)?;
    }
    ly += st_t.height + 6.0;
    if let Some(p) = &s.prompt { ly += ui.text(p, &pal.font(1.0).lines(2), x, ly, left_w, pal.muted)? + 6.0; }
    let summary = words::steps_summary(&s.steps);
    if !summary.is_empty() { ly += ui.text(&summary, &pal.font(0.85), x, ly, left_w, pal.muted)? + 6.0; }
    let last = s.steps.len().saturating_sub(6);
    for (i, step) in s.steps[last..].iter().enumerate() {
        let current = s.status == Status::Running && i == s.steps.len() - last - 1;
        let c = if step.failed { pal.error } else if current { pal.text } else { pal.muted };
        let kind = serde_json::to_value(step.kind).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
        icons::draw(ui.c, &kind, x, ly + 2.0, 13.0, if current { pal.running } else { c })?;
        ly += ui.text(&step.text, &pal.font(0.88), x + 20.0, ly, left_w - 20.0, c)? + 3.0;
    }
    // right: the change, the answer, or what it waits for; then the suggested next step and the reply box
    let mut ry = y;
    if s.status == Status::Running && let Some(d) = &s.diff {
        ry += diff_view(ui, d, rx, ry, rw, 174.0)? + 8.0;
    } else if let Some(m) = &s.message {
        ry += long_card(ui, st.page, m, rx, ry, rw, 170.0, pal.text)? + 8.0;
    } else {
        let d = words::detail_text(&s.detail);
        let text = if d.is_empty() { t("i.detail.waiting", &[]) } else { d };
        let body = ui.layout(&text, &pal.font(1.0).lines(4), rw - 24.0)?;
        ui.card(Frame { x: rx, y: ry, w: rw, h: body.height + 20.0 }, 14.0, false)?;
        ui.c.text(&body, rx + 12.0, ry + 10.0, pal.muted);
        ry += body.height + 20.0 + 8.0;
    }
    if s.replyable && let Some(sg) = &s.suggest {
        ry += ui.text(&sg.ask, &pal.font(0.92).semibold().lines(2), rx, ry, rw, pal.text)? + 6.0;
        let mut bx = rx;
        for (i, o) in sg.options.iter().enumerate() {
            let bw = ui.layout(o, &pal.font(0.93), rw)?.width + 28.0;
            if bx + bw > rx + rw && bx > rx { bx = rx; ry += 36.0; }
            ui.button(o, None, bx, ry, 0.0, if i == 0 { Style::Likely } else { Style::Normal }, Action::Suggest(s.id.clone(), i))?;
            bx += bw + 8.0;
        }
        ry += 38.0;
    }
    if s.replyable {
        let send = t("i.agents.send", &[]);
        let sw = ui.layout(&send, &pal.font(0.93).semibold(), 200.0)?.width + 28.0;
        field(ui, st.fields, FieldId::Reply, &t("i.agents.replyTo", &[("name", s.agent.name())]), rx, ry, rw - sw - 8.0, 32.0)?;
        ui.button(&send, None, rx + rw - sw, ry + 1.0, sw, Style::Likely, Action::SendReply(s.id.clone()))?;
        ry += 32.0 + 4.0;
    }
    Ok(ly.max(ry))
}

/// The most the agent's questions take before they scroll.
const QUESTIONS_H: f32 = 250.0;

/// What a session asks, in full: a permission (with the change it makes), the agent's questions, or a plan.
fn ask_view(ui: &mut Ui, st: &mut State, s: &Session, x: f32, mut y: f32, w: f32, settings: &Settings) -> Result<f32> {
    let pal = ui.pal;
    let keys = (words::keys(&settings.general.allow_shortcut), words::keys(&settings.general.deny_shortcut));
    let hint = |label: String, k: &str| if k.is_empty() { label } else { format!("{label}  {k}") };
    match s.ask.as_ref().unwrap() {
        Ask::Permission { tool, summary, input, can_always } => {
            y += ui.text(&t("i.ask.wantsTo", &[("project", &s.project), ("tool", tool)]), &pal.font(1.0).semibold().lines(2), x, y, w, pal.text)? + 8.0;
            if let Some(d) = pebble_state::diff_of(tool, input, &|_, _| 1) { y += diff_view(ui, &d, x, y, w, 200.0)?; }
            else {
                let body = ui.layout(summary, &Font::new("Cascadia Mono", 12.0).lines(8), w - 24.0)?;
                ui.card(Frame { x, y, w, h: body.height + 16.0 }, 14.0, false)?;
                ui.upright(x, w, |ui| ui.c.text(&body, x + 12.0, y + 8.0, pal.text));
                y += body.height + 16.0;
            }
            y += 10.0;
            let mut bx = x;
            let allow_style = Style::yes(tool);
            bx += ui.button(&hint(t("i.ask.allow", &[]), &keys.0), None, bx, y, 0.0, allow_style, Action::Allow(s.id.clone()))? + 8.0;
            if *can_always { bx += ui.button(&t("i.ask.always", &[]), None, bx, y, 0.0, Style::Normal, Action::Always(s.id.clone()))? + 8.0; }
            ui.button(&hint(t("i.ask.deny", &[]), &keys.1), None, bx, y, 0.0, Style::Normal, Action::Deny(s.id.clone()))?;
            y += 30.0;
        }
        Ask::Question { questions, .. } => {
            // the questions scroll in a fixed area (wheel, thin bar); "Send answers" stays below it, always reachable
            let (top, first_hit, scroll) = (y, ui.hits.len(), st.page.scroll);
            ui.c.push_clip(x - 6.0, top, w + 12.0, QUESTIONS_H);
            let drawn = (|| -> Result<f32> {
              let mut y = top - scroll;
              for (qi, q) in questions.iter().enumerate() {
                if let Some(hd) = &q.header {
                    let ht = ui.layout(hd, &pal.font(0.78).semibold(), 200.0)?;
                    ui.rect(x, y, ht.width + 16.0, ht.height + 4.0, (ht.height + 4.0) / 2.0, pal.s2)?;
                    ui.c.text(&ht, x + 8.0, y + 2.0, pal.muted);
                    y += ht.height + 8.0;
                }
                y += ui.text(&q.question, &pal.font(1.0).semibold().lines(3), x, y, w, pal.text)? + 6.0;
                let picked = st.picked.get(&(s.id.clone(), qi));
                let mut bx = x;
                for (oi, o) in q.options.iter().enumerate() {
                    let on = picked.is_some_and(|p| p.contains(&oi));
                    let bw = ui.layout(&o.label, &pal.font(0.93), w)?.width + 28.0;
                    if bx + bw > x + w && bx > x { bx = x; y += 36.0; }
                    let label = match &o.description { Some(d) => format!("{} — {d}", o.label), None => o.label.clone() };
                    let used = ui.button(&o.label, None, bx, y, 0.0, if on { Style::Likely } else { Style::Normal }, Action::Pick(s.id.clone(), qi, oi))?;
                    if let Some(h) = ui.hits.last_mut() { h.label = label; }
                    bx += used + 8.0;
                }
                y += 38.0;
                field(ui, st.fields, FieldId::Own(qi), &t("i.ask.own", &[]), x, y, w, 32.0)?;
                y += 32.0 + 10.0;
              }
              Ok(y)
            })();
            ui.c.pop_clip(); // before any error leaves: the clip must be popped in the same frame
            let content = drawn? + scroll - top;
            st.page.scroll_max = (content - QUESTIONS_H).max(0.0);
            st.page.scroll = st.page.scroll.min(st.page.scroll_max);
            let shown_h = content.min(QUESTIONS_H);
            // what scrolled out of the area can't be clicked or tabbed to
            let mut i = first_hit;
            while i < ui.hits.len() {
                let f = ui.hits[i].frame;
                if f.y + f.h / 2.0 < top || f.y + f.h / 2.0 > top + shown_h { ui.hits.remove(i); } else { i += 1; }
            }
            if st.page.scroll_max > 0.0 {
                let bar = shown_h * shown_h / content;
                ui.rect(x + w + 2.0, top + (shown_h - bar) * (st.page.scroll / st.page.scroll_max), 3.0, bar, 1.5, pal.s3)?;
            }
            y = top + shown_h;
            ui.button(&t("i.ask.sendAnswer", &[]), None, x, y, 0.0, Style::Likely, Action::SendAnswers(s.id.clone()))?;
            y += 30.0;
        }
        Ask::Plan { plan, .. } => {
            y += ui.text(&t("i.ask.hasPlan", &[("project", &s.project)]), &pal.font(1.0).semibold().lines(2), x, y, w, pal.text)? + 8.0;
            y += long_card_as(ui, st.page, plan, true, x, y, w, 144.0, pal.text)? + 8.0;
            field(ui, st.fields, FieldId::Feedback, &t("i.ask.change", &[]), x, y, w, 32.0)?;
            y += 32.0 + 10.0;
            let feedback = st.fields.get(&FieldId::Feedback).is_some_and(|f| !f.edit.text.trim().is_empty());
            let bx = x + ui.button(&hint(t("i.ask.approve", &[]), &keys.0), None, x, y, 0.0, Style::Likely, Action::Approve(s.id.clone()))? + 8.0;
            let back = if feedback { t("i.ask.feedback", &[]) } else { hint(t("i.ask.keepPlanning", &[]), &keys.1) };
            ui.button(&back, None, bx, y, 0.0, Style::Normal, Action::KeepPlanning(s.id.clone()))?;
            y += 30.0;
        }
    }
    Ok(y)
}


#[allow(clippy::too_many_arguments)]
fn footer(ui: &mut Ui, s: &Session, x: f32, y: f32, w: f32, usage: &[(Agent, Usage)], now: i64, awake: bool) -> Result<f32> {
    let pal = ui.pal;
    let f = pal.font(0.85);
    let h = 24.0;
    let mut fx = x;
    let u = usage.iter().find(|(a, _)| *a == s.agent).map(|(_, u)| usage_now(u, now)).unwrap_or_default();
    if let Some(five) = u.five_hour {
        let (cx, cy) = (fx + 10.0, y + h / 2.0);
        let track = ui.c.gfx.path().and_then(|mut p| { p.arc(cx, cy, 8.0, 8.0, 0.0, std::f32::consts::TAU); p.close(); p.finish() })?;
        ui.c.stroke(&track, pal.s3, 2.6);
        let a0 = -std::f32::consts::FRAC_PI_2;
        let arc = ui.c.gfx.path().and_then(|mut p| { p.arc(cx, cy, 8.0, 8.0, a0, a0 + if ui.c.turned() { -1.0 } else { 1.0 } * std::f32::consts::TAU * (five.used.min(100.0) as f32 / 100.0).max(0.001)); p.finish() })?;
        ui.c.stroke_round(&arc, tone(pal, five.used), 2.6)?;
        let mut text = t("i.agents.session", &[("n", &five.used.round().to_string())]);
        if let Some(week) = u.seven_day { text += &format!(" · {}", t("i.agents.week", &[("n", &week.used.round().to_string())])); }
        let tt = ui.layout(&text, &f, 260.0)?;
        ui.c.text(&tt, fx + 26.0, y + (h - tt.height) / 2.0, pal.muted);
        fx += 26.0 + tt.width + 12.0;
    } else if let Some(tk) = u.tokens {
        let tt = ui.layout(&t("i.agents.tokens", &[("session", &tokens(tk.session)), ("week", &tokens(tk.week))]), &f, 260.0)?;
        ui.c.text(&tt, fx, y + (h - tt.height) / 2.0, pal.muted);
        fx += tt.width + 12.0;
    }
    if let Some(ctx) = s.context {
        let tt = ui.layout(&t("i.agents.context", &[("n", &ctx.round().to_string())]), &f, 160.0)?;
        ui.c.text(&tt, fx, y + (h - tt.height) / 2.0, pal.muted);
        fx += tt.width + 12.0;
    }
    let mut meta = s.agent.name().to_string();
    if s.background { meta += &format!(" · {}", t("i.agents.background", &[])); }
    if let Some(p) = &s.provider { meta += &format!(" · {p}"); }
    if let Some(m) = &s.model { meta += &format!(" · {m}"); }
    // the links on the right
    let hide = t("i.agents.hide", &[]);
    let hide_w = ui.layout(&hide, &pal.font(0.93), 200.0)?.width + 16.0;
    let mut rx = x + w;
    if s.ask.is_none() { rx -= hide_w; ui.button(&hide, None, rx, y, hide_w, Style::Ghost, Action::Hide(s.id.clone()))?; }
    if s.window_pid.is_some() || s.background {
        let jump = t(if s.background { "i.agents.attach" } else { "i.agents.jump" }, &[]);
        let jw = ui.layout(&jump, &pal.font(0.93), 200.0)?.width + 16.0 + 18.0;
        rx -= jw + 4.0;
        ui.button(&jump, Some("jump"), rx, y, jw, Style::Ghost, Action::Jump(s.id.clone()))?;
    }
    // the cup: the PC stays awake while an agent works
    rx -= 28.0;
    ui.icon_button("cup", &t(if awake { "i.agents.awakeOn" } else { "i.agents.awakeOff" }, &[]), rx, y, 24.0, if awake { Style::On } else { Style::Ghost }, Action::Do(Do::Awake(!awake)))?;
    ui.toggled(awake);
    let mt = ui.layout(&meta, &f, (rx - fx - 12.0).max(40.0))?;
    ui.c.text(&mt, fx, y + (h - mt.height) / 2.0, pal.muted);
    Ok(y + h)
}

#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn the_page_shows_the_picked_session_or_the_busiest() {
        let s = |id: &str| Session { id: id.into(), ..Default::default() };
        let mut p = Page::default();
        assert_eq!(p.current(&[s("a"), s("b")]).as_deref(), Some("a"));
        p.select("b");
        assert_eq!(p.current(&[s("a"), s("b")]).as_deref(), Some("b"));
        assert_eq!(p.current(&[s("a")]).as_deref(), Some("a")); // b ended
    }
}
