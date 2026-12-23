// M4, connectors and the PC: accessory batteries, the game strip's readings, peeks, game mode, the rest levels and the
// low-disk warning (app/main/rest.ts, the game mode part of index.ts, App.svelte's peeks); connectors' widgets.
use crate::agents::{post, Msg};
use crate::App;
use pebble_core::{info, t};
use pebble_island::day::{Day, Do};
use pebble_island::island::Peek;
use pebble_island::widgets as wd;
use pebble_win::{accessories, disk, fullscreen, peeks, sensors};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongPtrW, SW_HIDE, SW_SHOWNOACTIVATE, SetWindowLongPtrW, ShowWindow, WS_EX_TRANSPARENT};

/// How deeply Pebble's tools rest: light on battery, deep while you are away or a game runs full screen, off while the
/// island is tucked away (everything stops; agents still reach Pebble, and a question brings the island back).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rest { #[default] Awake, Light, Deep, Off }

/// What is true now, and which of those may rest (settings: features.rest).
pub fn rest_level(away: bool, game: bool, battery: bool, tucked: bool, when: &pebble_core::settings::Rest) -> Rest {
    if tucked { return Rest::Off }
    if (away && when.away) || (game && when.games) { return Rest::Deep }
    if battery && when.battery { Rest::Light } else { Rest::Awake }
}

pub const BATTERY_LOW: u8 = 20;
pub const BATTERY_CRITICAL: u8 = 10;

/// The low-battery alerts a new reading brings (shared/extras batteryAlerts): each accessory once at 20% and once at
/// 10%, and again only after it charged (or passed 30%). `told` keeps what was said, by name. (accessory, critical)
pub fn battery_alerts<'a>(list: &'a [accessories::Battery], told: &mut HashMap<String, u8>) -> Vec<(&'a accessories::Battery, bool)> {
    let mut out = vec![];
    for a in list {
        if a.charging || a.percent > BATTERY_LOW + 10 { told.remove(&a.name); continue }
        let stage = if a.percent <= BATTERY_CRITICAL { 2 } else if a.percent <= BATTERY_LOW { 1 } else { 0 };
        if stage > told.get(&a.name).copied().unwrap_or(0) { told.insert(a.name.clone(), stage); out.push((a, stage == 2)); }
    }
    out
}

/// From the PC worker.
pub enum Ev { Batteries(Vec<accessories::Battery>), Sensors(sensors::Reading) }

pub struct Pc {
    watch: peeks::Watch,
    batteries: Vec<accessories::Battery>,
    /// accessories seen so far (None before the first reading: those don't peek as "connected")
    seen: Option<HashSet<String>>,
    told: HashMap<String, u8>,
    sensors: sensors::Reading,
    game: bool,
    hidden: bool,
    through: bool,
    rest: Rest,
    /// the day (Unix days) the low-disk warning last showed
    disk_day: i64,
    disk_at: Option<Instant>,
    /// the worker reads the GPU while the strip shows, and the batteries unless resting
    want_sensors: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    /// Settings → Accessory batteries is off: they aren't read at all
    batteries_off: Arc<AtomicBool>,
}

impl Pc {
    pub fn new() -> Pc {
        let (want_sensors, paused, batteries_off) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (ws, ps, bo) = (want_sensors.clone(), paused.clone(), batteries_off.clone());
        let _ = std::thread::Builder::new().name("pc".into()).spawn(move || worker(&ws, &ps, &bo));
        Pc {
            watch: peeks::Watch::new(), batteries: vec![], seen: None, told: HashMap::new(), sensors: Default::default(),
            game: false, hidden: false, through: false, rest: Rest::Awake, disk_day: 0, disk_at: None, want_sensors, paused, batteries_off,
        }
    }
}

/// Batteries every 30 s (blocking, up to a few seconds with a Logitech receiver), the GPU each second while wanted.
fn worker(want_sensors: &AtomicBool, paused: &AtomicBool, batteries_off: &AtomicBool) {
    let mut s = sensors::Sensors::new();
    let mut last_batteries: Option<Instant> = None;
    loop {
        if want_sensors.load(Ordering::Relaxed) { post(Msg::Pc(Ev::Sensors(s.read()))); }
        if !paused.load(Ordering::Relaxed) && !batteries_off.load(Ordering::Relaxed) && last_batteries.is_none_or(|t| t.elapsed() >= Duration::from_secs(30)) {
            last_batteries = Some(Instant::now());
            let mut list = accessories::batteries();
            list.sort_by_key(|b| b.percent);
            post(Msg::Pc(Ev::Batteries(list)));
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn kind(k: accessories::Kind) -> wd::Accessory {
    match k {
        accessories::Kind::Mouse => wd::Accessory::Mouse, accessories::Kind::Keyboard => wd::Accessory::Keyboard,
        accessories::Kind::Headset => wd::Accessory::Headset, accessories::Kind::Controller => wd::Accessory::Controller,
        accessories::Kind::Device => wd::Accessory::Device,
    }
}

fn peek(icon: &'static str, title: String, sub: String, value: String, ring: f32, warn: bool) -> Peek { Peek { icon, title, sub, value, ring, warn } }

impl App {
    /// Adds the connectors' widgets and the PC's readings to the day the island shows.
    pub(crate) fn pc_day(&self, mut day: Day) -> Day {
        let pc = &self.pc;
        day.batteries = pc.batteries.iter().map(|b| wd::Battery { name: b.name.clone(), kind: kind(b.kind), level: b.percent, charging: b.charging }).collect();
        day.battery = pc.watch.reading().and_then(|r| r.percent.map(|p| (p, r.plugged == Some(true))));
        let r = pc.sensors;
        day.sensors = wd::Sensors { gpu: r.gpu.map(|v| v.round() as u8), gpu_temp: r.gpu_temp.map(|v| v.round() as u8), cpu_temp: r.cpu_temp.map(|v| v.round() as u8) };
        day.strip = self.strip_shows();
        self.connectors_day(&mut day);
        day
    }

    pub(crate) fn pc_do(&mut self, what: Do) {
        match what {
            Do::WidgetOpen(connector, id) => self.widget_open(&connector, &id, None),
            Do::RowOpen(connector, id, row) => self.widget_open(&connector, &id, Some(&row)),
            Do::WidgetAct { connector, id, row, button, .. } => self.connectors.act(&connector, &id, &row, &button),
            _ => {}
        }
    }

    pub(crate) fn pc_msg(&mut self, e: Ev) {
        match e {
            Ev::Sensors(r) => { if r != self.pc.sensors { self.pc.sensors = r; self.push_day(); } }
            Ev::Batteries(_) if !self.store.settings.features.batteries => {} // switched off meanwhile: no peeks, no toasts
            Ev::Batteries(list) => {
                // connected since the last reading: a peek with its level
                if let Some(seen) = &self.pc.seen {
                    for b in list.iter().filter(|b| !seen.contains(&b.id)) {
                        let mut sub = t(&format!("i.peek.connected.{}", b.kind.as_str()), &[]);
                        if b.charging { sub += &format!(" · {}", t("i.peek.chargingTitle", &[])); }
                        let warn = b.percent <= BATTERY_LOW && !b.charging;
                        self.island.show_peek(peek(kind(b.kind).icon(), b.name.clone(), sub, format!("{}%", b.percent), f32::from(b.percent) / 100.0, warn));
                    }
                }
                self.pc.seen = Some(list.iter().map(|b| b.id.clone()).collect());
                for (b, critical) in battery_alerts(&list, &mut self.pc.told) {
                    let sub = t(if critical { "i.peek.batteryCritical" } else { "i.peek.batteryLow" }, &[]);
                    self.island.show_peek(peek(kind(b.kind).icon(), b.name.clone(), sub, format!("{}%", b.percent), f32::from(b.percent) / 100.0, true));
                    if critical { self.toast(&t("m.batteryLow", &[("name", &b.name)]), &t("m.batteryLowBody", &[("n", &b.percent.to_string())]), None, Some("extras")); }
                }
                if list != self.pc.batteries { self.pc.batteries = list; self.push_day(); }
            }
        }
        self.changed();
    }

    /// The game strip shows: a full-screen game on the island's screen with the strip on, and nothing brought it back.
    fn strip_shows(&self) -> bool {
        let s = &self.store.settings.island;
        self.pc.game && s.game_strip && !self.island.open && !self.island.sessions.iter().any(|x| x.ask.is_some())
    }

    /// Every 400 ms: peeks, game mode, the strip, the rest level, the disk.
    pub(crate) fn pc_tick(&mut self) {
        let mut changed = false;
        if self.pc.rest != Rest::Off {
            for e in self.pc.watch.poll() { self.pc_peek(e); changed = true; }
        }
        // game mode: hidden while something runs full screen on the island's screen (the strip instead, if it's on)
        let game = self.store.settings.island.game_mode && fullscreen::fullscreen_near(self.win.hwnd.0 as isize);
        if game != self.pc.game {
            self.pc.game = game;
            self.island.set_game(game);
            info!("island", "{}", if game { "full screen on the island's screen" } else { "nothing full screen" });
            changed = true;
        }
        let strip = self.strip_shows();
        self.pc.want_sensors.store(strip, Ordering::Relaxed);
        let off = !self.store.settings.features.batteries;
        self.pc.batteries_off.store(off, Ordering::Relaxed);
        if off && !self.pc.batteries.is_empty() { self.pc.batteries.clear(); self.pc.seen = None; changed = true; }
        let asking = self.island.sessions.iter().any(|x| x.ask.is_some());
        let hide = game && !strip && !asking && !self.island.open;
        if hide != self.pc.hidden {
            self.pc.hidden = hide;
            unsafe { let _ = ShowWindow(self.win.hwnd, if hide { SW_HIDE } else { SW_SHOWNOACTIVATE }); }
            if !hide { self.kick(); } // frames stopped while hidden: Pip moves again
        }
        if strip != self.island.day.strip { changed = true; }
        // the strip never takes the game's clicks
        let through = self.island.passes_clicks() || strip;
        if through != self.pc.through {
            self.pc.through = through;
            unsafe {
                let ex = GetWindowLongPtrW(self.win.hwnd, GWL_EXSTYLE);
                let ex = if through { ex | WS_EX_TRANSPARENT.0 as isize } else { ex & !(WS_EX_TRANSPARENT.0 as isize) };
                SetWindowLongPtrW(self.win.hwnd, GWL_EXSTYLE, ex);
            }
        }
        self.apply_awake();
        // resting
        let idle = pebble_win::idle::idle_seconds();
        self.island.set_idle(idle as u64); // Pip sleeps after sleepAfterMinutes
        let away = idle >= self.store.settings.pip.sleep_after_minutes * 60.0;
        let battery = self.pc.watch.reading().is_some_and(|r| r.plugged == Some(false));
        let level = rest_level(away, game, battery, self.island.tucked, &self.store.settings.features.rest);
        if level != self.pc.rest {
            info!("rest", "tools {}", match level { Rest::Awake => "awake", Rest::Light => "resting (light)", Rest::Deep => "resting (deep)", Rest::Off => "resting (off)" });
            self.pc.rest = level;
            self.pc.paused.store(level != Rest::Awake, Ordering::Relaxed);
            self.connectors_pause(level != Rest::Awake);
            crate::day::RESTING.store(level != Rest::Awake, Ordering::Relaxed);
            self.chat.set_resting(level != Rest::Awake);
        }
        // the Windows drive: under 8% or 5 GB free, a peek and a toast at most once a day (looked at every 10 minutes)
        if self.pc.disk_at.is_none_or(|t| t.elapsed() >= Duration::from_secs(600)) {
            self.pc.disk_at = Some(Instant::now());
            let today = pebble_core::time::now_ms() / 86_400_000;
            if let Some(d) = disk::windows_drive() && disk::low(d.free, d.total) && self.pc.disk_day != today {
                self.pc.disk_day = today;
                let gb = format!("{:.1}", d.free as f64 / 1e9);
                self.island.show_peek(peek("files", t("i.peek.diskTitle", &[]), t("i.peek.diskSub", &[("drive", &d.drive), ("gb", &gb)]), String::new(), 0.0, true));
                self.toast(&t("m.diskLow", &[("drive", &d.drive)]), &t("m.diskLowBody", &[("gb", &gb)]), None, Some("extras"));
                changed = true;
            }
        }
        if changed { self.push_day(); self.changed(); }
    }

    /// A short line for a moment when something on the PC changes (App.svelte's peeks).
    fn pc_peek(&mut self, e: peeks::Event) {
        let on_off = |on: bool| t(if on { "i.peek.on" } else { "i.peek.off" }, &[]);
        let p = match e {
            peeks::Event::Caps(on) => peek("keyboard", "Caps Lock".into(), String::new(), on_off(on), 1.0, on),
            peeks::Event::Keyboard(lang) => peek("keyboard", t("i.peek.keyboardTitle", &[]), String::new(), lang, 1.0, false),
            peeks::Event::Mute(muted) => peek(if muted { "mute" } else { "speaker" }, t("i.peek.soundTitle", &[]), String::new(),
                t(if muted { "i.peek.mutedValue" } else { "i.peek.on" }, &[]), 1.0, muted),
            peeks::Event::Mic(on) => peek(if on { "mic" } else { "micoff" }, t("i.peek.micTitle", &[]), t("i.peek.micSub", &[]),
                t(if on { "i.peek.on" } else { "i.peek.mutedValue" }, &[]), 1.0, !on),
            // "Headphones (AirPods Pro)": the part in brackets is the device itself
            peeks::Event::Output(name) => {
                let short = name.rsplit_once('(').and_then(|(_, r)| r.strip_suffix(')')).map_or(name.clone(), str::to_string);
                peek("speaker", short, t("i.peek.deviceSub", &[]), String::new(), 0.0, false)
            }
            peeks::Event::Network(false) => peek("wifi", t("i.peek.offlineTitle", &[]), t("i.peek.offlineSub", &[]), String::new(), 0.0, true),
            peeks::Event::Network(true) => peek("wifi", t("i.peek.onlineTitle", &[]), String::new(), String::new(), 0.0, false),
            peeks::Event::Charger { plugged: true, percent } => peek("battery", t("i.peek.chargingTitle", &[]), t("i.peek.chargingSub", &[]),
                percent.map(|p| format!("{p}%")).unwrap_or_default(), percent.map_or(1.0, |p| f32::from(p) / 100.0), false),
            peeks::Event::Charger { plugged: false, .. } => return,
        };
        self.island.show_peek(p);
    }

    /// Ctrl+Alt+G: the game strip on or off, from anywhere.
    pub(crate) fn strip_by_key(&mut self) {
        let on = !self.store.settings.island.game_strip;
        if let Err(e) = self.store.update(&serde_json::json!({ "island": { "gameStrip": on } })) { pebble_core::warn!("settings", "{e}"); }
        self.reload();
        self.pc_tick();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tucked_beats_away_beats_battery() {
        let all = pebble_core::settings::Settings::default().features.rest;
        assert_eq!(rest_level(true, true, true, true, &all), Rest::Off);
        assert_eq!(rest_level(true, false, true, false, &all), Rest::Deep);
        assert_eq!(rest_level(false, true, false, false, &all), Rest::Deep);
        assert_eq!(rest_level(false, false, true, false, &all), Rest::Light);
        assert_eq!(rest_level(false, false, false, false, &all), Rest::Awake);
        let none = pebble_core::settings::Rest { away: false, games: false, battery: false };
        assert_eq!(rest_level(true, true, true, false, &none), Rest::Awake, "each can be switched off");
    }

    #[test]
    fn each_accessory_warns_once_at_20_and_once_at_10_until_it_charges() {
        let b = |level: u8, charging: bool| accessories::Battery { id: "m".into(), name: "Mouse".into(), kind: accessories::Kind::Mouse, percent: level, charging };
        let mut told = HashMap::new();
        assert!(battery_alerts(&[b(50, false)], &mut told).is_empty());
        assert_eq!(battery_alerts(&[b(19, false)], &mut told).iter().map(|x| x.1).collect::<Vec<_>>(), [false]);
        assert!(battery_alerts(&[b(18, false)], &mut told).is_empty(), "once per stage");
        assert_eq!(battery_alerts(&[b(9, false)], &mut told).iter().map(|x| x.1).collect::<Vec<_>>(), [true]);
        assert!(battery_alerts(&[b(9, true)], &mut told).is_empty());
        assert_eq!(battery_alerts(&[b(19, false)], &mut told).len(), 1, "charged: it may warn again");
    }
}
