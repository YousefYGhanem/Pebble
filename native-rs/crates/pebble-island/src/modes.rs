// Which size the island takes, and how big that is (app/renderer/island/layout.ts).
//   tucked  a thin line at the top edge
//   resting the eyes only (nothing going on)
//   medium  one line: what the busiest session does, or a peek
//   ask     a session waits for Allow / Deny
//   open    the full page
use pebble_core::settings::Island as IslandSettings;
use pebble_state::{Session, Status};
use pebble_ui::spring::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Tucked, Resting, Medium, Ask, Open }

fn rank_of(s: Status) -> u8 { match s { Status::Question => 4, Status::Error => 3, Status::Running => 2, Status::Done => 1, Status::Ready => 0 } }

/// A stop (an error, a usage limit) shows this long by itself, seen or not: then the small island goes quiet again.
pub const STOPPED_SHOWS_MS: i64 = 15_000;

/// Busiest first. The small island shows "done" for done_seconds and "stopped" for STOPPED_SHOWS_MS, looked at or not,
/// then they count as ready. Open, they stay until you have seen them (and done_seconds more).
pub fn rank(sessions: &[Session], done_seconds: f64, now: i64, open: bool) -> Vec<Session> {
    let done_ms = (done_seconds * 1000.0) as i64;
    let quiet = |s: &Session| {
        matches!(s.status, Status::Done | Status::Error)
            && (s.seen_at.is_some_and(|t| now - t > done_ms)
                || !open && now - s.stopped_at.unwrap_or(s.at) > if s.status == Status::Error { STOPPED_SHOWS_MS } else { done_ms })
    };
    let mut out: Vec<Session> = sessions.iter().map(|s| if quiet(s) { Session { status: Status::Ready, ..s.clone() } } else { s.clone() }).collect();
    out.sort_by(|a, b| rank_of(b.status).cmp(&rank_of(a.status)).then(b.at.cmp(&a.at)));
    out
}

/// extra: something else wants the one-line island (a peek; later music, a timer, a drop).
pub fn mode_for(tucked: bool, open: bool, sessions: &[Session], extra: bool) -> Mode {
    let waiting = sessions.iter().any(|s| s.ask.is_some());
    if tucked && !waiting { return Mode::Tucked } // a question always brings the island back
    if open { return Mode::Open }
    if waiting { return Mode::Ask }
    if extra || sessions.iter().any(|s| s.status != Status::Ready) { return Mode::Medium }
    Mode::Resting
}

/// The tallest page; it fits the window with room for the floating offset and the shadow.
pub const MAX_OPEN_HEIGHT: f32 = 420.0;

/// content_h: the measured height of the ask card / open page.
pub fn size_for(mode: Mode, s: &IslandSettings, content_h: f32) -> Rect {
    match mode {
        Mode::Tucked => Rect { w: 120.0, h: 4.0, r: 2.0 },
        Mode::Resting => Rect { w: s.resting_width as f32, h: s.resting_height as f32, r: s.resting_height as f32 / 2.0 },
        Mode::Medium => Rect { w: s.width as f32, h: s.height as f32, r: s.height as f32 / 2.0 },
        Mode::Ask => Rect { w: s.ask_width as f32, h: (s.height as f32).max(content_h), r: 28.0 },
        Mode::Open => Rect { w: s.open_width as f32, h: MAX_OPEN_HEIGHT.min(content_h.max(120.0)), r: 30.0 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pebble_state::{Ask, Json};

    fn s(id: &str, status: Status, at: i64) -> Session { Session { id: id.into(), status, at, ..Default::default() } }

    #[test]
    fn busiest_first_and_seen_stops_go_quiet() {
        let list = [s("a", Status::Running, 1), s("b", Status::Question, 0), s("c", Status::Done, 9_000)];
        let r = rank(&list, 4.0, 10_000, false);
        assert_eq!(r.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["b", "a", "c"]);
        let seen = Session { seen_at: Some(1_000), ..s("c", Status::Done, 5) };
        assert_eq!(rank(&[seen], 4.0, 10_000, true)[0].status, Status::Ready);
        // nobody looked: the small island lets go of it, the open one still has it; later events (at) don't hold it
        let done = Session { stopped_at: Some(0), ..s("d", Status::Done, 9_000) };
        assert_eq!(rank(std::slice::from_ref(&done), 4.0, 3_000, false)[0].status, Status::Done);
        assert_eq!(rank(std::slice::from_ref(&done), 4.0, 10_000, false)[0].status, Status::Ready);
        assert_eq!(rank(&[done], 4.0, 10_000, true)[0].status, Status::Done);
        let stopped = Session { stopped_at: Some(0), ..s("e", Status::Error, 0) };
        assert_eq!(rank(std::slice::from_ref(&stopped), 4.0, 14_000, false)[0].status, Status::Error);
        assert_eq!(rank(&[stopped], 4.0, 16_000, false)[0].status, Status::Ready);
    }

    #[test]
    fn a_question_brings_the_island_back() {
        let asking = Session { ask: Some(Ask::Plan { input: Json::new(), plan: "x".into() }), ..s("a", Status::Question, 0) };
        assert_eq!(mode_for(true, false, &[], false), Mode::Tucked);
        assert_eq!(mode_for(true, false, std::slice::from_ref(&asking), false), Mode::Ask);
        assert_eq!(mode_for(false, true, &[asking], false), Mode::Open);
        assert_eq!(mode_for(false, false, &[s("a", Status::Running, 0)], false), Mode::Medium);
        assert_eq!(mode_for(false, false, &[s("a", Status::Ready, 0)], false), Mode::Resting);
        assert_eq!(mode_for(false, false, &[], true), Mode::Medium);
    }

    #[test]
    fn sizes_follow_the_settings() {
        let i = pebble_core::settings::Settings::default().island;
        assert_eq!(size_for(Mode::Open, &i, 900.0).h, MAX_OPEN_HEIGHT);
        assert_eq!(size_for(Mode::Open, &i, 50.0).h, 120.0);
        assert_eq!(size_for(Mode::Ask, &i, 10.0).h, i.height as f32);
        assert_eq!(size_for(Mode::Tucked, &i, 0.0).w, 120.0);
    }
}
