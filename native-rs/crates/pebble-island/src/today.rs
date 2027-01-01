// The day as one line (app/shared/today.ts dayLine): your events, to-dos, timers, the next prayer and the focus round,
// each at its hour.
use crate::day::Day;
use pebble_core::time::{civil, local_to_utc, utc_offset_minutes};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Event, Task, Timer, Prayer, Focus }

#[derive(Clone, Debug, PartialEq)]
pub struct Mark { pub kind: Kind, pub at: i64, pub end: Option<i64>, pub text: String, pub done: bool }

/// `next`: the next thing, by its place in `marks`
#[derive(Clone, Debug, PartialEq)]
pub struct DayLine { pub from: i64, pub to: i64, pub marks: Vec<Mark>, pub next: Option<usize> }

/// 8:00 to 20:00, longer when something is earlier or later.
pub fn day_line(d: &Day, now: i64) -> DayLine {
    let (y, m, day) = civil((now + i64::from(utc_offset_minutes(now)) * 60_000).div_euclid(86_400_000));
    let hour = |h: u32| local_to_utc(y, m, day, h, 0, 0);
    let mark = |kind, at, text: &str, done| Mark { kind, at, end: None, text: text.into(), done };
    let mut marks: Vec<Mark> = d.widgets.iter().flat_map(|w| &w.events).map(|(text, at)| mark(Kind::Event, *at, text, false)).collect();
    marks.extend(d.tasks.iter().filter_map(|t| if t.done { t.done_at } else { t.due }.map(|at| mark(Kind::Task, at, &t.text, t.done))));
    marks.extend(d.timers.iter().map(|t| mark(Kind::Timer, t.ends_at, &t.name, false)));
    marks.extend(d.prayer.iter().map(|(name, at)| mark(Kind::Prayer, *at, name, false)));
    if let Some(f) = d.focus.as_ref().filter(|f| !f.paused) {
        let end = now + f.left_s * 1000;
        marks.push(Mark { end: Some(end), ..mark(Kind::Focus, end - f.total_s * 1000, "", false) });
    }
    marks.retain(|m| m.at >= hour(0) && m.at < hour(24));
    marks.sort_by_key(|m| m.at);
    let first = marks.iter().map(|m| m.at).fold(now, i64::min);
    let last = marks.iter().map(|m| m.end.unwrap_or(m.at)).fold(now, i64::max);
    let from = (0..=8).rev().map(hour).find(|h| *h <= first).unwrap_or_else(|| hour(0));
    let to = (20..24).map(hour).find(|h| *h >= last).unwrap_or_else(|| hour(24));
    let next = marks.iter().position(|m| m.kind != Kind::Focus && !m.done && m.at > now);
    DayLine { from, to, marks, next }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::day::{Focus, Task};
    use crate::widgets::Widget;

    #[test]
    fn the_day_is_as_long_as_what_is_in_it() {
        let at = |h, m| local_to_utc(2026, 11, 7, h, m, 0);
        let now = at(10, 0);
        let empty = day_line(&Day::default(), now);
        assert_eq!((empty.from, empty.to, empty.marks.len()), (at(8, 0), at(20, 0), 0));
        let task = |text: &str, due, done_at: Option<i64>| Task { id: text.into(), text: text.into(), due, daily: false, done: done_at.is_some(), done_at };
        let focus = Focus { left_s: 600, total_s: 1500, paused: false, on_break: false, round: 0, rounds: 4 };
        let mut d = Day {
            tasks: vec![task("call Sam", Some(at(22, 30)), None), task("tomorrow", Some(at(22, 30) + 86_400_000), None), task("early", None, Some(at(6, 20)))],
            focus: Some(focus.clone()),
            widgets: vec![Widget { events: vec![("Design review".into(), at(10, 5)), ("missed".into(), at(9, 0))], ..Widget::default() }],
            ..Day::default()
        };
        let l = day_line(&d, now);
        assert_eq!(l.marks.iter().map(|m| m.text.as_str()).collect::<Vec<_>>(), ["early", "missed", "", "Design review", "call Sam"]);
        assert_eq!((l.from, l.to, l.next), (at(6, 0), at(23, 0), Some(3)));
        d = Day { prayer: Some(("fajr".into(), at(5, 0) + 86_400_000)), focus: Some(Focus { paused: true, ..focus }), ..Day::default() };
        let late = day_line(&d, at(23, 40));
        assert_eq!((late.to, late.marks.len()), (at(24, 0), 0), "tomorrow's prayer and a paused round are not on it");
    }
}
