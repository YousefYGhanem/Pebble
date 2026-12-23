// The small rules of how the island feels, kept out of the drawing so they can be tested: when hover opens it, which
// way a page slides in, Pip's mood, the battery chip's colour, the album colour, what a screen reader is told.
use crate::pip::Mood;
use pebble_core::t;
use pebble_state::{Ask, Session, Status};
use pebble_ui::gfx::Image;
use pebble_ui::Color;
use std::time::Duration;

/// Hover opens only below this pointer speed (px/ms): a pointer passing on its way to a tab is not meant for the island.
pub const SLOW_PX_PER_MS: f32 = 0.6;

/// Quick at first, then settling (0 to 1 over 0 to 1).
pub fn ease_out(k: f32) -> f32 { 1.0 - (1.0 - k.clamp(0.0, 1.0)).powi(3) }

/// The pointer's speed between two moves (Electron: no move for 200 ms counts as stopped).
pub fn pointer_speed(dx: f32, dy: f32, dt: Duration) -> f32 {
    let ms = dt.as_secs_f32() * 1000.0;
    if ms <= 0.0 || ms > 200.0 { 0.0 } else { dx.hypot(dy) / ms }
}

/// Reduced motion: your setting, or with "system" what Windows says about animations.
pub fn reduced_for(mode: &str, system_animations: bool) -> bool { mode == "reduced" || (mode == "system" && !system_animations) }

/// Windows' "Show animations" (Settings → Accessibility → Visual effects); true when it cannot be read.
pub fn system_animations() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
    let mut on = windows::core::BOOL(1);
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    ok.is_err() || on.as_bool()
}

/// A new page slides in from the side it sits on in the page row: how far it still is from its place, 24 px at the start.
pub fn slide_offset(dir: f32, elapsed_s: f32, reduced: bool) -> f32 {
    const SECONDS: f32 = 0.24;
    if reduced || !(0.0..SECONDS).contains(&elapsed_s) { return 0.0 }
    let p = elapsed_s / SECONDS;
    24.0 * dir * (1.0 - p).powi(3)
}

/// The new page fades in while it slides (as in Electron): its opacity, 0.15 at the start.
pub fn slide_alpha(elapsed_s: f32, reduced: bool) -> f32 {
    const SECONDS: f32 = 0.24;
    if reduced || !(0.0..SECONDS).contains(&elapsed_s) { return 1.0 }
    0.15 + 0.85 * (1.0 - (1.0 - elapsed_s / SECONDS).powi(3))
}

/// Slide direction going from page index `from` to `to` (Electron: the same page or a later one slides in from the right).
pub fn slide_dir(from: usize, to: usize) -> f32 { if to >= from { 1.0 } else { -1.0 } }

/// The tucked line is dashed when stopped and dotted when it needs you: the pieces that stay (x, width) in a line
/// from x to x + w. Anything else is one piece.
pub fn tucked_pieces(x: f32, w: f32, status: Status) -> Vec<(f32, f32)> {
    let (step, gap) = match status { Status::Error => (14.0, 5.0), Status::Question => (7.0, 3.0), _ => return vec![(x, w)] };
    let mut out = vec![];
    let mut at = x;
    let mut g = x + step;
    while g < x + w - step {
        out.push((at, g - at));
        at = g + gap;
        g += step;
    }
    out.push((at, x + w - at));
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone { Plain, Low, Charging }

/// The battery chip: red at 15% or less (unless charging), green while charging.
pub fn battery_tone(level: u8, charging: bool) -> Tone {
    if charging { Tone::Charging } else if level <= 15 { Tone::Low } else { Tone::Plain }
}

/// What Pip feels, most pressing first (shared/pip.ts moodFor).
pub struct MoodIn {
    pub pokes: usize,
    pub since_love: f32,
    pub since_happy: f32,
    pub since_worry: f32,
    pub status: Status,
    pub playing: bool,
    pub hovering: bool,
    pub sleepy: bool,
}

pub fn mood_for(m: &MoodIn) -> Mood {
    if m.pokes >= 6 { return Mood::Dizzy }
    if m.pokes >= 3 { return Mood::Grumpy }
    if m.since_love < 2.5 { return Mood::Love }
    if m.since_happy < 3.0 { return Mood::Happy }
    if m.since_worry < 4.0 { return Mood::Alert }
    match m.status {
        Status::Error => return Mood::Sad,
        Status::Question => return Mood::Alert,
        Status::Running => return Mood::Focused,
        _ => {}
    }
    if m.playing { Mood::Dancing } else if m.hovering { Mood::Curious } else if m.sleepy { Mood::Sleepy } else { Mood::Idle }
}

/// Idle for `sleepAfterMinutes` (Settings → Pip): he falls asleep.
pub fn sleepy(idle_s: u64, after_minutes: f64) -> bool { idle_s as f64 >= after_minutes * 60.0 }

/// The album's colour, "r, g, b" as in Electron: colourful pixels count more than grey ones, and dark covers still glow.
pub fn album_colour(img: &Image) -> Option<Color> {
    let (mut r, mut g, mut b, mut n) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for p in img.bgra.as_chunks::<4>().0.iter().step_by(((img.width * img.height) / 256).max(1) as usize) {
        if p[3] == 0 { continue }
        let (pr, pg, pb) = (p[2] as f32, p[1] as f32, p[0] as f32);
        let w = 1.0 + (pr.max(pg).max(pb) - pr.min(pg).min(pb)) / 32.0;
        (r, g, b, n) = (r + pr * w, g + pg * w, b + pb * w, n + w);
    }
    if n == 0.0 { return None }
    let (r, g, b) = (r / n, g / n, b / n);
    let lift = (150.0 / r.max(g).max(b).max(1.0)).max(1.0);
    let c = |v: f32| (v * lift).round().min(255.0) as u8;
    Some(Color::rgb(c(r), c(g), c(b)))
}

/// The cover as a 32×18 wash for the Music page: blurred, its colours fading out to the right (stretched over the
/// island, those few pixels are as soft as a real blur, and drawing them costs nothing).
pub fn wash(img: &Image) -> Image {
    const W: usize = 32;
    const H: usize = 18;
    let (iw, ih) = (img.width.max(1) as usize, img.height.max(1) as usize);
    // the middle of the cover, as wide as it is, in the wash's shape
    let part = (iw * H / W).min(ih).max(1);
    let top = (ih - part) / 2;
    let mut px: Vec<[f32; 3]> = (0..W * H).map(|i| {
        let p = ((top + (i / W) * part / H) * iw + (i % W) * iw / W) * 4;
        [0, 1, 2].map(|k| f32::from(img.bgra.get(p + k).copied().unwrap_or(0)))
    }).collect();
    for _ in 0..3 {
        let from = px.clone();
        for y in 0..H { for x in 0..W {
            let (mut sum, mut n) = ([0.0; 3], 0.0);
            for yy in y.saturating_sub(2)..(y + 3).min(H) { for xx in x.saturating_sub(2)..(x + 3).min(W) {
                for k in 0..3 { sum[k] += from[yy * W + xx][k]; }
                n += 1.0;
            } }
            px[y * W + x] = sum.map(|v| v / n);
        } }
    }
    let bgra = px.iter().enumerate().flat_map(|(i, c)| {
        let a = (1.0 - (i % W) as f32 / (W as f32 * 0.8)).max(0.0);
        [(c[0] * a) as u8, (c[1] * a) as u8, (c[2] * a) as u8, (255.0 * a) as u8]
    }).collect();
    Image { width: W as u32, height: H as u32, bgra: std::sync::Arc::new(bgra) }
}

/// What a screen reader is told when a session changes: (text, urgent). Done and stopped wait their turn (polite);
/// a question interrupts (assertive).
pub fn announcement(s: &Session, before: Option<Status>) -> Option<(String, bool)> {
    let project = s.project.as_str();
    if s.ask.is_some() && before != Some(Status::Question) {
        let text = match &s.ask { Some(Ask::Permission { summary, .. }) => summary.as_str(), _ => s.detail.as_str() };
        return Some((t("i.sr.asks", &[("project", project), ("text", text)]), true));
    }
    match (s.status, before) {
        (Status::Done, Some(b)) if b != Status::Done => Some((t("i.sr.done", &[("project", project)]), false)),
        (Status::Error, Some(b)) if b != Status::Error => Some((t("i.sr.stopped", &[("project", project)]), false)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(status: Status, ask: Option<Ask>) -> Session {
        Session { project: "pebble".into(), status, ask, detail: "Which one?".into(), ..Default::default() }
    }

    #[test]
    fn hover_waits_for_a_slow_pointer() {
        assert!(pointer_speed(30.0, 40.0, Duration::from_millis(10)) > SLOW_PX_PER_MS); // 5 px/ms
        assert!(pointer_speed(3.0, 4.0, Duration::from_millis(100)) < SLOW_PX_PER_MS); // 0.05 px/ms
        assert_eq!(pointer_speed(300.0, 0.0, Duration::from_millis(300)), 0.0); // stood still, then moved
    }

    #[test]
    fn system_motion_follows_windows() {
        assert!(reduced_for("reduced", true));
        assert!(reduced_for("system", false));
        assert!(!reduced_for("system", true));
        assert!(!reduced_for("full", false));
    }

    #[test]
    fn pages_slide_from_their_side() {
        assert_eq!(slide_offset(1.0, 0.0, false), 24.0);
        assert_eq!(slide_offset(-1.0, 0.0, false), -24.0);
        assert_eq!(slide_offset(1.0, 0.0, true), 0.0);
        assert_eq!(slide_offset(1.0, 0.3, false), 0.0);
        assert_eq!((slide_dir(2, 5), slide_dir(5, 2)), (1.0, -1.0));
    }

    #[test]
    fn tucked_line_is_cut_by_state() {
        assert_eq!(tucked_pieces(0.0, 100.0, Status::Running), vec![(0.0, 100.0)]);
        let dashed = tucked_pieces(0.0, 100.0, Status::Error);
        let dotted = tucked_pieces(0.0, 100.0, Status::Question);
        assert_eq!(dashed[0], (0.0, 14.0));
        assert_eq!(dashed[1].0, 19.0); // a 5 px gap
        assert!(dotted.len() > dashed.len());
        assert!(dotted.iter().all(|(_, w)| *w > 0.0));
    }

    #[test]
    fn battery_goes_red_and_green() {
        assert_eq!(battery_tone(15, false), Tone::Low);
        assert_eq!(battery_tone(16, false), Tone::Plain);
        assert_eq!(battery_tone(5, true), Tone::Charging);
    }

    fn feel(status: Status) -> MoodIn {
        MoodIn { pokes: 0, since_love: 99.0, since_happy: 99.0, since_worry: 99.0, status, playing: false, hovering: false, sleepy: false }
    }

    #[test]
    fn mood_priority() {
        assert_eq!(mood_for(&MoodIn { playing: true, sleepy: true, hovering: true, ..feel(Status::Ready) }), Mood::Dancing);
        assert_eq!(mood_for(&MoodIn { sleepy: true, hovering: true, ..feel(Status::Ready) }), Mood::Curious);
        assert_eq!(mood_for(&MoodIn { sleepy: true, ..feel(Status::Ready) }), Mood::Sleepy);
        assert_eq!(mood_for(&MoodIn { playing: true, ..feel(Status::Running) }), Mood::Focused); // an agent beats music
        assert_eq!(mood_for(&MoodIn { since_happy: 1.0, playing: true, ..feel(Status::Error) }), Mood::Happy); // moments beat state
        assert_eq!(mood_for(&MoodIn { pokes: 3, since_love: 0.0, ..feel(Status::Ready) }), Mood::Grumpy);
        assert_eq!(mood_for(&MoodIn { pokes: 6, ..feel(Status::Ready) }), Mood::Dizzy);
        assert!(sleepy(600, 10.0) && !sleepy(599, 10.0));
    }

    #[test]
    fn album_colour_lifts_dark_covers() {
        let dark = Image { width: 2, height: 2, bgra: std::sync::Arc::new([20u8, 10, 40, 255].repeat(4)) }; // b, g, r, a
        let c = album_colour(&dark).unwrap();
        assert_eq!(c, Color::rgb(150, 38, 75));
        let empty = Image { width: 1, height: 1, bgra: std::sync::Arc::new(vec![0, 0, 0, 0]) };
        assert_eq!(album_colour(&empty), None);
        let w = wash(&dark);
        assert_eq!((w.bgra.len(), &w.bgra[..4], w.bgra[31 * 4 + 3]), (32 * 18 * 4, &[20u8, 10, 40, 255][..], 0), "the cover's colour on the left, nothing on the right");
    }

    #[test]
    fn screen_reader_texts() {
        let ask = session(Status::Question, Some(Ask::Permission { tool: "Bash".into(), summary: "Run ls".into(), input: Default::default(), can_always: false }));
        assert_eq!(announcement(&ask, Some(Status::Running)), Some(("pebble needs you: Run ls".into(), true)));
        assert_eq!(announcement(&ask, Some(Status::Question)), None);
        assert_eq!(announcement(&session(Status::Done, None), Some(Status::Running)), Some(("pebble is done".into(), false)));
        assert_eq!(announcement(&session(Status::Error, None), Some(Status::Running)), Some(("pebble stopped with an error".into(), false)));
        assert_eq!(announcement(&session(Status::Done, None), None), None); // first sight is not news
    }
}
