//! Pebble Native's "Your day" logic (app/shared/{extras,wellness,screentime}.ts, app/main/extras): pure and tested.
//! Nothing here reads a clock or calls Windows: every function takes `now` (ms since 1970) and, where the local day
//! matters, a [`Local`]. Files go in the data folder the app passes in, written atomically.
pub mod focus;
pub mod guard;
pub mod lyrics;
pub mod notes;
pub mod screentime;
pub mod timers;
pub mod todos;
pub mod wellness;

use serde::Serialize;
use std::path::Path;

/// One day in ms.
pub const DAY_MS: i64 = 86_400_000;

/// The PC's local time zone as the app reads it from Windows: minutes east of UTC at the moment of asking
/// (the same convention as pebble-state's today.rs). std cannot read it, so the app passes it in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Local {
    /// minutes east of UTC (Windows' offset, with daylight saving in it)
    pub tz_min: i32,
}

impl Local {
    fn shifted(self, ms: i64) -> i64 { ms + i64::from(self.tz_min) * 60_000 }

    /// The local midnight that starts the day of `ms`, as ms since 1970 (UTC).
    pub fn day_start(self, ms: i64) -> i64 { self.shifted(ms).div_euclid(DAY_MS) * DAY_MS - i64::from(self.tz_min) * 60_000 }

    /// The local date of `ms` as YYYY-MM-DD: the key every "today" file and counter resets on.
    pub fn day_key(self, ms: i64) -> String {
        let (y, m, d) = pebble_core::time::civil(self.shifted(ms).div_euclid(DAY_MS));
        format!("{y:04}-{m:02}-{d:02}")
    }

    /// The local hour of `ms`, 0–23.
    pub fn hour(self, ms: i64) -> u32 { (self.shifted(ms).rem_euclid(DAY_MS) / 3_600_000) as u32 }

    /// Whether two moments fall on the same local day.
    pub fn same_day(self, a: i64, b: i64) -> bool { self.day_start(a) == self.day_start(b) }
}

/// A JSON file as a value; None when it is missing or broken (a fresh start, never a crash).
pub(crate) fn read_json(file: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(&text)).ok()
}

/// Saves a value as JSON atomically (a temp file, then a rename), as the other stores do.
pub(crate) fn write_json(file: &Path, v: &impl Serialize) -> std::io::Result<()> {
    pebble_core::store::write_json_atomic(file, &serde_json::to_value(v).map_err(std::io::Error::other)?)
}

/// The entries of a JSON array that parse as T (a hand-edited file with one bad entry keeps the rest).
/// A file that is there but can't be read as a list is kept aside first (notes.broken-<time>.json): the next save
/// would otherwise write the empty list over every note in it.
pub(crate) fn read_list<T: serde::de::DeserializeOwned>(file: &Path) -> Vec<T> {
    match read_json(file) {
        Some(serde_json::Value::Array(a)) => a.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect(),
        _ => {
            if file.exists() {
                let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("list");
                let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let aside = file.with_file_name(format!("{stem}.broken-{secs}.json"));
                match std::fs::copy(file, &aside) {
                    Ok(_) => pebble_core::warn!("extras", "{} could not be read; kept it as {}", file.display(), aside.display()),
                    Err(e) => pebble_core::warn!("extras", "{} could not be read, nor kept aside: {e}", file.display()),
                }
            }
            vec![]
        }
    }
}

/// A new id for a note or task: the time and a counter (unique in one run and across runs).
pub(crate) fn new_id(now: i64, seq: &mut u32) -> String {
    *seq += 1;
    format!("{now:x}-{:x}", *seq)
}

/// JS Math.round (halves go up), as the Electron code rounds seconds.
pub(crate) fn round_js(x: f64) -> i64 { (x + 0.5).floor() as i64 }

#[cfg(test)]
pub(crate) mod testutil {
    /// 2026-11-13 00:00 UTC (and local, for `Local::default()`).
    pub const NOV13: i64 = 1_794_528_000_000;
    /// Nov 13 at h:m.
    pub fn at(h: i64, m: i64) -> i64 { NOV13 + h * 3_600_000 + m * 60_000 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use testutil::*;

    #[test]
    fn the_local_day_follows_the_offset() {
        assert_eq!(pebble_core::time::iso(NOV13), "2026-11-13T00:00:00.000Z");
        let utc = Local::default();
        assert_eq!((utc.day_key(at(23, 59)), utc.hour(at(23, 59)), utc.day_start(at(5, 0))), ("2026-11-13".into(), 23, NOV13));
        let east = Local { tz_min: 180 }; // UTC+3: 22:00 UTC is already the next day
        assert_eq!((east.day_key(at(22, 0)), east.hour(at(22, 0))), ("2026-11-14".into(), 1));
        assert_eq!(east.day_start(at(22, 0)), NOV13 + DAY_MS - 3 * 3_600_000);
        let west = Local { tz_min: -300 }; // UTC-5: 02:00 UTC is still the day before
        assert_eq!((west.day_key(at(2, 0)), west.hour(at(2, 0))), ("2026-11-12".into(), 21));
        assert!(west.same_day(at(6, 0), at(20, 0)) && !west.same_day(at(4, 0), at(6, 0)));
    }
}
