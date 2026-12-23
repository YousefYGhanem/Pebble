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

/// A limit as of now: once its reset has passed it is empty again, whatever the last report said.
pub fn limit_now(used: f64, resets_at: i64, now: i64) -> (f64, i64) { if resets_at > 0 && resets_at <= now { (0.0, 0) } else { (used, resets_at) } }

pub fn usage_now(u: &Usage, now: i64) -> Usage {
    let mut u = u.clone();
    for w in [&mut u.five_hour, &mut u.seven_day].into_iter().flatten() { (w.used, w.resets_at) = limit_now(w.used, w.resets_at, now); }
    if let Some(s) = &mut u.spend { (s.used, s.resets_at) = limit_now(s.used, s.resets_at, now); }
    for e in &mut u.extra { (e.used, e.resets_at) = limit_now(e.used, e.resets_at, now); }
    u
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Forecast { pub at_reset: f64, /** when it is full, only if that is before the reset */ pub full_at: Option<i64> }

/// Where a limit is heading at the pace since its window started. None: too early to say (the first tenth of a window),
/// hardly used, or already full.
pub fn forecast(w: Option<Window>, window: UsageWindow, now: i64) -> Option<Forecast> {
    let w = w?;
    let length = match window { UsageWindow::FiveHour => 5 * 3_600_000, UsageWindow::SevenDay => 7 * DAY_MS, UsageWindow::Spend => return None };
    if w.resets_at <= now || w.used < 5.0 || w.used >= 100.0 { return None }
    let gone = (length - (w.resets_at - now)) as f64;
    if gone < length as f64 / 10.0 { return None }
    let at_reset = w.used / gone * length as f64;
    Some(Forecast { at_reset, full_at: (at_reset > 100.0).then(|| now + ((100.0 - w.used) / w.used * gone) as i64) })
}

// ---------- the day ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    #[serde(rename = "%")] Percent,
    #[serde(rename = "tokens")] Tokens,
}

/// How much of a CLI's usage went today: % of the week (plans) or tokens (pay as you go).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spent {
    pub unit: Unit,
    pub base: f64,
    pub prev: f64,
    pub acc: f64,
    /// %: when that week starts over, as last reported (0: not known)
    #[serde(default)]
    pub at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct AgentDay {
    pub tasks: u32,
    pub seconds: u32,
    /// US dollars, as the CLI estimates it (Claude Code: at list prices)
    #[serde(default)]
    pub cost: f64,
}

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
pub struct Days {
    pub today: Day,
    pub yesterday: Option<Day>,
    /// the days before today that had something, newest first (six at most: with today, a week)
    #[serde(default)]
    pub past: Vec<Day>,
    /// each session's cost so far, to know what a new report adds (the last 50)
    #[serde(default)]
    pub costs: Vec<(String, f64)>,
}

impl Days {
    pub fn new(now: i64, tz_min: i32) -> Days { Days { today: empty_day(now, tz_min), yesterday: None, past: vec![], costs: vec![] } }
    /// The days before today (a today.json from before the week was kept knows only yesterday).
    fn before(&self) -> impl Iterator<Item = &Day> {
        self.past.iter().chain(self.yesterday.iter().filter(|_| self.past.is_empty()))
    }
}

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
    let first = day_key(now, tz_min, 6);
    let past = std::iter::once(&d.today).chain(d.before()).filter(|x| x.day >= first && (x.tasks > 0 || cost_of(x) > 0.0)).cloned().collect();
    Days { today: empty_day(now, tz_min), yesterday, past, costs: d.costs.clone() }
}

pub fn cost_of(d: &Day) -> f64 { d.agents.values().map(|a| a.cost).sum() }

/// The last seven days, oldest first, each with its noon; a day without tasks is there too, empty.
pub fn week_of(d: &Days, now: i64, tz_min: i32) -> Vec<(i64, Day)> {
    let v = days_at(d, now, tz_min);
    let tz = i64::from(tz_min) * 60_000;
    (0..7).rev().map(|back| {
        let at = ((now + tz).div_euclid(DAY_MS) - back) * DAY_MS + DAY_MS / 2 - tz;
        let key = day_key(now, tz_min, back);
        (at, std::iter::once(&v.today).chain(v.before()).find(|x| x.day == key).cloned().unwrap_or_else(|| empty_day(at, tz_min)))
    }).collect()
}

/// A session's cost so far, in dollars: what it adds since its last report goes to today. A lower total started over.
pub fn add_cost(d: &Days, now: i64, tz_min: i32, agent: Agent, session: &str, total: f64) -> Days {
    let mut v = days_at(d, now, tz_min);
    let before = v.costs.iter().find(|(s, _)| s == session).map_or(0.0, |c| c.1);
    let more = if total < before { total } else { total - before };
    if more.is_nan() || more <= 0.0 { return v }
    v.costs.retain(|(s, _)| s != session);
    v.costs.push((session.into(), total));
    let skip = v.costs.len().saturating_sub(50);
    v.costs.drain(..skip);
    v.today.agents.entry(agent).or_default().cost += more;
    v
}

pub fn add_task(d: &Days, now: i64, tz_min: i32, t: Task) -> Days {
    let mut v = days_at(d, now, tz_min);
    let today = &mut v.today;
    let a = today.agents.entry(t.agent).or_default();
    a.tasks += 1;
    a.seconds += t.seconds;
    today.tasks += 1;
    today.seconds += t.seconds;
    today.files += t.files;
    v
}

/// A usage report: the first one of the day is the starting point; a week that starts over mid-day keeps what went before.
/// A lower % alone is no new week: the status line and Anthropic differ by a point, and an idle session tells an old one.
pub fn add_usage(d: &Days, now: i64, tz_min: i32, agent: Agent, u: &Usage) -> Days {
    let (unit, n) = match (u.seven_day, u.tokens) {
        (Some(w), _) => (Unit::Percent, w.used),
        (None, Some(t)) => (Unit::Tokens, t.week as f64),
        _ => return d.clone(),
    };
    let mut v = days_at(d, now, tz_min);
    const HOUR: i64 = 3_600_000;
    let at = u.seven_day.map_or(0, |w| w.resets_at);
    let next = match v.today.spent.get(&agent).filter(|s| s.unit == unit) {
        None => Spent { unit, base: n, prev: n, acc: 0.0, at },
        Some(s) => {
            let later = (s.at > 0 && at > 0).then_some(at - s.at); // how much later this report's week ends
            if later.is_some_and(|l| l < -HOUR) { return v } // still about last week
            if n >= s.prev { Spent { prev: n, at: if at > 0 { at } else { s.at }, ..*s } }
            else if unit == Unit::Tokens { Spent { base: s.base - (s.prev - n), prev: n, ..*s } } // the last 7 days: old ones dropped out
            else if later.map_or(n < s.prev / 2.0, |l| l > HOUR) { Spent { unit, base: 0.0, prev: n, acc: s.acc + s.prev - s.base, at } }
            else { *s }
        }
    };
    v.today.spent.insert(agent, next);
    v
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
    fn a_report_a_point_lower_or_an_old_one_is_no_new_week() {
        let end = D7 + 72 * H;
        let mut d = Days::new(D7 + 9 * H, UTC);
        let mut spent = |used: f64, resets_at: i64| {
            d = add_usage(&d, D7 + 10 * H, UTC, Agent::Claude, &Usage { seven_day: Some(Window { used, resets_at }), ..Default::default() });
            spent_of(&d.today.spent[&Agent::Claude])
        };
        assert_eq!([spent(40.0, end), spent(45.0, end), spent(44.0, end + 900), spent(20.0, end), spent(46.0, end)], [0.0, 5.0, 5.0, 5.0, 6.0]);
        assert_eq!([spent(3.0, end + 168 * H), spent(46.0, end), spent(5.0, end + 168 * H)], [9.0, 9.0, 11.0]); // a real new week, then an old report
        let mut d = Days::new(D7 + 9 * H, UTC);
        let mut tokens = |week| {
            d = add_usage(&d, D7 + 10 * H, UTC, Agent::Dsh, &Usage { tokens: Some(Tokens { session: 1, week }), ..Default::default() });
            spent_of(&d.today.spent[&Agent::Dsh])
        };
        assert_eq!([tokens(1000), tokens(1500), tokens(900), tokens(1000)], [0.0, 500.0, 500.0, 600.0]); // last week's tokens dropped out
    }

    #[test]
    fn the_day_tasks_add_up_usage_counts_from_the_first_report_a_reset_keeps_what_went_before() {
        let mut d = Days::new(D7 + 9 * H, UTC);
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
    fn a_forecast_from_the_pace_and_a_limit_whose_reset_passed_is_empty() {
        let w = |used, resets_at| Some(Window { used, resets_at });
        // two hours into a session, 60% used: 150% by the reset, full in 80 minutes
        let f = forecast(w(60.0, D7 + 3 * H), UsageWindow::FiveHour, D7).unwrap();
        assert_eq!((f.at_reset.round(), f.full_at), (150.0, Some(D7 + 80 * 60_000)));
        let f = forecast(w(30.0, D7 + 2 * H), UsageWindow::FiveHour, D7).unwrap();
        assert_eq!((f.at_reset.round(), f.full_at), (50.0, None));
        for (used, at, win) in [(30.0, D7 + 5 * H - 60_000, UsageWindow::FiveHour), (3.0, D7 + H, UsageWindow::FiveHour), (100.0, D7 + H, UsageWindow::FiveHour), (50.0, D7, UsageWindow::SevenDay), (50.0, D7 + H, UsageWindow::Spend)] {
            assert_eq!(forecast(w(used, at), win, D7), None);
        }
        let u = usage_now(&Usage { five_hour: w(90.0, D7), seven_day: w(40.0, D7 + H), ..Default::default() }, D7);
        assert_eq!((u.five_hour, u.seven_day), (w(0.0, 0), w(40.0, D7 + H)));
    }

    #[test]
    fn a_week_of_days_with_what_each_session_cost_added_once() {
        let mut d = Days::new(D7, UTC);
        d = add_cost(&d, D7 + H, UTC, Agent::Claude, "a", 1.5);
        d = add_cost(&d, D7 + H, UTC, Agent::Claude, "a", 2.0);
        d = add_cost(&d, D7 + H, UTC, Agent::Claude, "a", 0.25); // cleared: it started over
        assert_eq!(cost_of(&d.today), 2.25);
        assert_eq!(d.costs, [("a".to_string(), 0.25)]);
        d = add_task(&d, D7 + 24 * H, UTC, Task { agent: Agent::Codex, seconds: 60, files: 0 });
        d = add_cost(&d, D7 + 48 * H, UTC, Agent::Claude, "a", 1.25); // only what is new since yesterday
        let week = week_of(&d, D7 + 48 * H, UTC);
        assert_eq!(week.iter().map(|(_, x)| (x.day.as_str(), x.tasks, cost_of(x))).skip(3).collect::<Vec<_>>(),
            [("2026-11-06", 0, 0.0), ("2026-11-07", 0, 2.25), ("2026-11-08", 1, 0.0), ("2026-11-09", 0, 1.0)]);
        assert_eq!(week[6].0, D7 + 60 * H, "each day's noon");
        assert_eq!(week_of(&d, D7 + 24 * 7 * H, UTC).iter().filter(|(_, x)| x.tasks > 0 || cost_of(x) > 0.0).count(), 2, "older than a week: gone");
        for i in 0..60 { d = add_cost(&d, D7 + 48 * H, UTC, Agent::Claude, &format!("s{i}"), 1.0); }
        assert_eq!(d.costs.len(), 50);
        // a today.json from before the week was kept
        let old: Days = serde_json::from_str(r#"{"today":{"day":"2026-11-08","tasks":0,"seconds":0,"files":0,"agents":{},"spent":{}},"yesterday":{"day":"2026-11-07","tasks":3,"seconds":9,"files":1,"agents":{"claude":{"tasks":3,"seconds":9}},"spent":{}}}"#).unwrap();
        assert_eq!(week_of(&old, D7 + 25 * H, UTC)[5].1.tasks, 3);
        assert_eq!(week_of(&old, D7 + 49 * H, UTC)[4].1.tasks, 3);
    }

    #[test]
    fn the_local_date_follows_the_utc_offset() {
        assert_eq!(day_key(D7 + 23 * H, UTC, 0), "2026-11-07");
        assert_eq!(day_key(D7 + 23 * H, 120, 0), "2026-11-08");
        assert_eq!(day_key(D7 + 23 * H, UTC, 7), "2026-10-31");
        assert_eq!(day_key(951_782_400_000, UTC, 0), "2000-02-29");
    }
}
