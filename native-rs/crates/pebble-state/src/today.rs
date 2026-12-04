// Usage alerts and the day's summary (app/shared/today.ts). Pure: the app says what time it is.
// "Local date" needs the PC's UTC offset, which std cannot read: every function takes it (minutes east of UTC, at `now`).
use crate::*;
use std::collections::HashMap;

// ---------- usage alerts ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UsageWindow { FiveHour, SevenDay, Spend }

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageAlert { pub window: UsageWindow, pub level: u32, pub resets_at: i64 }

// reached (100), close (90), near (75): a warning while there is still room to plan; highest first
const ALERT_LEVELS: [u32; 3] = [100, 90, 75];

/// The limits a CLI just went past (only the highest, if a jump passed both). A new window starts below them again.
pub fn usage_alerts(prev: Option<&Usage>, next: &Usage) -> Vec<UsageAlert> {
    let pairs = |u: &Usage| [
        (UsageWindow::FiveHour, u.five_hour.map(|w| (w.used, w.resets_at))),
        (UsageWindow::SevenDay, u.seven_day.map(|w| (w.used, w.resets_at))),
        (UsageWindow::Spend, u.spend.map(|w| (w.used, w.resets_at))),
    ];
    let Some(prev) = prev else { return vec![] }; // the first report after a start is the baseline, not news
    pairs(prev).into_iter().zip(pairs(next)).filter_map(|((window, a), (_, b))| {
        let ((a, _), (b, resets_at)) = (a?, b?);
        let level = ALERT_LEVELS.into_iter().find(|&l| a < f64::from(l) && b >= f64::from(l))?;
        Some(UsageAlert { window, level, resets_at })
    }).collect()
}

// ---------- the day ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    #[serde(rename = "%")] Percent,
    #[serde(rename = "tokens")] Tokens,
}

/// How much of a CLI's usage went today: % of the week (plans) or tokens (pay as you go).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spent { pub unit: Unit, pub base: f64, pub prev: f64, pub acc: f64 }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AgentDay { pub tasks: u32, pub seconds: u32 }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Day {
    /// local date, YYYY-MM-DD
    pub day: String,
    pub tasks: u32,
    pub seconds: u32,
    pub files: u32,
    pub agents: HashMap<Agent, AgentDay>,
    pub spent: HashMap<Agent, Spent>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Days { pub today: Day, pub yesterday: Option<Day> }

/// A finished task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Task { pub agent: Agent, pub seconds: u32, pub files: u32 }

const DAY_MS: i64 = 86_400_000;

/// The local date of `t` (ms since 1970) as YYYY-MM-DD; `days_back` days earlier.
fn day_key(t: i64, tz_min: i32, days_back: i64) -> String {
    // days since 1970 → civil date (Howard Hinnant's algorithm)
    let z = (t + i64::from(tz_min) * 60_000).div_euclid(DAY_MS) - days_back + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

pub fn empty_day(t: i64, tz_min: i32) -> Day {
    Day { day: day_key(t, tz_min, 0), tasks: 0, seconds: 0, files: 0, agents: HashMap::new(), spent: HashMap::new() }
}

/// Today and yesterday as of `now` (a new day moves today to yesterday; an older one is forgotten).
pub fn days_at(d: &Days, now: i64, tz_min: i32) -> Days {
    if d.today.day == day_key(now, tz_min, 0) { return d.clone() }
    let yesterday = (d.today.day == day_key(now, tz_min, 1) && d.today.tasks > 0).then(|| d.today.clone());
    Days { today: empty_day(now, tz_min), yesterday }
}

pub fn add_task(d: &Days, now: i64, tz_min: i32, t: Task) -> Days {
    let Days { mut today, yesterday } = days_at(d, now, tz_min);
    let a = today.agents.entry(t.agent).or_default();
    a.tasks += 1;
    a.seconds += t.seconds;
    today.tasks += 1;
    today.seconds += t.seconds;
    today.files += t.files;
    Days { today, yesterday }
}

/// A usage report: the first one of the day is the starting point; a window that resets mid-day keeps what went before.
pub fn add_usage(d: &Days, now: i64, tz_min: i32, agent: Agent, u: &Usage) -> Days {
    let (unit, v) = match (u.seven_day, u.tokens) {
        (Some(w), _) => (Unit::Percent, w.used),
        (None, Some(t)) => (Unit::Tokens, t.week as f64),
        _ => return d.clone(),
    };
    let Days { mut today, yesterday } = days_at(d, now, tz_min);
    let next = match today.spent.get(&agent) {
        Some(s) if s.unit == unit && v < s.prev => Spent { unit, base: 0.0, prev: v, acc: s.acc + s.prev - s.base },
        Some(s) if s.unit == unit => Spent { prev: v, ..*s },
        _ => Spent { unit, base: v, prev: v, acc: 0.0 },
    };
    today.spent.insert(agent, next);
    Days { today, yesterday }
}

pub fn spent_of(s: &Spent) -> f64 { (s.acc + s.prev - s.base).max(0.0) }

#[cfg(test)]
mod tests {
    use super::*;

    const UTC: i32 = 0;
    // 2026-11-07T00:00Z, in ms
    const D7: i64 = 1_794_009_600_000;
    const H: i64 = 3_600_000;

    #[test]
    fn usage_alerts_once_when_passing_75_90_and_100_the_first_report_is_only_the_baseline() {
        let w = |used: f64| Usage { five_hour: Some(Window { used, resets_at: 1 }), seven_day: Some(Window { used: 10.0, resets_at: 2 }), ..Default::default() };
        let alert = |level| vec![UsageAlert { window: UsageWindow::FiveHour, level, resets_at: 1 }];
        assert_eq!(usage_alerts(None, &w(90.0)), []);
        assert_eq!(usage_alerts(Some(&w(60.0)), &w(74.0)), []);
        assert_eq!(usage_alerts(Some(&w(74.0)), &w(76.0)), alert(75));
        assert_eq!(usage_alerts(Some(&w(76.0)), &w(85.0)), []);
        assert_eq!(usage_alerts(Some(&w(70.0)), &w(97.0)), alert(90)); // only the highest
        assert_eq!(usage_alerts(Some(&w(97.0)), &w(100.0)), alert(100));
        assert_eq!(usage_alerts(Some(&w(97.0)), &w(3.0)), []); // a new window
    }

    #[test]
    fn the_day_tasks_add_up_usage_counts_from_the_first_report_a_reset_keeps_what_went_before() {
        let mut d = Days { today: empty_day(D7 + 9 * H, UTC), yesterday: None };
        assert_eq!(d.today.day, "2026-11-07");
        d = add_task(&d, D7 + 10 * H, UTC, Task { agent: Agent::Claude, seconds: 600, files: 3 });
        d = add_task(&d, D7 + 11 * H, UTC, Task { agent: Agent::Codex, seconds: 60, files: 0 });
        assert_eq!((d.today.tasks, d.today.seconds, d.today.files, d.today.agents[&Agent::Claude].tasks), (2, 660, 3, 1));
        let week = |used: f64| Usage { seven_day: Some(Window { used, resets_at: 0 }), ..Default::default() };
        d = add_usage(&d, D7 + 10 * H, UTC, Agent::Claude, &week(40.0));
        d = add_usage(&d, D7 + 12 * H, UTC, Agent::Claude, &week(52.0));
        assert_eq!(spent_of(&d.today.spent[&Agent::Claude]), 12.0);
        d = add_usage(&d, D7 + 13 * H, UTC, Agent::Claude, &week(4.0)); // the week reset
        assert_eq!(spent_of(&d.today.spent[&Agent::Claude]), 16.0);
        let tokens = |week| Usage { tokens: Some(Tokens { session: 5, week }), ..Default::default() };
        d = add_usage(&d, D7 + 13 * H, UTC, Agent::Dsh, &tokens(1000));
        d = add_usage(&d, D7 + 14 * H, UTC, Agent::Dsh, &tokens(1500));
        assert_eq!(d.today.spent[&Agent::Dsh].unit, Unit::Tokens);
        assert_eq!(spent_of(&d.today.spent[&Agent::Dsh]), 500.0);
        let next = days_at(&d, D7 + 32 * H, UTC);
        assert_eq!(next.today.tasks, 0);
        assert_eq!(next.yesterday.map(|y| y.tasks), Some(2));
        assert!(days_at(&d, D7 + 80 * H, UTC).yesterday.is_none()); // older than yesterday: gone
    }

    #[test]
    fn the_local_date_follows_the_utc_offset() {
        assert_eq!(day_key(D7 + 23 * H, UTC, 0), "2026-11-07");
        assert_eq!(day_key(D7 + 23 * H, 120, 0), "2026-11-08");
        assert_eq!(day_key(D7 + 23 * H, UTC, 7), "2026-10-31");
        assert_eq!(day_key(951_782_400_000, UTC, 0), "2000-02-29");
    }
}
