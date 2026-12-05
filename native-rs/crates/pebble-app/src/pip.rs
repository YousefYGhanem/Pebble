// Pip's progress on the app's side (main/pip.ts): finished tasks and achievements in <data>\pip.json, your own outfits in
// <data>\outfits\*.svg (watched, so a dropped file shows at once), and when today started (the living skins' vines).
use crate::App;
use crate::agents::{Msg, post};
use pebble_core::store::write_json_atomic;
use pebble_core::time::{civil, local, now_ms, utc_offset_minutes};
use pebble_core::{t, warn};
use pebble_island::pip::{SvgOutfit, wearable};
use pebble_state::{Agent, Session};
use std::path::{Path, PathBuf};

const MAX_SVG: u64 = 200 * 1024;

/// pip.json, the same shape as Electron's: {"done": 12, "achievements": ["first", …]}.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats { pub done: u32, pub achievements: Vec<String> }

impl Stats {
    fn from_json(v: &serde_json::Value) -> Option<Stats> {
        Some(Stats {
            done: u32::try_from(v["done"].as_u64()?).ok()?,
            achievements: v["achievements"].as_array()?.iter().filter_map(|a| a.as_str().map(String::from)).collect(),
        })
    }
    fn to_json(&self) -> serde_json::Value { serde_json::json!({ "done": self.done, "achievements": self.achievements }) }
}

/// Achievement ids in Electron's order (their names are i18n `o.{id}`).
pub const ACHIEVEMENTS: &[&str] = &["first", "ten", "twenty-five", "fifty", "hundred", "night-owl", "quick", "marathon"];

/// Counts a finished task (hour: local hour it finished; seconds: how long it ran, 0 = unknown); returns what it earned.
pub fn finish_task(stats: &mut Stats, hour: u32, seconds: u64) -> Vec<&'static str> {
    stats.done += 1;
    let d = stats.done;
    let earned: Vec<&'static str> = ACHIEVEMENTS.iter().copied().filter(|id| !stats.achievements.iter().any(|a| a == id) && match *id {
        "first" => d >= 1, "ten" => d >= 10, "twenty-five" => d >= 25, "fifty" => d >= 50, "hundred" => d >= 100,
        "night-owl" => hour < 5, "quick" => seconds > 0 && seconds <= 20, "marathon" => seconds >= 1800,
        _ => false,
    }).collect();
    stats.achievements.extend(earned.iter().map(|s| s.to_string()));
    earned
}

fn read_stats(dir: &Path) -> Stats {
    std::fs::read_to_string(dir.join("pip.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).and_then(|v| Stats::from_json(&v)).unwrap_or_default()
}

/// Every .svg in the outfits folder that draws (files over 200 KB are skipped), by name.
fn read_outfits(dir: &Path) -> Vec<(String, SvgOutfit)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<(String, SvgOutfit)> = entries.flatten().filter_map(|e| {
        let p = e.path();
        if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("svg")) || e.metadata().ok()?.len() > MAX_SVG { return None }
        Some((p.file_stem()?.to_string_lossy().into_owned(), SvgOutfit::parse(&std::fs::read_to_string(&p).ok()?)?))
    }).collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn today(ms: i64) -> (u32, u32) {
    let (_, m, d) = civil((ms + i64::from(utc_offset_minutes(ms)) * 60_000).div_euclid(86_400_000));
    (m, d)
}

/// What the Settings window shows about Pip: the "N tasks done together" count, the built-in outfits you may pick now
/// (earned or in season, Electron's order), and your own outfits' ids (file names without .svg) from `<dir>\outfits`.
#[allow(dead_code)] // the Settings window reads it
pub struct Progress { pub done: u32, pub wearable: Vec<&'static str>, pub custom: Vec<String> }

/// Pip's progress for Settings, read from the data folder (`dir`: `store::data_dir()`).
#[allow(dead_code)] // the Settings window calls it
pub fn progress(dir: &Path) -> Progress {
    let done = read_stats(dir).done;
    Progress { done, wearable: wearable(done, today(now_ms())), custom: read_outfits(&dir.join("outfits")).into_iter().map(|(id, _)| id).collect() }
}

/// When today started for the island (its first start today), kept in day-start.json.
fn day_start(dir: &Path, now: i64) -> i64 {
    let file = dir.join("day-start.json");
    let day = format!("{:?}", today(now));
    let saved: Option<(String, i64)> = std::fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str(&s).ok());
    if let Some((d, at)) = saved && d == day { return at }
    if let Err(e) = write_json_atomic(&file, &serde_json::json!([day, now])) { warn!("pip", "day start not saved: {e}"); }
    now
}

pub struct Pip { stats: Stats, dir: PathBuf }

impl Pip {
    /// Reads pip.json and watches the outfits folder (a change posts Msg::Outfits).
    pub fn start(dir: &Path) -> Pip {
        let outfits = dir.join("outfits");
        let _ = std::fs::create_dir_all(&outfits);
        // shortcut: polls the folder every 2 s (names, sizes, times); a change notification if it ever matters
        let _ = std::thread::Builder::new().name("outfits".into()).spawn(move || {
            let stamp = || std::fs::read_dir(&outfits).map(|d| {
                let mut v: Vec<_> = d.flatten().filter_map(|e| e.metadata().ok().map(|m| (e.file_name(), m.len(), m.modified().ok()))).collect();
                v.sort();
                v
            }).unwrap_or_default();
            let mut was = stamp();
            loop {
                std::thread::sleep(std::time::Duration::from_secs(2));
                let now = stamp();
                if now != was { was = now; post(Msg::Outfits); }
            }
        });
        Pip { stats: read_stats(dir), dir: dir.to_path_buf() }
    }
}

impl App {
    /// Pip's progress, your outfits and today's start, to the island.
    pub fn push_pip(&mut self) {
        self.island.set_pip(self.pip.stats.done, read_outfits(&self.pip.dir.join("outfits")));
        self.island.day_start_ms = day_start(&self.pip.dir, now_ms());
    }

    /// An agent finished a task (not a script, and only with a prompt): counted; an achievement earns a toast and a cheer.
    pub fn pip_finished(&mut self, s: &Session) {
        if s.agent == Agent::Cli || s.prompt.is_none() { return }
        let now = now_ms();
        let seconds = s.started_at.map_or(0, |at| ((now - at).max(0) as f64 / 1000.0).round() as u64);
        let earned = finish_task(&mut self.pip.stats, local(now).0, seconds);
        if let Err(e) = write_json_atomic(&self.pip.dir.join("pip.json"), &self.pip.stats.to_json()) { warn!("pip", "not saved: {e}"); }
        self.island.set_pip(self.pip.stats.done, read_outfits(&self.pip.dir.join("outfits")));
        for id in &earned {
            self.toast(&t("m.earned", &[("name", &self.store.settings.pip.name)]), &t(&format!("o.{id}"), &[]), None, Some("extras"));
        }
        if !earned.is_empty() { self.island.celebrate(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tasks_earn_achievements_once() {
        let mut s = Stats::default();
        assert_eq!(finish_task(&mut s, 12, 600), ["first"]);
        assert_eq!(finish_task(&mut s, 3, 15), ["night-owl", "quick"]);
        assert_eq!(finish_task(&mut s, 3, 15), Vec::<&str>::new());
        s.done = 9;
        assert_eq!(finish_task(&mut s, 12, 1800), ["ten", "marathon"]);
        assert_eq!(finish_task(&mut s, 12, 0), Vec::<&str>::new()); // unknown length is not quick
        assert_eq!(s.done, 11);
        assert_eq!(Stats::from_json(&s.to_json()), Some(s));
        assert_eq!(Stats::from_json(&serde_json::json!({ "done": 3 })), None);
    }
}
