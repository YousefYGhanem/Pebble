//! The focus timer (shared/extras.ts, extras/index.ts, FocusPage.svelte): presets and custom minutes, start, pause,
//! resume, stop; rounds of four with a 5 minute break (15 after the fourth); what to offer when one ends.
//! Kept in memory like Electron's (a restart forgets a running timer).
use crate::{Local, round_js};

/// Rounds in one cycle (Pomodoro): after the fourth comes the long break.
pub const ROUNDS: u32 = 4;
/// The preset lengths, in minutes.
pub const PRESETS: [u32; 5] = [5, 15, 25, 45, 60];
/// The custom length field's range, in minutes.
pub const MIN_MINUTES: u32 = 1;
/// The custom length field's range, in minutes.
pub const MAX_MINUTES: u32 = 600;
/// A break, in seconds.
pub const BREAK_SECONDS: u32 = 5 * 60;
/// The break after every fourth round, in seconds.
pub const LONG_BREAK_SECONDS: u32 = 15 * 60;
/// The longest a timer may be (what the island's action allows), in seconds.
pub const MAX_SECONDS: u32 = 24 * 3600;
const OFFER_MS: i64 = 30 * 60_000;
const DEFAULT_ROUND: u32 = 25 * 60;

/// A running or paused timer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    /// total length, s
    pub seconds: u32,
    /// running: when it ends (ms since 1970)
    pub ends_at: Option<i64>,
    /// paused: what was left, s
    pub left: Option<u32>,
    /// a break between rounds (not counted, and the focus guard rests)
    pub is_break: bool,
}

/// The last timer that ran out (not stopped): what to offer next, and the rounds done today.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    pub at: i64,
    pub was_break: bool,
    /// the length of the last round, s
    pub round: u32,
    pub today: u32,
    /// local date, YYYY-MM-DD
    pub day: String,
}

/// A timer ran out: the island says "Round done" or "Break over" (and Windows notifies).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// "Round done"; the round's length, s
    RoundDone(u32),
    /// "Break over"; the break's length, s
    BreakOver(u32),
}

/// What the page shows while a timer exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// "On a break"
    Break,
    /// "Paused"
    Paused,
    /// "Round n of total"
    Round { n: u32, total: u32 },
}

/// What to offer for half an hour after a timer ran out: another of the same length, and (after a round) a break.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    /// "Break over" instead of "Round done"
    pub was_break: bool,
    /// "n rounds today"; show when not 0
    pub today: u32,
    /// "Another n min": the length to start again, s
    pub round_seconds: u32,
    /// after a round: the break to offer ([`LONG_BREAK_SECONDS`] after every fourth, else [`BREAK_SECONDS`]); None after a break
    pub break_seconds: Option<u32>,
}

/// The focus timer and the last one that ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Focus {
    pub timer: Option<Timer>,
    pub done: Option<Done>,
}

impl Focus {
    /// Starts a timer of `seconds` (1 to a day; false if not): a round, or a break.
    pub fn start(&mut self, seconds: u32, is_break: bool, now: i64) -> bool {
        if !(1..=MAX_SECONDS).contains(&seconds) { return false }
        self.timer = Some(Timer { seconds, ends_at: Some(now + i64::from(seconds) * 1000), left: None, is_break });
        true
    }

    /// Starts a round of a preset or custom number of minutes (1 to 600; false if not).
    pub fn start_minutes(&mut self, minutes: u32, now: i64) -> bool {
        (MIN_MINUTES..=MAX_MINUTES).contains(&minutes) && self.start(minutes * 60, false, now)
    }

    /// Starts the break after a round: the long one when it was the fourth.
    pub fn start_break(&mut self, long: bool, now: i64) { self.start(if long { LONG_BREAK_SECONDS } else { BREAK_SECONDS }, true, now); }

    /// Pauses a running timer, keeping the time left.
    pub fn pause(&mut self, now: i64) {
        if let Some(t) = self.timer.as_mut().filter(|t| t.ends_at.is_some()) {
            t.left = Some(left_of(t, now));
            t.ends_at = None;
        }
    }

    /// Continues a paused timer.
    pub fn resume(&mut self, now: i64) {
        if let Some(t) = self.timer.as_mut().filter(|t| t.left.is_some()) {
            t.ends_at = Some(now + i64::from(t.left.take().unwrap_or(0)) * 1000);
        }
    }

    /// Stops the timer (nothing counts, nothing is offered).
    pub fn stop(&mut self) { self.timer = None; }

    /// Call at least once a second (or at `ends_at`): when the timer has run out it is finished (a round counts toward
    /// today, a break does not) and the event says what to tell.
    pub fn tick(&mut self, now: i64, local: Local) -> Option<Event> {
        let t = self.timer.filter(|t| t.ends_at.is_some_and(|e| now >= e))?;
        self.timer = None;
        self.done = Some(finished(self.done.as_ref(), &t, now, local));
        Some(if t.is_break { Event::BreakOver(t.seconds) } else { Event::RoundDone(t.seconds) })
    }

    /// When the running timer ends, for a wake-up (None: nothing running).
    pub fn ends_at(&self) -> Option<i64> { self.timer.and_then(|t| t.ends_at) }

    /// Seconds left for the dial and the island line (the next round's length when idle is the page's own field).
    pub fn left(&self, now: i64) -> Option<u32> { self.timer.map(|t| left_of(&t, now)) }

    /// How much of the ring is left, 1 down to 0 (1 when idle).
    pub fn progress(&self, now: i64) -> f64 {
        self.timer.map_or(1.0, |t| f64::from(left_of(&t, now)) / f64::from(t.seconds))
    }

    /// Whether a round is running now: the focus guard acts and the focus sound plays only then (not on a break, not paused).
    pub fn focusing(&self) -> bool { self.timer.is_some_and(|t| t.left.is_none() && !t.is_break) }

    /// Rounds finished in this cycle (0 to 3): which round is next or running.
    pub fn in_cycle(&self, now: i64, local: Local) -> u32 { self.today(now, local) % ROUNDS }

    /// Rounds finished today.
    pub fn today(&self, now: i64, local: Local) -> u32 {
        self.done.as_ref().filter(|d| d.day == local.day_key(now)).map_or(0, |d| d.today)
    }

    /// The label while a timer exists: "Round 2 of 4", "Paused" or "On a break".
    pub fn status(&self, now: i64, local: Local) -> Option<Status> {
        let t = self.timer?;
        Some(if t.is_break { Status::Break } else if t.left.is_some() { Status::Paused } else { Status::Round { n: self.in_cycle(now, local) + 1, total: ROUNDS } })
    }

    /// What to offer now: for half an hour after a timer ran out and while none runs.
    pub fn offer(&self, now: i64, local: Local) -> Option<Offer> {
        let d = self.done.as_ref().filter(|d| self.timer.is_none() && now - d.at < OFFER_MS)?;
        let today = self.today(now, local);
        let long = !d.was_break && today > 0 && today.is_multiple_of(ROUNDS);
        Some(Offer { was_break: d.was_break, today: d.today, round_seconds: d.round, break_seconds: (!d.was_break).then_some(if long { LONG_BREAK_SECONDS } else { BREAK_SECONDS }) })
    }
}

fn left_of(t: &Timer, now: i64) -> u32 {
    t.left.unwrap_or_else(|| round_js(((t.ends_at.unwrap_or(now) - now) as f64) / 1000.0).max(0) as u32)
}

/// A timer ran out: a round counts toward today (a break does not), and its length is offered again.
fn finished(prev: Option<&Done>, t: &Timer, now: i64, local: Local) -> Done {
    let day = local.day_key(now);
    let before = prev.filter(|p| p.day == day).map_or(0, |p| p.today);
    Done { at: now, was_break: t.is_break, round: if t.is_break { prev.map_or(DEFAULT_ROUND, |p| p.round) } else { t.seconds }, today: before + u32::from(!t.is_break), day }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;

    const L: Local = Local { tz_min: 0 };

    #[test]
    fn a_finished_round_counts_toward_today_and_is_offered_again_a_break_does_not_count() {
        let mut f = Focus::default();
        f.start(1500, false, at(10, 0));
        assert_eq!(f.tick(at(10, 24), L), None);
        assert_eq!(f.tick(at(10, 25), L), Some(Event::RoundDone(1500)));
        let d = f.done.clone().unwrap();
        assert_eq!((d.today, d.round, d.was_break), (1, 1500, false));
        f.start(300, true, at(10, 30));
        assert_eq!(f.tick(at(10, 35), L), Some(Event::BreakOver(300)));
        let d = f.done.clone().unwrap();
        assert_eq!((d.today, d.round, d.was_break), (1, 1500, true));
        f.start(2700, false, at(11, 0));
        f.tick(at(11, 45), L);
        let d = f.done.clone().unwrap();
        assert_eq!((d.today, d.round), (2, 2700));
        f.start(1500, false, at(9, 0) + crate::DAY_MS);
        f.tick(at(9, 25) + crate::DAY_MS, L);
        assert_eq!(f.done.unwrap().today, 1); // a new day
    }

    #[test]
    fn pause_resume_stop_and_the_time_left() {
        let mut f = Focus::default();
        assert!(!f.start(0, false, 0) && !f.start(MAX_SECONDS + 1, false, 0) && !f.start_minutes(601, 0) && !f.start_minutes(0, 0));
        assert!(f.start_minutes(10, 70_000 - 600_000));
        assert_eq!((f.left(70_000 - 540_000), f.focusing()), (Some(540), true));
        f.pause(70_000 - 540_000 + 1);
        assert_eq!((f.left(99_999_999), f.focusing(), f.ends_at()), (Some(540), false, None)); // paused: no time passes
        assert_eq!(f.tick(99_999_999, L), None);
        f.resume(1_000_000);
        assert_eq!((f.ends_at(), f.left(1_000_000)), (Some(1_540_000), Some(540)));
        assert!((f.progress(1_000_000) - 0.9).abs() < 1e-9);
        f.stop();
        assert_eq!((f.timer, f.progress(0), f.left(0)), (None, 1.0, None));
        assert!(f.done.is_none()); // stopped, not finished: nothing offered
    }

    #[test]
    fn rounds_of_four_a_long_break_after_the_fourth_and_the_offer() {
        let mut f = Focus::default();
        let mut now = at(9, 0);
        for i in 1..=4 {
            f.start(1500, false, now);
            assert_eq!(f.status(now, L), Some(Status::Round { n: i, total: 4 }));
            assert!(f.focusing());
            now += 1500 * 1000;
            f.tick(now, L);
            let o = f.offer(now + 1000, L).unwrap();
            assert_eq!((o.was_break, o.today, o.round_seconds), (false, i, 1500));
            assert_eq!(o.break_seconds, Some(if i == 4 { LONG_BREAK_SECONDS } else { BREAK_SECONDS }));
            if i < 4 { f.start_break(false, now); assert_eq!(f.status(now, L), Some(Status::Break)); assert!(!f.focusing()); now += 300_000; f.tick(now, L); }
        }
        assert_eq!(f.in_cycle(now, L), 0); // the fifth round is round 1 again
        f.start_break(true, now);
        assert_eq!(f.timer.unwrap().seconds, 900);
        f.pause(now);
        assert_eq!(f.status(now, L), Some(Status::Break)); // a paused break still says break
        f.stop();
        f.start(1500, false, now);
        f.pause(now);
        assert_eq!(f.status(now, L), Some(Status::Paused));
        // after a break: another, and no break; offered only for half an hour
        f.stop();
        f.done = Some(Done { at: now, was_break: true, round: 1500, today: 4, day: L.day_key(now) });
        assert_eq!(f.offer(now, L).unwrap().break_seconds, None);
        assert_eq!(f.offer(now + 30 * 60_000, L), None);
    }
}
