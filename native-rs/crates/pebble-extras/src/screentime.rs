//! Screen time (shared/screentime.ts, and the foreground counting in main/index.ts): how long each app was in front
//! today, only while you are here, counted on this PC only. screentime.json holds today and starts over at local midnight.
use crate::{Local, read_json, round_js, write_json};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// No input for this long (seconds): you are away, and nothing is counted.
pub const AWAY: i64 = 300;
/// A gap longer than this since the last look (seconds: sleep, switched off) is not app time.
pub const MAX_GAP: f64 = 90.0;
/// An app shows in the top list from this many seconds.
pub const MIN_SECONDS: f64 = 60.0;

/// Today: the apps and their seconds (the file's shape: `{ "day": …, "apps": { "Code": 3600 } }`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScreenDay {
    /// local date, YYYY-MM-DD
    pub day: String,
    pub apps: BTreeMap<String, f64>,
}

/// One app's time today.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppTime { pub name: String, pub seconds: i64 }

/// A new day, nothing counted.
pub fn fresh(now: i64, local: Local) -> ScreenDay { ScreenDay { day: local.day_key(now), apps: BTreeMap::new() } }

/// Adds seconds to an app's time; a new day starts from nothing.
pub fn count_time(st: &ScreenDay, app: &str, seconds: f64, now: i64, local: Local) -> ScreenDay {
    let mut s = if st.day == local.day_key(now) { st.clone() } else { fresh(now, local) };
    if !app.is_empty() && seconds > 0.0 { *s.apps.entry(app.to_string()).or_default() += seconds }
    s
}

fn sorted(st: &ScreenDay, min: f64) -> Vec<AppTime> {
    let mut v: Vec<_> = st.apps.iter().filter(|&(_, &s)| s >= min).map(|(n, &s)| AppTime { name: n.clone(), seconds: round_js(s) }).collect();
    v.sort_by(|a, b| b.seconds.cmp(&a.seconds).then_with(|| a.name.cmp(&b.name)));
    v
}

/// The apps you spent most time in today, longest first (at least a minute each).
pub fn top_apps(st: &ScreenDay, n: usize) -> Vec<AppTime> { let mut v = sorted(st, MIN_SECONDS); v.truncate(n); v }

/// A process name as people know it ("code" becomes "Code"; "Code.exe" keeps its ".exe" off).
pub fn app_name(process: &str) -> String {
    let p = process.strip_suffix(".exe").or_else(|| process.strip_suffix(".EXE")).unwrap_or(process);
    let mut c = p.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// The counter: the app in front, credited whenever it changes and on each look. The app feeds it the foreground
/// window's process and the idle seconds; it never reads a clock.
#[derive(Debug)]
pub struct Screen {
    file: PathBuf,
    day: ScreenDay,
    saved: ScreenDay,
    front: String,
    since: i64,
    counting: bool,
}

impl Screen {
    /// Today's file if it is today's, else a fresh day. Not counting until [`Screen::set_counting`].
    pub fn load(dir: &Path, now: i64, local: Local) -> Screen {
        let file = dir.join("screentime.json");
        let day = read_json(&file).and_then(|v| serde_json::from_value::<ScreenDay>(v).ok()).filter(|d| d.day == local.day_key(now)).unwrap_or_else(|| fresh(now, local));
        Screen { file, saved: day.clone(), day, front: String::new(), since: now, counting: false }
    }

    fn credit(&mut self, now: i64, idle: i64, local: Local) {
        let seconds = (now - self.since) as f64 / 1000.0;
        if idle < AWAY && seconds <= MAX_GAP { self.day = count_time(&self.day, &self.front, seconds, now, local) }
        self.since = now;
    }

    /// Counting on or off (Settings, tucked away, asleep): turning it on starts the clock from now.
    pub fn set_counting(&mut self, on: bool, now: i64, idle: i64, local: Local) {
        if self.counting { self.credit(now, idle, local) }
        self.since = now;
        self.counting = on;
    }

    /// The window in front changed (its process name, "" for none; a full-screen game counts like any app).
    pub fn foreground(&mut self, process: &str, now: i64, idle: i64, local: Local) {
        if !self.counting { return }
        let app = app_name(process);
        if app != self.front { self.credit(now, idle, local); self.front = app }
    }

    /// The minute's look: credits the app in front. True when the day's numbers changed and should be saved.
    pub fn tick(&mut self, now: i64, idle: i64, local: Local) -> bool {
        if !self.counting { return false }
        self.credit(now, idle, local);
        self.day != self.saved
    }

    /// Writes today's file if it changed.
    pub fn save(&mut self) -> std::io::Result<()> {
        if self.day == self.saved { return Ok(()) }
        write_json(&self.file, &self.day)?;
        self.saved = self.day.clone();
        Ok(())
    }

    /// The apps you spent most time in today (a minute at least), longest first.
    pub fn top(&self, n: usize) -> Vec<AppTime> { top_apps(&self.day, n) }

    /// Every app today, longest first.
    pub fn all(&self) -> Vec<AppTime> { sorted(&self.day, 0.0) }

    /// Today's numbers.
    pub fn today(&self) -> &ScreenDay { &self.day }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::at;

    const L: Local = Local { tz_min: 0 };

    #[test]
    fn adds_up_time_per_app_and_lists_the_longest_first() {
        let now = at(12, 0);
        let mut s = fresh(now, L);
        for (a, secs) in [("Code", 3600.0), ("Chrome", 600.0), ("Code", 60.0), ("Notepad", 30.0)] { s = count_time(&s, a, secs, now, L) }
        assert_eq!(top_apps(&s, 3), [AppTime { name: "Code".into(), seconds: 3660 }, AppTime { name: "Chrome".into(), seconds: 600 }]);
        assert_eq!(sorted(&s, 0.0).len(), 3);
    }

    #[test]
    fn a_new_day_starts_from_nothing() {
        let now = at(12, 0);
        let s = count_time(&count_time(&fresh(now, L), "Code", 3600.0, now, L), "Chrome", 120.0, now + crate::DAY_MS, L);
        assert_eq!(s.apps, BTreeMap::from([("Chrome".to_string(), 120.0)]));
    }

    #[test]
    fn names_apps_as_people_know_them() {
        assert_eq!((app_name("code").as_str(), app_name("Code.exe").as_str(), app_name("").as_str()), ("Code", "Code", ""));
    }

    #[test]
    fn counts_only_while_you_are_here_and_saves_today() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Screen::load(d.path(), at(9, 0), L);
        s.foreground("code", at(9, 0), 0, L); // not counting yet: ignored
        s.set_counting(true, at(9, 0), 0, L);
        s.foreground("code", at(9, 0), 0, L);
        assert!(s.tick(at(9, 1), 5, L)); // a minute of Code
        s.foreground("chrome", at(9, 1) + 30_000, 5, L); // 30 s more for Code, then Chrome
        s.tick(at(9, 2) + 30_000, 400, L); // away for the last minute: not counted
        s.tick(at(9, 5), 0, L); // a gap of over 90 s (asleep): not counted
        assert_eq!(s.all(), [AppTime { name: "Code".into(), seconds: 90 }]);
        s.save().unwrap();
        assert_eq!(Screen::load(d.path(), at(23, 0), L).today(), s.today());
        assert!(Screen::load(d.path(), at(9, 0) + crate::DAY_MS, L).today().apps.is_empty()); // reset at local midnight
        // a full-screen game counts like any app
        s.foreground("eldenring.exe", at(9, 5), 0, L);
        s.tick(at(9, 6), 0, L);
        assert!(s.top(3).contains(&AppTime { name: "Eldenring".into(), seconds: 60 }));
    }
}
