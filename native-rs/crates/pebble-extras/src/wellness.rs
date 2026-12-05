//! Water and stand-up reminders (shared/wellness.ts): when to ask, within the hours you set, never while you are
//! away; time away counts as a break. Pure: the app looks about once a minute and feeds the idle seconds.
use crate::Local;
pub use pebble_core::settings::Wellness as Settings;

/// Seconds without mouse or keyboard after which you got up (a break, and nobody is there to remind).
pub const AWAY: i64 = 5 * 60;
/// "Later" asks again after this many minutes.
pub const LATER_MINUTES: i64 = 15;

/// Which reminder is due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Water, Stand }

/// What the reminders know: the glasses today and the clocks they count from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    /// local date, YYYY-MM-DD: glasses start again from 0 on a new day
    pub day: String,
    pub glasses: u32,
    pub last_water: i64,
    pub sitting_since: i64,
    /// when it last looked (a long gap: the PC slept, or was away)
    pub seen: Option<i64>,
}

/// A fresh start: nothing drunk yet, sitting since now.
pub fn fresh(now: i64, local: Local) -> State {
    State { day: local.day_key(now), glasses: 0, last_water: now, sitting_since: now, seen: None }
}

/// What to ask now (None: nothing), and the state after asking. `idle`: seconds since the last mouse or keyboard input.
pub fn check(st: &State, now: i64, idle: i64, c: &Settings, local: Local) -> (Option<Kind>, State) {
    let mut s = st.clone();
    if s.day != local.day_key(now) { s.day = local.day_key(now); s.glasses = 0 }
    s.seen = Some(now);
    // away (or asleep, or resting: no looks meanwhile): that was a break; water waits at least 15 minutes after it
    if idle >= AWAY || now - st.seen.unwrap_or(now) >= AWAY * 1000 {
        s.sitting_since = now;
        s.last_water = s.last_water.max(now - (c.water_minutes - LATER_MINUTES) * 60_000);
        return (None, s);
    }
    let hour = i64::from(local.hour(now));
    if hour < c.from || hour >= c.to { return (None, s) }
    if c.stand && now - s.sitting_since >= c.stand_minutes * 60_000 { s.sitting_since = now; return (Some(Kind::Stand), s) }
    if c.water && now - s.last_water >= c.water_minutes * 60_000 { s.last_water = now; return (Some(Kind::Water), s) }
    (None, s)
}

/// Your answer: done (a glass more for water), or later (asked again in 15 minutes).
pub fn answer(st: &State, what: Kind, done: bool, now: i64, c: &Settings) -> State {
    let mut s = st.clone();
    match (what, done) {
        (Kind::Water, true) => s.glasses += 1,
        (Kind::Water, false) => s.last_water = now - (c.water_minutes - LATER_MINUTES) * 60_000,
        (Kind::Stand, false) => s.sitting_since = now - (c.stand_minutes - LATER_MINUTES) * 60_000,
        (Kind::Stand, true) => {}
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::at;

    const L: Local = Local { tz_min: 0 };
    fn c() -> Settings { Settings { water: true, water_minutes: 60, stand: true, stand_minutes: 45, from: 9, to: 21 } }
    // the island looks once a minute: the minute before each check was a look
    fn look(s: &State, t: i64, idle: i64, cc: &Settings) -> (Option<Kind>, State) { check(&State { seen: Some(t - 60_000), ..s.clone() }, t, idle, cc, L) }

    #[test]
    fn water_and_stand_up_asked_on_time_within_the_hours_never_while_away_later_asks_in_15() {
        let c = c();
        let s = fresh(at(10, 0), L);
        assert_eq!(look(&s, at(10, 30), 10, &c).0, None);
        let r = look(&s, at(10, 46), 10, &c); // 46 min of sitting: stand first
        assert_eq!(r.0, Some(Kind::Stand));
        let r = look(&r.1, at(11, 1), 10, &c); // an hour since the last water
        assert_eq!(r.0, Some(Kind::Water));
        let s = answer(&r.1, Kind::Water, true, at(11, 1), &c);
        assert_eq!(s.glasses, 1);
        // away (idle 6 min): nothing, and the sitting starts over
        let r = look(&s, at(11, 40), 360, &c);
        assert_eq!((r.0, r.1.sitting_since), (None, at(11, 40)));
        // after hours: nothing
        assert_eq!(look(&fresh(at(20, 0), L), at(22, 0), 10, &c).0, None);
        // Later: 15 minutes, not a whole hour
        let later = answer(&s, Kind::Water, false, at(12, 0), &c);
        let no_stand = Settings { stand: false, ..c.clone() };
        assert_eq!(look(&later, at(12, 14), 10, &no_stand).0, None);
        assert_eq!(look(&later, at(12, 15), 10, &no_stand).0, Some(Kind::Water));
        // Later on a stand-up too
        let later = answer(&fresh(at(10, 0), L), Kind::Stand, false, at(12, 0), &c);
        assert_eq!(look(&later, at(12, 15), 10, &Settings { water: false, ..c.clone() }).0, Some(Kind::Stand));
    }

    #[test]
    fn coming_back_after_a_gap_between_looks_is_a_break_no_stand_up_or_water_at_once() {
        let c = c();
        let st = check(&fresh(at(9, 0), L), at(9, 1), 0, &c, L).1;
        let back = check(&st, at(13, 0), 0, &c, L); // no looks from 9:01 to 13:00
        assert_eq!(back.0, None);
        assert_eq!(check(&back.1, at(13, 1), 0, &c, L).0, None);
    }

    #[test]
    fn glasses_start_again_on_a_new_day() {
        let c = Settings { water: false, stand: false, ..c() };
        let mut s = fresh(at(10, 0), L);
        s.glasses = 5;
        assert_eq!(look(&s, at(10, 1), 0, &c).1.glasses, 5);
        assert_eq!(look(&s, at(10, 0) + crate::DAY_MS, 0, &c).1.glasses, 0);
    }
}
