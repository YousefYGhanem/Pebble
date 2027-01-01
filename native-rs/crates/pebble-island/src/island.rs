// The island (app/renderer/island/App.svelte): its modes and springs, Pip and his moods, the one-line island, the ask
// card and the open page, drawn in a window that never resizes. The app feeds it the hub's sessions and the mouse and
// keyboard, steps it every frame while something moves, and carries out what it asks for (Effect).
use crate::agents::{self, Page};
use crate::day::{Day, Do, Lit, PageId, SURE, View, Views};
use crate::pages;
use crate::modes::{self, Mode};
use crate::feel::{self, Tone};
use crate::light::Track;
use crate::pip::{self, Mood, PipLook};
use crate::skins;
use crate::pearl::{self, Tint};
use crate::shape::{self, BUMP_ROOM, Box, Bump};
use crate::ui::{Action, FieldId, Hit, Pal, SliderId, Style, Ui};
use crate::words;
use pebble_core::settings::Settings;
use pebble_core::t;
use pebble_core::theme::Theme;
use pebble_state::{Agent, Answer, Ask, Choice, HistoryItem, Session, Status, Usage};
use pebble_ui::a11y::{Item, Role};
use pebble_ui::field::Field;
use pebble_ui::gfx::{Affine, Canvas, Font};
use pebble_ui::layout::Frame;
use pebble_ui::spring::{Rect, RectSpring, Spring, content_opacity, jelly};
use pebble_ui::{Color, Gfx, Surface};
use std::collections::{BTreeMap, HashMap};
use windows::core::Result;

/// Room around the biggest island: the shadow and jelly overshoot.
const MARGIN: f32 = 72.0;
/// How far a kick wobbles the island and Pip (spring.ts `jelly` default: 6 %).
const JELLY: f32 = 0.06;
pub const WINDOW_HEIGHT: f32 = 480.0;
pub fn window_width(s: &Settings) -> f32 { (s.island.open_width.max(s.island.ask_width).max(s.island.width)) as f32 + 2.0 * MARGIN }

pub const A11Y_ROOT: u64 = 1;
pub const A11Y_ISLAND: u64 = 2;
const A11Y_PIP: u64 = 3;
const A11Y_LINE: u64 = 4;
const A11Y_SAY: u64 = 5;
const A11Y_ALERT: u64 = 6;
/// controls get ids from here up, in drawing order
const A11Y_CONTROLS: u64 = 100;

const DOT: Rect = Rect { w: 14.0, h: 0.0, r: 7.0 };

/// What the island asks the app to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Answer(String, Answer),
    Reply(String, String),
    Jump(String),
    Dismiss(String),
    Seen(Vec<String>),
    /// the island wants the keyboard (a field was clicked)
    TakeKeyboard,
    /// give the keyboard back to the app that had it (Esc, closing)
    Release,
    /// the goodbye finished (quitting)
    Gone,
    /// something a page asks for (play, a note saved, a file opened…)
    Do(Do),
    /// Pip's voice (pebble_win::sound::play_chirp), when sounds are on
    Chirp(&'static str),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase { Hello, Normal, Bye, Gone }

/// A peek: an icon in a ring, a title over a short line, a value on the right (a usage limit near…).
#[derive(Clone, Debug, PartialEq)]
pub struct Peek { pub icon: &'static str, pub title: String, pub sub: String, pub value: String, pub ring: f32, pub warn: bool }

/// How long a clicked button shows pressed (s).
const PRESSED: f32 = 0.12;

pub struct Island {
    pub settings: Settings,
    pub theme: Theme,
    pal: Pal,
    pub sessions: Vec<Session>,
    pub usage: Vec<(Agent, Usage)>,
    pub history: Vec<HistoryItem>,
    pub open: bool,
    pub tucked: bool,
    pub phase: Phase,
    pub page: Page,
    /// the open island's page
    pub page_id: PageId,
    pub day: Day,
    pub chat: crate::chat::Chat,
    views: Views,
    /// what is on its way to a new place
    glide: crate::surface::Glide,
    /// a control pressed and not yet let go: a slider being dragged, a shelf file that may be dragged out
    press: Option<(f32, f32, Hit)>,
    /// a button just clicked (island seconds, its frame): drawn pressed for a moment
    pressed_at: Option<(f32, pebble_ui::layout::Frame)>,
    /// the note editor changed at (island seconds), not yet saved
    note_dirty: Option<f32>,
    /// when each session finished or stopped, as the island first saw it (and which turn: its status and start)
    stopped_since: HashMap<String, ((Status, Option<i64>), i64)>,
    last_status: HashMap<String, Status>,
    // motion
    rect: RectSpring,
    top: Spring,
    eyes: Spring,
    eye_dx: Spring,
    eye_y: Spring,
    look_x: Spring,
    look_y: Spring,
    /// the split pill's width: an agent's own small pill left of the island while music holds the line
    split: Spring,
    pip_s: Spring,
    light: crate::light::Light,
    /// the pearl: his colour flows into the next one in step with the light (0–100), his eyes into the next mood's (×100)
    tint: Tint,
    was: Option<Tint>,
    fade: Spring,
    eye: [Spring; 8],
    /// since when the light runs round the edge (island seconds)
    lap_at: Option<f32>,
    /// the pixels it runs along
    track: Option<Track>,
    /// the pixels of the split pill's ring
    ring: Option<Track>,
    poses: pip::Poses,
    /// Pip thinks: how far under the island's top his page keeps a place for him
    stage: Option<f32>,
    /// the finished task's bigger line shows
    was_big: bool,
    /// what the busiest session did at the last step: when it goes quiet by itself the island goes with it
    was_top: Status,
    kick_at: Option<f32>,
    kicked_hello: bool,
    /// when the hello started (island seconds): at start, or again from a test scene
    hello_at: f32,
    /// a test scene holds Pip in this mood
    pub mood_override: Option<Mood>,
    /// a test scene plays: no peeks
    pub in_scene: bool,
    /// a game runs full screen on the island's screen (the app tells)
    game: bool,
    /// …and a question waits: only the thin line shows until you point at it
    game_tuck: bool,
    pub blink_at: f32,
    pub wink: bool,
    // Pip's moods (seconds on the island's clock)
    pokes: Vec<f32>,
    loved_at: f32,
    happy_at: f32,
    worried_at: f32,
    poked_at: f32,
    /// finished tasks (outfits unlock with them) and your own outfits (the outfits folder)
    pip_done: u32,
    custom_outfits: Vec<(String, pip::SvgOutfit)>,
    /// the first start today, for the vines (the app keeps it)
    pub day_start_ms: i64,
    // the mouse and keyboard
    mouse: Option<(f32, f32)>,
    hover_since: Option<f32>,
    left_at: Option<f32>,
    focus: Option<Action>,
    fields: HashMap<FieldId, Field>,
    picked: BTreeMap<(String, usize), Vec<usize>>,
    ask_shown: Option<(String, f32)>,
    peek: Option<(Peek, f32)>,
    /// files are being dragged over the island
    pub dropping: bool,
    /// measured last frame: the ask card's or the page's height
    content_h: f32,
    pub hits: Vec<Hit>,
    /// the toggle shortcut opened the island: focus its first target once the open island is painted
    focus_first: bool,
    effects: Vec<Effect>,
    window_w: f32,
    now_ms: i64,
    t: f32,
    particles: crate::particles::Particles,
    /// where Pip was drawn last (x, y, size): hearts fly from there
    pip_at: (f32, f32, f32),
    /// seconds without mouse or keyboard (the app feeds it): Pip falls asleep after `pip.sleepAfterMinutes`
    idle_s: u64,
    was_sleepy: bool,
    /// the pointer's speed (px/ms) at its last move: hover opens only when it is slow
    speed: f32,
    last_move: Option<(f32, f32, std::time::Instant)>,
    /// Windows' "show animations", for motion.mode "system"
    system_animations: bool,
    /// the page before this one, where it slid in from, and when it started (island seconds)
    slide_prev: Option<PageId>,
    slide: Option<(f32, f32)>,
    /// what a screen reader is told: polite (done, stopped) and assertive (needs you)
    say: String,
    alert: String,
    /// the cover's colour for the rim while music plays
    album: Option<pebble_ui::Color>,
    /// the cover, tiny and blurred: it colours the Music page
    wash: Option<pebble_ui::gfx::Image>,
}

impl Island {
    pub fn new(settings: Settings, theme: Theme, window_w: f32) -> Island {
        let pal = Pal::new(&theme);
        let mut i = Island {
            settings, theme, pal, sessions: vec![], usage: vec![], history: vec![], open: false, tucked: false, phase: Phase::Hello,
            page: Page::default(), page_id: PageId::Home, day: Day::default(), chat: Default::default(), views: Views::default(), glide: Default::default(), press: None, pressed_at: None, note_dirty: None, stopped_since: HashMap::new(), last_status: HashMap::new(),
            rect: RectSpring::new(DOT), top: Spring::new(0.0), eyes: Spring::new(0.0), eye_dx: Spring::new(0.0), eye_y: Spring::new(16.0),
            look_x: Spring::new(0.0), look_y: Spring::new(0.0), split: Spring::new(0.0), pip_s: Spring::new(20.0), light: Default::default(), tint: Tint { color: Color::rgb(0xd9, 0x79, 0x3c), calm: true, dim: false }, was: None, fade: Spring::new(100.0), eye: pearl::eyes(Mood::Idle).map(|v| Spring::new(v * 100.0)), lap_at: None, track: None, ring: None, poses: Default::default(), stage: None, was_big: false, was_top: Status::Ready, kick_at: None, kicked_hello: false, hello_at: 0.0, mood_override: None, in_scene: false, game: false, game_tuck: false, blink_at: -10.0, wink: false,
            pokes: vec![], loved_at: -99.0, happy_at: -99.0, worried_at: -99.0, poked_at: -99.0,
            pip_done: 0, custom_outfits: vec![], day_start_ms: pebble_core::time::now_ms(),
            mouse: None, hover_since: None, left_at: None, focus: None, fields: HashMap::new(), picked: BTreeMap::new(), ask_shown: None, peek: None, dropping: false,
            content_h: 0.0, hits: vec![], focus_first: false, effects: vec![], window_w, now_ms: pebble_core::time::now_ms(), t: 0.0, particles: Default::default(), pip_at: (0.0, 0.0, 0.0),
            idle_s: 0, was_sleepy: false, speed: 0.0, last_move: None, system_animations: feel::system_animations(),
            slide_prev: None, slide: None, say: String::new(), alert: String::new(), album: None, wash: None,
        };
        i.retarget();
        i
    }

    /// Without the hello, every spring at rest (a picture: `--shots`).
    pub fn settle(&mut self) {
        self.phase = Phase::Normal;
        self.retarget();
        for _ in 0..3 {
            // the content's height is measured while drawing: settle, let it draw, settle again
            self.rect.snap(self.target());
            self.eyes = Spring::new(100.0);
            for sp in [&mut self.top, &mut self.eye_dx, &mut self.eye_y, &mut self.pip_s] { *sp = Spring::new(sp.target); }
        }
        self.shine();
        self.light.snap();
        self.still_face();
        self.lap_at = Some(self.t - 1.0);
        self.split = Spring::new(if self.split_status().is_some() { SPLIT_W } else { 0.0 });
    }

    pub fn set_theme(&mut self, settings: Settings, theme: Theme) {
        self.pal = Pal::new(&theme);
        self.window_w = window_width(&settings); // new sizes (Settings → Island): the app resizes the window to match
        self.settings = settings;
        self.theme = theme;
        self.poses.clear();
        self.refresh_system_motion();
        self.retarget();
    }

    /// Windows' "show animations" changed (WM_SETTINGCHANGE) or the settings did: read it again.
    pub fn refresh_system_motion(&mut self) { self.system_animations = feel::system_animations(); }

    /// Seconds without mouse or keyboard (the app feeds it every few seconds): Pip sleeps after `pip.sleepAfterMinutes`
    /// and is glad when you are back.
    pub fn set_idle(&mut self, seconds: u64) {
        self.idle_s = seconds;
        let now = feel::sleepy(seconds, self.settings.pip.sleep_after_minutes);
        if self.was_sleepy && !now { self.cheer("hello"); }
        self.was_sleepy = now;
    }

    pub fn reduced(&self) -> bool { feel::reduced_for(&self.settings.motion.mode, self.system_animations) }

    /// The sessions as the island shows them: stops get their time, then busiest first.
    pub fn shown(&self) -> Vec<Session> {
        let list: Vec<Session> = self.sessions.iter().map(|s| {
            if !matches!(s.status, Status::Done | Status::Error) { return s.clone() }
            Session { stopped_at: self.stopped_since.get(&s.id).map(|x| x.1), ..s.clone() }
        }).collect();
        modes::rank(&list, self.settings.features.done_seconds, self.now_ms, self.open)
    }

    /// A game runs full screen on the island's screen (or stopped).
    pub fn set_game(&mut self, on: bool) { self.game = on; self.game_line(); }

    /// During a game a waiting question is only the thin line (dotted: needs you); pointing at it shows the card.
    fn game_line(&mut self) {
        let want = self.game && !self.open && !self.day.strip && self.mouse.is_none() && self.sessions.iter().any(|s| s.ask.is_some());
        if want != self.game_tuck { self.game_tuck = want; self.retarget(); }
    }

    pub fn mode(&self) -> Mode {
        if self.phase != Phase::Normal { return Mode::Resting }
        if self.game_tuck { return Mode::Tucked }
        modes::mode_for(self.tucked, self.open, &self.shown(), self.peek.is_some() || self.line(&[]) != Line::Quiet)
    }

    /// What the one-line island shows, most pressing first (an agent's line beats a timer, focus and music).
    /// (Electron's order: a drop, a reminder, a peek, a timer, music unless an agent stopped, an agent, focus.)
    fn line(&self, shown: &[Session]) -> Line {
        if self.day.strip { return Line::Strip }
        if self.dropping { return Line::Drop }
        if self.day.reminder.is_some() { return Line::Reminder }
        if self.peek.is_some() { return Line::Peek }
        let busy = shown.first().filter(|s| s.status != Status::Ready);
        if !self.day.timers.is_empty() && busy.is_none() { return Line::Timer }
        if self.day.playing() && !busy.is_some_and(|s| s.status == Status::Error) { return Line::Music }
        if busy.is_some() { return Line::Agent }
        if self.activity().is_some() { return Line::Activity }
        if self.day.focus.is_some() { return Line::Focus }
        Line::Quiet
    }

    /// The agent in the split pill: music holds the one-line island while it works (or just finished).
    fn split_status(&self) -> Option<Status> {
        if self.phase != Phase::Normal || !matches!(self.mode(), Mode::Medium | Mode::Resting) { return None }
        let shown = self.shown();
        if self.line(&shown) != Line::Music { return None }
        shown.first().map(|s| s.status).filter(|s| matches!(s, Status::Running | Status::Question | Status::Done))
    }

    /// A connector's live thing (a match, a call, an upload): it takes the one-line island while it lasts.
    fn activity(&self) -> Option<&crate::widgets::Widget> { self.day.widgets.iter().find(|w| w.kind == crate::widgets::Kind::Activity) }

    /// Resting with the mouse on it: a peek at the time and the weather (chips, if you chose any, already say something).
    fn peeking(&self) -> bool {
        let c = &self.settings.island.chips;
        self.phase == Phase::Normal && self.mouse.is_some() && c.left == "none" && c.right == "none" && self.mode() == Mode::Resting
    }

    /// The small island is about an agent: Pip stands in front, on the left.
    fn agent_line(&self, shown: &[Session]) -> bool { self.mode() == Mode::Medium && self.line(shown) == Line::Agent }

    /// A task just finished: a bigger line for a moment.
    fn big_done(&self, shown: &[Session]) -> bool {
        self.settings.island.compact == "detailed" && shown.first().is_some_and(|s| s.status == Status::Done && self.now_ms - s.at < BIG_DONE_MS) && self.agent_line(shown)
    }

    /// The ask card has room for a big Pip.
    fn big_ask(&self) -> bool { self.settings.island.ask_width >= 380 }

    fn chat_busy(&self) -> bool { self.chat.busy && self.page_id == PageId::Chat && self.mode() == Mode::Open }

    /// Someone works on what you see: a light runs round the edge (none with reduced motion).
    pub fn lapping(&self) -> bool {
        if self.reduced() { return false }
        let shown = self.shown();
        shown.first().is_some_and(|s| s.status == Status::Running) && self.agent_line(&shown) || self.chat_busy()
    }

    /// How far down the window the island reaches (app px).
    pub fn bottom(&self) -> f32 { let b = self.bounds(); b.y + b.h + if b.bump.is_some() { shape::BUMP_ROOM } else { 0.0 } }

    /// How far down anything is drawn while a small island rests in place (app px, the floating look's shadow counted).
    /// None: it moves, is open or throws confetti, so all of the window may be drawn.
    pub fn reach(&self) -> Option<f32> {
        let small = matches!(self.mode(), Mode::Tucked | Mode::Resting | Mode::Medium) && matches!(self.phase, Phase::Normal);
        (small && self.rect.settled() && self.top.settled() && self.kick_at.is_none() && !self.particles.alive()).then(|| self.bottom() + 24.0)
    }

    /// Draws that light, on top of the island (the app draws it apart from the rest, so the island is not drawn again for it).
    pub fn draw_lap(&mut self, s: &mut Surface, scale: f32) {
        let edge = shape::inset(self.bounds(), 1.0);
        let Some(at) = self.lap_at.filter(|_| self.lapping() && edge.w >= 20.0 && edge.h >= 8.0) else { self.track = None; return };
        let lap = self.t / if self.chat_busy() { 3.0 } else { 3.6 };
        let track = Track::of(self.track.take(), s, scale, edge, self.settings.island.style == "notch", 2.0);
        self.light.draw_lap(s, &track, lap.fract(), ((self.t - at) / 0.4).clamp(0.0, 1.0) * self.theme.tokens.light);
        self.track = Some(track);
    }

    /// Pip's light: its colour, how strong (0–100), and where it comes from when that is not Pip (from the centre).
    fn lit(&self) -> (Color, f32, Option<f32>) {
        let (pal, mode, shown, accent) = (&self.pal, self.mode(), self.shown(), self.glow());
        let status = shown.first().map_or(Status::Ready, |s| s.status);
        let song = self.album.unwrap_or(accent);
        let w = self.rect.target().w / 2.0;
        match mode {
            Mode::Ask => (pal.question, 85.0, None),
            Mode::Open => match self.page_id {
                PageId::Music if self.day.music_on && self.day.media.is_some() => (song, 40.0, Some(if pebble_core::i18n::rtl() { w - 100.0 } else { 100.0 - w })),
                PageId::Agents if status != Status::Ready => (pal.status(status), 45.0, None),
                PageId::Chat => (accent, if self.chat.busy { 100.0 } else { 40.0 }, None),
                _ => (accent, 30.0, None),
            },
            Mode::Medium => match self.line(&shown) {
                Line::Strip | Line::Drop => (pal.text, 0.0, None),
                Line::Music => (song, 60.0, Some(26.0 - w)),
                Line::Peek => (if self.peek.as_ref().is_some_and(|p| p.0.warn) { pal.question } else { pal.done }, 40.0, None),
                Line::Reminder => (pal.question, 45.0, None),
                Line::Agent => (pal.status(status), if status == Status::Running { 55.0 } else { 75.0 }, None),
                _ => (accent, 35.0, None),
            },
            _ if mode == Mode::Tucked => (accent, 0.0, None),
            _ if self.pearl() => (accent, if self.peeking() { 24.0 } else { 16.0 }, None),
            _ => (pal.text, if self.peeking() { 18.0 } else { 10.0 }, None),
        }
    }

    fn shine(&mut self) {
        let (color, power, x) = self.lit();
        self.light.aim(color, power, x.unwrap_or(self.eye_dx.target));
        // the pearl's colour: what the agent does, else the song's or his own, paler
        let (shown, mood) = (self.shown(), self.mood());
        let status = shown.first().map_or(Status::Ready, |s| s.status);
        let tint = if status != Status::Ready { Tint { color: self.pal.status(status), calm: false, dim: false } } else {
            Tint { color: self.album.filter(|_| self.line(&shown) == Line::Music).unwrap_or(self.glow()), calm: true, dim: mood == Mood::Sleepy }
        };
        if tint != self.tint {
            self.was = Some(std::mem::replace(&mut self.tint, tint));
            self.fade = Spring { target: 100.0, ..Spring::new(0.0) };
        }
        for (sp, v) in self.eye.iter_mut().zip(pearl::eyes(mood)) { sp.target = v * 100.0; }
    }

    /// The pearl's colour and eyes as they will be.
    fn still_face(&mut self) { for sp in self.eye.iter_mut().chain([&mut self.fade]) { *sp = Spring::new(sp.target); } }

    /// Pip is the glass pearl, who sits in a seat of the island (else the robot).
    fn pearl(&self) -> bool { self.settings.pip.style == "pearl" }

    /// The light where nothing says another colour.
    fn glow(&self) -> Color { if self.pearl() { pearl::resting_glow(self.pal.accent) } else { self.pal.accent } }

    /// The game strip's items: what this PC gives of the chosen readings.
    fn strip_items(&self) -> (Vec<String>, bool) {
        let top = self.shown().into_iter().next().filter(|s| s.status != Status::Ready).map(|s| s.project);
        let song = self.day.media.as_ref().filter(|m| m.playing && self.day.music_on).map(|m| m.title.clone());
        let items = &self.settings.strip.items;
        let list = items.iter().filter_map(|i| crate::widgets::strip_item(i, self.now_ms, self.day.cpu, self.day.ram, self.day.sensors, top.as_deref(), song.as_deref())).collect();
        (list, items.iter().any(|i| i == "agent" || i == "music"))
    }

    /// Chips left and right of Pip on the resting island ("time", "cpu", "ram", "prayer", "battery", a widget).
    fn chips(&self) -> [Option<(String, Tone)>; 2] {
        let c = &self.settings.island.chips;
        [&c.left, &c.right].map(|k| match k.as_str() {
            "battery" => self.day.battery.map(|(level, charging)| (format!("{}{level}%", if charging { "⚡" } else { "" }), feel::battery_tone(level, charging))),
            k => self.chip_text(k).map(|t| (t, Tone::Plain)),
        })
    }

    fn chip_text(&self, k: &str) -> Option<String> {
        match k {
            "time" => Some(pebble_core::time::clock_time(self.now_ms).trim_matches(|c: char| !c.is_ascii_digit()).to_string()),
            "cpu" => Some(format!("{}% {}", self.day.cpu, t("i.home.cpuChip", &[]))),
            "ram" => Some(format!("{}% {}", self.day.ram, t("i.home.ramChip", &[]))),
            "prayer" => self.day.prayer.as_ref().map(|(n, at)| format!("{} {}", t(&format!("prayer.{n}"), &[]), pebble_core::time::clock_time(*at))),
            k if k.starts_with("widget:") => self.day.widgets.iter().find(|w| w.chip_key() == k).map(|w| w.text.clone()),
            _ => None,
        }
    }

    fn target(&self) -> Rect {
        let mode = self.mode();
        let t = modes::size_for(mode, &self.settings.island, self.content_h);
        if self.peeking() { let h = t.h.max(42.0); return Rect { w: t.w.max(264.0), h, r: h / 2.0 } }
        if mode == Mode::Medium && self.big_done(&self.shown()) { return Rect { w: t.w.max(380.0), h: t.h.max(56.0), r: 28.0 } }
        if mode == Mode::Medium && self.day.strip { let (items, long) = self.strip_items(); return Rect { w: crate::widgets::strip_width(&items, long), h: 24.0, r: 12.0 } }
        if mode == Mode::Medium && self.peek.is_some() { return Rect { w: t.w.max(340.0), h: t.h.max(52.0), r: 26.0 } }
        if mode == Mode::Medium && self.day.reminder.is_some() { return Rect { w: t.w.max(440.0), h: t.h.max(52.0), r: 26.0 } }
        if mode == Mode::Medium && self.settings.island.compact == "minimal" { return Rect { w: t.w.min(200.0), ..t } }
        let c = &self.settings.island.chips;
        let room: f32 = [&c.left, &c.right].iter().map(|k| if k.as_str() == "none" { 0.0 } else if k.starts_with("widget:") { 110.0 } else { 52.0 }).sum();
        if mode == Mode::Resting && room > 0.0 { return Rect { w: t.w + room, ..t } }
        t
    }

    /// The springs follow the state (the $effect in App.svelte).
    fn retarget(&mut self) {
        let mode = self.mode();
        let t = self.target();
        if matches!(self.phase, Phase::Hello | Phase::Normal) { self.rect.set_target(t); }
        let s = &self.settings.island;
        self.top.target = if s.style == "floating" && mode != Mode::Tucked { s.offset_top as f32 } else { 0.0 };
        let shown = self.shown();
        let (big_ask, pearl) = (self.big_ask(), self.pearl()); // the pearl sits nearer the edge, which swells round him
        // an agent's line and question: in front, on the left; open: in the top right corner; thinking: in the middle of his page
        self.eye_dx.target = match mode {
            Mode::Medium => if self.agent_line(&shown) { 28.0 - t.w / 2.0 } else { t.w / 2.0 - 26.0 },
            Mode::Ask => if big_ask { (if pearl { 46.0 } else { 62.0 }) - t.w / 2.0 } else { t.w / 2.0 - 30.0 },
            Mode::Open => if self.stage.is_some() { 0.0 } else { t.w / 2.0 - if pearl { 32.0 } else { 44.0 } },
            _ => 0.0,
        };
        self.eye_y.target = match mode { Mode::Ask if !big_ask => 20.0, Mode::Open => self.stage.unwrap_or(28.0), _ => t.h / 2.0 };
        self.pip_s.target = match mode {
            Mode::Ask if big_ask => 54.0,
            Mode::Open => if self.stage.is_some() { 40.0 } else { 28.0 },
            Mode::Medium if self.big_done(&shown) => 32.0,
            _ => (t.h * 0.62).clamp(10.0, 26.0),
        };
        if self.reduced() {
            for sp in [&mut self.top, &mut self.eye_dx, &mut self.eye_y, &mut self.pip_s] { sp.value = sp.target; sp.velocity = 0.0; }
            if self.phase == Phase::Normal { self.rect.snap(t); }
        }
    }

    // ---------- what happens ----------

    /// New sessions, usage and history from the hub. Pip reacts to what changed.
    pub fn set_state(&mut self, sessions: Vec<Session>, usage: Vec<(Agent, Usage)>, history: Vec<HistoryItem>, now_ms: i64) {
        self.now_ms = now_ms;
        self.stopped_since.retain(|id, _| sessions.iter().any(|s| &s.id == id));
        for s in &sessions {
            let turn = (s.status, if s.agent == Agent::Cli { Some(s.at) } else { s.started_at }); // each `pebble notify` is one of its own
            if !matches!(s.status, Status::Done | Status::Error) { self.stopped_since.remove(&s.id); }
            else if self.stopped_since.get(&s.id).is_none_or(|x| x.0 != turn) { self.stopped_since.insert(s.id.clone(), (turn, now_ms)); }
            let before = self.last_status.get(&s.id).copied();
            if s.status == Status::Done && before.is_some_and(|b| b != Status::Done) {
                self.cheer("done");
                if s.started_at.is_some_and(|at| now_ms - at > 120_000) { self.confetti(); } // a long task
            }
            if s.ask.is_some() && before != Some(Status::Question) { self.kick(); self.effects.push(Effect::Chirp("question")); }
            match feel::announcement(s, before) { Some((text, true)) => self.alert = text, Some((text, false)) => self.say = text, None => {} }
        }
        self.last_status = sessions.iter().map(|s| (s.id.clone(), s.status)).collect();
        // a question answered elsewhere: its picks go
        self.picked.retain(|(id, _), _| sessions.iter().any(|s| &s.id == id && matches!(s.ask, Some(Ask::Question { .. }))));
        self.sessions = sessions;
        self.usage = usage;
        self.history = history;
        let asking = self.shown().into_iter().find(|s| s.ask.is_some()).map(|s| s.id);
        if asking.as_deref() != self.ask_shown.as_ref().map(|a| a.0.as_str()) { self.ask_shown = asking.map(|id| (id, self.t)); }
        self.retarget();
    }

    /// The day's pages changed (media, shelf, notes…).
    pub fn set_day(&mut self, day: Day) {
        if self.day.cover != day.cover {
            self.album = day.cover.as_ref().and_then(feel::album_colour);
            self.wash = day.cover.as_ref().map(feel::wash);
        }
        if !self.reduced() { self.views.left.changed(&self.day.widgets, &day.widgets); }
        self.day = day;
        self.game_line();
        self.retarget(); // always: one line can give way to another of its own size (a reminder to the music)
    }

    /// The Music page is on screen (the app reads the sound's level 30 times a second only then).
    pub fn music_showing(&self) -> bool { self.open && !self.tucked && self.page_id == PageId::Music }
    /// The volume mixer is on screen (the app lists the apps' sound only then).
    pub fn mixer_showing(&self) -> bool { self.music_showing() && self.views.mixer }

    /// Opens on a page (files dragged over the island open Files).
    pub fn open_page(&mut self, p: PageId) {
        self.flush_note();
        self.tucked = false;
        self.open = true;
        self.page_id = p;
        self.retarget();
    }

    /// Files dragged over the island (or gone again): the line says "Drop to keep it on the shelf".
    pub fn set_dropping(&mut self, on: bool) { if self.dropping != on { self.dropping = on; self.retarget(); } }

    /// A new note: the editor holds it.
    pub fn show_note(&mut self, id: String) { self.run(Action::View(View::Note(id))); }

    /// Opening: Agents when something needs you or runs, else the page of what plays or counts down, else Home.
    fn open_now(&mut self) {
        if !self.open { self.page_id = self.page_for_open(); }
        self.open = true;
    }

    fn page_for_open(&self) -> PageId {
        // a phone drop still runs: back to its QR code (opening another page would stop it)
        if self.day.drop.is_some() { return PageId::Files }
        // working, asking, or done/stopped and not looked at yet (as Electron)
        if self.sessions.iter().any(|s| matches!(s.status, Status::Running | Status::Question) || matches!(s.status, Status::Done | Status::Error) && s.seen_at.is_none()) { return PageId::Agents }
        if self.day.music_on && self.day.media.as_ref().is_some_and(|m| m.playing) { return PageId::Music }
        if self.activity().is_some() { return PageId::Widgets }
        if self.day.focus.is_some() { return PageId::Focus }
        PageId::Home
    }

    pub fn toggle(&mut self) {
        self.flush_note();
        if self.tucked { self.tucked = false; self.open_now() } else if self.open { self.open = false } else { self.open_now() }
        if !self.open { self.focus_field(None); self.focus_first = false; self.effects.push(Effect::Release); }
        self.retarget();
    }

    pub fn tuck(&mut self) { self.flush_note(); self.tucked = !self.tucked; self.open = false; self.retarget(); }

    /// Opens on a session (a toast was clicked).
    pub fn expand(&mut self, session: Option<&str>) {
        self.tucked = false;
        self.open_now();
        if let Some(id) = session { self.page.select(id); self.page_id = PageId::Agents; }
        self.retarget();
    }

    /// A usage limit is near: Pip looks worried for a moment.
    pub fn worry(&mut self) { self.worried_at = self.t; self.kick(); self.effects.push(Effect::Chirp("question")); }

    /// A short line for a moment (3 s).
    pub fn show_peek(&mut self, p: Peek) {
        if !self.settings.features.peeks || self.in_scene { return }
        self.peek = Some((p, self.t));
        self.retarget();
    }

    /// Quitting: the eyes close, the island shrinks into the edge, then Effect::Gone.
    pub fn bye(&mut self) {
        self.flush_note();
        self.effects.push(Effect::Chirp("bye"));
        if self.reduced() { self.phase = Phase::Gone; self.effects.push(Effect::Gone); return }
        self.phase = Phase::Bye;
        self.open = false;
    }

    /// The hello again (a test scene): from a dot, the island grows and Pip opens their eyes.
    pub fn hello(&mut self) {
        (self.phase, self.kicked_hello, self.hello_at) = (Phase::Hello, false, self.t);
        self.rect.snap(DOT);
        self.retarget();
    }

    /// Pip's progress: finished tasks and your own outfits (id, drawing).
    pub fn set_pip(&mut self, done: u32, custom: Vec<(String, pip::SvgOutfit)>) { self.pip_done = done; self.custom_outfits = custom; self.poses.clear(); }

    /// An achievement was earned: confetti, and Pip loves it and jumps.
    pub fn celebrate(&mut self) { self.effects.push(Effect::Chirp("achievement")); self.confetti(); self.love(); self.kick(); }

    /// Confetti falls out of the island (none with reduced motion).
    pub fn confetti(&mut self) {
        if self.reduced() { return }
        let b = self.bounds();
        self.particles.confetti(self.window_w / 2.0, b.y + b.h, 70);
    }

    /// The outfit Pip wears now (pip.outfit, tasks done, today's date, your own outfits).
    fn outfit(&self) -> Option<String> {
        let ms = self.now_ms + i64::from(pebble_core::time::utc_offset_minutes(self.now_ms)) * 60_000;
        let (_, m, d) = pebble_core::time::civil(ms.div_euclid(86_400_000));
        let custom: Vec<String> = self.custom_outfits.iter().map(|(id, _)| id.clone()).collect();
        pip::outfit_for(&self.settings.pip.outfit, self.pip_done, (m, d), &custom)
    }

    pub fn kick(&mut self) { if !self.reduced() { self.kick_at = Some(self.t); } }
    pub fn cheer(&mut self, chirp: &'static str) { self.happy_at = self.t; self.kick(); self.effects.push(Effect::Chirp(chirp)); }
    pub fn love(&mut self) {
        self.loved_at = self.t;
        self.effects.push(Effect::Chirp("love"));
        let (x, y, size) = self.pip_at;
        if !self.reduced() && size > 0.0 { self.particles.hearts(x, y + size); }
    }

    pub fn take_effects(&mut self) -> Vec<Effect> { std::mem::take(&mut self.effects) }

    // ---------- motion ----------

    /// t: the app's clock in seconds.
    pub fn step(&mut self, dt: f32, t: f32, now_ms: i64) {
        self.t = t;
        self.now_ms = now_ms;
        self.views.left.step(t);
        if self.phase == Phase::Hello {
            if !self.kicked_hello && t - self.hello_at > 0.48 { self.kicked_hello = true; self.kick(); self.effects.push(Effect::Chirp("hello")); }
            if t - self.hello_at > if self.reduced() { 0.0 } else { 1.1 } { self.phase = Phase::Normal; self.retarget(); }
        }
        if let Some((_, at)) = &self.peek && t - at > 3.0 { self.peek = None; self.retarget(); }
        if self.views.sure.as_ref().is_some_and(|(_, at)| t - at > SURE) { self.views.sure = None; }
        self.eyes.target = match self.phase { Phase::Bye | Phase::Gone => 0.0, Phase::Hello => if self.rect.progress() > 0.85 { 100.0 } else { 0.0 }, Phase::Normal => 100.0 };
        if self.phase == Phase::Bye {
            if self.eyes.value < 5.0 { self.rect.set_target(DOT); }
            if self.rect.target().h == 0.0 && self.rect.value().h < 0.6 { self.phase = Phase::Gone; self.rect.snap(DOT); self.effects.push(Effect::Gone); }
        }
        let speed = self.settings.motion.speed as f32;
        self.split.target = if self.split_status().is_some() { SPLIT_W } else { 0.0 };
        if self.reduced() { self.split.value = self.split.target; self.split.velocity = 0.0; }
        self.rect.step(dt, speed);
        for (sp, response) in [(&mut self.top, 0.38), (&mut self.eyes, 0.2), (&mut self.eye_dx, 0.38), (&mut self.eye_y, 0.38), (&mut self.split, 0.38), (&mut self.pip_s, 0.4), (&mut self.look_x, 0.25), (&mut self.look_y, 0.25)] {
            sp.step(dt, response / speed, 1.0);
        }
        if self.kick_at.is_some_and(|k| t - k > 1.2) { self.kick_at = None; }
        self.particles.step(dt);
        self.tick(t);
        let (big, top) = (self.big_done(&self.shown()), self.top_status());
        if (big, top) != (self.was_big, self.was_top) { (self.was_big, self.was_top) = (big, top); self.retarget(); }
        self.shine();
        self.light.step(dt, speed);
        self.fade.step(dt, 0.5 / speed, 1.0);
        for sp in &mut self.eye { sp.step(dt, 0.3 / speed, 0.7); }
        if self.reduced() { self.light.snap(); self.still_face(); }
        self.lap_at = if self.lapping() { self.lap_at.or(Some(t)) } else { None };
    }

    /// Hover intent and leaving: what waits for a moment.
    fn tick(&mut self, t: f32) {
        self.game_line();
        let mode = self.mode();
        self.tips(mode);
        if let Some(since) = self.hover_since {
            if mode == Mode::Tucked && t - since > 0.5 { self.tucked = false; self.hover_since = None; self.retarget(); }
            else if self.settings.island.open_on == "hover" && matches!(mode, Mode::Resting | Mode::Medium) && self.peek.is_none() && self.day.reminder.is_none() {
                // it waits while the pointer is still on its way somewhere else
                // (resting, the peek comes first)
                if t - since > if self.peeking() { 0.8 } else { 0.35 } && self.pointer_slow() { self.open_now(); self.hover_since = None; self.retarget(); }
            } else if !matches!(mode, Mode::Tucked | Mode::Resting | Mode::Medium) || t - since > 0.6 { self.hover_since = None; }
        }
        if let Some(left) = self.left_at && t - left > 0.7 {
            self.left_at = None;
            let typing = matches!(self.focus, Some(Action::Field(_)));
            if self.open && !self.sessions.iter().any(|s| s.ask.is_some()) && !self.chat.waiting() && !typing { self.open = false; self.effects.push(Effect::Release); self.retarget(); }
        }
    }

    /// The pointer is slow (or stopped): below 0.6 px/ms.
    fn pointer_slow(&self) -> bool {
        self.last_move.is_none_or(|(_, _, at)| at.elapsed() > std::time::Duration::from_millis(200) || self.speed <= feel::SLOW_PX_PER_MS)
    }

    /// Something still moves or waits (frames are drawn only then).
    pub fn animating(&self, t: f32) -> bool { self.moving(t) || self.blinking(t) || self.swaying() }

    /// What moves for as long as a song or a turn lasts: Pip sways and the sound wave moves with the music, the split
    /// pill's line runs while its agent works. Slow enough to be drawn at half the frame rate (the sound's level is read
    /// 30 times a second).
    fn swaying(&self) -> bool {
        !self.reduced() && (self.mode() != Mode::Tucked && self.mood() == Mood::Dancing
            || self.split.value > 0.5 && self.split_status() == Some(Status::Running)
            || self.thinking() || self.working()
            || self.day.playing() && match self.mode() { Mode::Open => self.page_id == PageId::Music, Mode::Medium => self.line(&self.shown()) == Line::Music, _ => false })
    }

    /// Pip's page is open and he thinks: his globe turns.
    fn thinking(&self) -> bool { self.mode() == Mode::Open && self.page_id == PageId::Chat && self.chat.thinking() }

    /// The Widgets page is open and a row's button works: its ring turns.
    fn working(&self) -> bool { self.mode() == Mode::Open && self.page_id == PageId::Widgets && self.day.widgets.iter().any(|w| w.rows.iter().any(|r| r.busy.is_some())) }

    /// Pip is blinking: the only motion at rest (drawn at half the frame rate, it looks the same).
    pub fn blinking(&self, t: f32) -> bool { t - self.blink_at < 0.16 }

    /// Something other than a blink or what `swaying` counts moves.
    pub fn moving(&self, t: f32) -> bool {
        let springs = [&self.top, &self.eyes, &self.eye_dx, &self.eye_y, &self.split, &self.pip_s, &self.look_x, &self.look_y];
        !self.rect.settled() || springs.iter().any(|s| !s.settled()) || !self.light.settled() || self.pearl() && (!self.fade.settled() || self.eye.iter().any(|s| !s.settled())) || self.kick_at.is_some()
            // the tick of a finished task draws itself; the page row's pill slides; Pip's words land; the cover leans
            || self.was_big && self.shown().first().is_some_and(|s| self.now_ms - s.at < 1_200)
            || self.views.moves_until > t || self.glide.moving(t)
            // "Sure?" runs out; a row leaves
            || self.views.sure.is_some() || self.views.left.moving()
            || matches!(self.phase, Phase::Hello | Phase::Bye) || self.hover_since.is_some() || self.left_at.is_some() || self.peek.is_some()
            // Pip moves only where it's drawn (a tucked island has no Pip)
            || (!self.reduced() && self.mode() != Mode::Tucked && self.mood() == Mood::Dizzy)
            || self.slide.is_some_and(|(at, _)| t - at < 0.24)
            || self.press.is_some()
            || self.pressed_at.is_some_and(|(at, _)| t - at < PRESSED)
            || self.particles.alive()
    }

    /// Something shows a clock that moves each second (a turn's timer).
    pub fn ticking(&self) -> bool {
        let mode = self.mode();
        self.note_dirty.is_some() || self.was_big
            // a finished or stopped agent goes quiet by itself
            || self.shown().iter().any(|s| matches!(s.status, Status::Done | Status::Error))
            || (matches!(mode, Mode::Open | Mode::Medium) && (self.sessions.iter().any(|s| s.status == Status::Running) || self.day.focus.is_some() || !self.day.timers.is_empty()))
            || (mode == Mode::Open && matches!(self.page_id, PageId::Home | PageId::Music | PageId::Clipboard))
    }

    // ---------- Pip ----------

    fn top_status(&self) -> Status { self.shown().first().map_or(Status::Ready, |s| s.status) }

    fn mood(&self) -> Mood {
        if let Some(m) = self.mood_override { return m }
        let t = self.t;
        feel::mood_for(&feel::MoodIn {
            pokes: self.pokes.iter().filter(|p| t - **p < 3.0).count(),
            since_love: t - self.loved_at, since_happy: t - self.happy_at, since_worry: t - self.worried_at,
            status: self.top_status(), playing: self.day.playing(), hovering: self.mouse.is_some(),
            sleepy: feel::sleepy(self.idle_s, self.settings.pip.sleep_after_minutes),
        })
    }

    /// Where Pip is now (x, y, size). A hat needs room: Pip gets a little smaller and sits a little lower in the small
    /// island; near the top edge low enough that the tallest hat, about 1.2 sizes above his middle, stays in.
    fn pip_place(&self, b: Box, hat: bool) -> (f32, f32, f32) {
        let (small, pearl) = (b.h < 60.0, self.pearl());
        let size = self.pip_s.value.min(b.h * 0.8) * if !(hat && small) { 1.0 } else if pearl { 0.9 } else { 0.8 }
            * if pearl { 0.35 + 0.65 * self.eyes.value / 100.0 } else { 1.0 };
        let mid = self.eye_y.value.min((b.h / 2.0).max(b.h - size * 0.8));
        let r = size * if pearl { pearl::RADIUS } else { 0.65 };
        let y = if !hat { mid }
            // the pearl's hat may stick out above a floating island, never above the screen: there he sits lower, and his seat with him
            else if pearl { mid.max(r * 1.62 - b.y.min(7.0)) }
            else if small { mid + size * 0.22 } else { mid.max(size * 1.22) };
        // with the island's squash, and always inside it, also while it still shrinks or grows
        let far = (b.w / 2.0 - r - 3.0).max(0.0);
        (self.window_w / 2.0 + (self.eye_dx.value * (b.w / self.rect.value().w.max(1.0))).clamp(-far, far), b.y + y, size)
    }

    /// The pearl's seat in the outline of the island b (k: its squash).
    fn seat(&self, b: Box, k: f32) -> Option<Bump> {
        if !self.pearl() || self.eyes.value <= 2.0 || b.h <= 14.0 || self.mode() == Mode::Tucked { return None }
        let (x, y, size) = self.pip_place(b, self.has_hat());
        let r = size * pearl::RADIUS;
        // on the move the seat sinks back in, and it swells again where he stops
        let sunk = (self.eye_dx.velocity.abs() * 0.008).min(5.0);
        Some(Bump { x, y, r: ((r + pearl::seat_gap(r) - sunk) * (1.0 + k)).max(1.0), k: r * if r < pearl::BIG { 0.95 } else { 0.5 } })
    }

    fn has_hat(&self) -> bool { self.outfit().is_some_and(|o| pip::HATS.contains(&o.as_str()) || self.custom_outfits.iter().any(|(id, _)| *id == o)) }

    /// Where Pip is drawn now (x, y, radius), for poking.
    fn pip_at(&self) -> (f32, f32, f32) {
        let (x, y, size) = self.pip_place(self.bounds(), self.has_hat());
        (x, y, size * 0.75)
    }

    // ---------- geometry ----------

    /// The island's box in window app px, with the jelly's squash.
    pub fn bounds(&self) -> Box {
        let v = self.rect.value();
        let k = self.kick_at.map_or(0.0, |at| jelly(self.t - at, JELLY));
        let (w, h) = (v.w * (1.0 + k), (v.h * (1.0 - k * 0.6)).max(0.0));
        let b = Box { x: self.window_w / 2.0 - w / 2.0, y: self.top.value, w, h, r: v.r, bump: None };
        Box { bump: self.seat(b, k), ..b }
    }

    /// The point is on the island.
    /// The game strip shows: the island takes no clicks (they go to the game) and never opens under the mouse.
    pub fn passes_clicks(&self) -> bool { self.day.strip && self.mode() == Mode::Medium }

    pub fn inside(&self, x: f32, y: f32) -> bool {
        if self.passes_clicks() { return false }
        let b = self.bounds();
        if self.mode() == Mode::Tucked { return (x - self.window_w / 2.0).abs() < 90.0 && y < 12.0 }
        let left = b.x - if self.split.value > 4.0 { 8.0 + self.split.value } else { 6.0 };
        x >= left && x <= b.x + b.w + 6.0 && y <= b.y + b.h + 6.0
    }

    // ---------- mouse and keyboard ----------

    /// The mouse moved to (x, y) app px over the window (None: it left).
    pub fn mouse_move(&mut self, at: Option<(f32, f32)>) {
        if let (Some((px, py, hit)), Some((x, y))) = (self.press.clone(), at) {
            match &hit.action {
                Action::Slider(_) => self.slide(&hit, x, false),
                Action::Do(Do::ShelfOpen(path)) if (x - px).hypot(y - py) > 6.0 => {
                    self.press = None;
                    self.effects.push(Effect::Do(Do::ShelfDrag(path.clone())));
                }
                _ => {}
            }
        }
        if let Some((x, y)) = at {
            let now = std::time::Instant::now();
            if let Some((lx, ly, lt)) = self.last_move { self.speed = feel::pointer_speed(x - lx, y - ly, now - lt); }
            self.last_move = Some((x, y, now));
        } else { self.last_move = None; }
        let was = self.mouse.is_some();
        self.mouse = at.filter(|(x, y)| self.inside(*x, *y));
        let on = self.mouse.is_some();
        if on && !was { self.hover_since = Some(self.t); self.left_at = None; }
        if !on && was { self.hover_since = None; if self.open { self.left_at = Some(self.t); } }
        if on != was && self.mode() == Mode::Resting { self.retarget(); } // the peek
        let (lx, ly) = match (self.settings.pip.follow_mouse, at) {
            (true, Some((x, y))) => { let (px, py, _) = self.pip_at(); (((x - px) / 1.5).clamp(-100.0, 100.0), ((y - py) / 0.8).clamp(-100.0, 100.0)) }
            _ => (0.0, 0.0),
        };
        self.look_x.target = lx;
        self.look_y.target = ly;
    }

    /// The ask card grows under the mouse at the top edge: clicks in its first 0.6 s were aimed at something else.
    fn armed(&self) -> bool { self.ask_shown.as_ref().is_none_or(|(_, at)| self.t - at > 0.6) }

    /// A left click at (x, y); right: tuck.
    pub fn click(&mut self, gfx: &pebble_ui::Gfx, x: f32, y: f32, right: bool, shift: bool) {
        if right { self.tuck(); return }
        let (px, py, pr) = self.pip_at();
        if self.mode() != Mode::Tucked && (x - px).hypot(y - py) < pr {
            self.pokes.retain(|p| self.t - p < 3.0);
            self.pokes.push(self.t);
            self.poked_at = self.t;
            self.kick();
            self.effects.push(Effect::Chirp(match self.pokes.len() { n if n >= 6 => "dizzy", n if n >= 3 => "grumpy", _ => "poke" }));
            return;
        }
        if let Some(hit) = self.hits.iter().rev().find(|h| h.contains(x, y)).cloned() {
            if let Action::Field(id) = &hit.action && let Some(f) = self.fields.get_mut(id) {
                f.click_at(gfx, x, y, shift);
                self.focus_field(Some(id.clone()));
                self.effects.push(Effect::TakeKeyboard);
                return;
            }
            self.focus_field(None);
            self.pressed_at = Some((self.t, hit.frame));
            match &hit.action {
                // a slider follows the mouse until it is let go; a shelf file opens on release, or is dragged out
                Action::Slider(_) => { self.press = Some((x, y, hit.clone())); self.slide(&hit, x, false); }
                Action::Do(Do::ShelfOpen(_)) => self.press = Some((x, y, hit)),
                _ => self.run(hit.action),
            }
            return;
        }
        if self.t - self.poked_at < 0.4 { return }
        match self.mode() {
            Mode::Tucked => { self.tucked = false; self.retarget(); }
            Mode::Resting | Mode::Medium => { self.open_now(); self.retarget(); }
            _ => {}
        }
    }

    /// The left button was let go.
    pub fn mouse_up(&mut self, x: f32, _y: f32) {
        let Some((_, _, hit)) = self.press.take() else { return };
        match &hit.action {
            Action::Slider(_) => self.slide(&hit, x, true),
            a @ Action::Do(Do::ShelfOpen(_)) => self.run(a.clone()),
            _ => {}
        }
    }

    /// A slider pressed or dragged to x; done: let go.
    fn slide(&mut self, hit: &Hit, x: f32, done: bool) {
        let Action::Slider(id) = &hit.action else { return };
        let f = hit.frame;
        let v = ((x - f.x - 4.0) / (f.w - 8.0).max(1.0)).clamp(0.0, 1.0);
        let v = if hit.turned { 1.0 - v } else { v };
        match id {
            SliderId::Volume => {
                if let Some((level, _)) = &mut self.day.volume { *level = v; }
                self.effects.push(Effect::Do(Do::Volume(v)));
            }
            SliderId::App(pid) => {
                if let Some(a) = self.day.apps.iter_mut().find(|a| a.pid == *pid) { a.volume = v; }
                self.effects.push(Effect::Do(Do::AppVolume(*pid, v)));
            }
            SliderId::Seek => if let Some(m) = &mut self.day.media {
                // the line follows the mouse; the player jumps when you let go
                (m.position_ms, m.at_ms) = ((v as f64 * m.duration_ms as f64) as i64, self.now_ms);
                if done { self.effects.push(Effect::Do(Do::Seek(m.position_ms))); }
            },
        }
    }

    fn focus_field(&mut self, id: Option<FieldId>) {
        for (k, f) in self.fields.iter_mut() { f.focused = Some(k) == id.as_ref(); }
        self.focus = id.map(Action::Field);
    }

    /// A screen reader pressed a control (by its id in the a11y tree).
    pub fn press(&mut self, id: u64) {
        if id == A11Y_ISLAND { self.toggle(); return }
        if let Some(hit) = self.hits.get(id.wrapping_sub(A11Y_CONTROLS) as usize).cloned() { self.run(hit.action); }
    }

    /// Tab / Shift+Tab move the keyboard between controls; Enter or Space presses one; Esc closes. true: used.
    pub fn key(&mut self, vk: u16, shift: bool) -> bool {
        const LEFT: u16 = 0x25; const RIGHT: u16 = 0x27; const TAB: u16 = 0x09; const ENTER: u16 = 0x0D; const SPACE: u16 = 0x20; const ESC: u16 = 0x1B;
        match vk {
            // Tab on Pip's box with an instant answer showing: ask Pip instead
            TAB if !shift && self.focus == Some(Action::Field(FieldId::Chat)) && self.chat.instant.is_some() => {
                let text = self.field_text(&FieldId::Chat);
                if !text.trim().is_empty() { self.effects.push(Effect::Do(Do::ChatAsk(text))); }
                true
            }
            TAB if !self.hits.is_empty() => {
                let n = self.hits.len();
                let i = self.focus.as_ref().and_then(|f| self.hits.iter().position(|h| &h.action == f));
                let j = match i { None => if shift { n - 1 } else { 0 }, Some(i) => if shift { (i + n - 1) % n } else { (i + 1) % n } };
                let a = self.hits[j].action.clone();
                if let Action::Field(id) = a { self.focus_field(Some(id)); } else { self.focus_field(None); self.focus = Some(a); }
                true
            }
            ENTER | SPACE if !matches!(self.focus, Some(Action::Field(_))) => {
                let Some(a) = self.focus.clone() else { return false };
                self.run(a);
                true
            }
            // the page row: arrow keys move between pages (not while a text field has the keyboard)
            LEFT | RIGHT if self.mode() == Mode::Open && !matches!(self.focus, Some(Action::Field(_))) => {
                let pages = pages::shown_pages(self.page_id, &self.settings.island.hidden_pages);
                let i = pages.iter().position(|p| *p == self.page_id).unwrap_or(0);
                let n = pages.len();
                self.run(Action::Page(pages[if (vk == RIGHT) != pebble_core::i18n::rtl() { (i + 1) % n } else { (i + n - 1) % n }]));
                true
            }
            ESC => { self.open = false; self.focus_field(None); self.effects.push(Effect::Release); self.retarget(); true }
            _ => false,
        }
    }

    /// The toggle shortcut gave the island the keyboard: start on the question if there is one.
    pub fn focus_first(&mut self) {
        self.focus_first = true;
    }

    /// The text field with the keyboard, if any (the app passes it the keyboard and IME messages).
    pub fn focused_field(&mut self) -> Option<&mut Field> {
        let Some(Action::Field(id)) = &self.focus else { return None };
        self.fields.get_mut(id)
    }

    /// The focused field was submitted (Enter).
    pub fn field_submit(&mut self) {
        match self.focus.clone() {
            Some(Action::Field(FieldId::Reply)) => if let Some(id) = self.page.current(&self.shown()) { self.run(Action::SendReply(id)) },
            Some(Action::Field(FieldId::Own(_))) => if let Some(s) = self.shown().into_iter().find(|s| matches!(s.ask, Some(Ask::Question { .. }))) { self.run(Action::SendAnswers(s.id)) },
            Some(Action::Field(FieldId::Task | FieldId::TaskTime)) => self.add_task(),
            Some(Action::Field(FieldId::Chat)) => self.run(Action::Do(Do::ChatEnter(String::new()))),
            Some(Action::Field(FieldId::Minutes)) => {
                let n = self.field_text(&FieldId::Minutes).trim().parse::<i64>().unwrap_or(0);
                if (1..=600).contains(&n) { self.views.minutes = n; self.effects.push(Effect::Do(Do::FocusStart { seconds: n * 60, on_break: false })); }
                self.clear_field(&FieldId::Minutes);
                self.focus_field(None);
            }
            _ => {}
        }
    }

    /// Esc in a field: the field lets go of the keyboard; a second Esc closes.
    pub fn field_cancel(&mut self) { self.focus_field(None); }

    /// The to-do form: its words, an optional time (today, or tomorrow once that time passed), every day or once.
    fn add_task(&mut self) {
        let text = self.field_text(&FieldId::Task).trim().chars().take(300).collect::<String>();
        if text.is_empty() { return }
        let due = due_at(&self.field_text(&FieldId::TaskTime), self.now_ms);
        self.effects.push(Effect::Do(Do::TaskAdd { text, due, daily: self.views.daily }));
        // no room (the app says so): your words stay in the box
        if self.day.tasks.len() >= 100 && self.day.tasks.iter().all(|x| !x.done) { return }
        self.clear_field(&FieldId::Task);
        self.clear_field(&FieldId::TaskTime);
        self.views.daily = false;
    }

    fn answer(&mut self, id: String, a: Answer) {
        if !matches!(a, Answer::Permission { choice: Choice::Deny }) { self.love(); }
        self.effects.push(Effect::Answer(id, a));
    }

    /// A tip shows once, the first time its moment comes, and goes when the moment is over.
    fn tips(&mut self, mode: Mode) {
        match self.views.tip {
            Some("ask") if mode != Mode::Ask => self.views.tip = None,
            Some("tuck" | "drop") if mode != Mode::Open => self.views.tip = None,
            Some(_) => {}
            None if !self.in_scene => if let Some(tip) = next_tip(mode, self.page_id, self.day.shelf.len(), &self.settings.general.tips_seen) {
                self.views.tip = Some(tip);
                self.effects.push(Effect::Do(Do::TipSeen(tip)));
            },
            None => {}
        }
    }

    fn field_text(&self, id: &FieldId) -> String { self.fields.get(id).map(|f| f.edit.text.clone()).unwrap_or_default() }
    fn clear_field(&mut self, id: &FieldId) { if let Some(f) = self.fields.get_mut(id) { f.edit = Default::default(); } }

    fn run(&mut self, a: Action) {
        let armed = self.armed() || self.mode() == Mode::Open;
        match a {
            Action::Open => self.open = true,
            Action::Allow(id) if armed => self.answer(id, Answer::Permission { choice: Choice::Allow }),
            Action::Always(id) if armed => self.answer(id, Answer::Permission { choice: Choice::Always }),
            Action::Deny(id) if armed => self.answer(id, Answer::Permission { choice: Choice::Deny }),
            Action::Pick(id, q, o) => {
                let ask = self.sessions.iter().find(|s| s.id == id).and_then(|s| s.ask.clone());
                let Some(Ask::Question { questions, .. }) = ask else { return };
                let Some(question) = questions.get(q) else { return };
                if self.mode() == Mode::Ask {
                    // the compact card: one question, one click answers it
                    if !armed { return }
                    let label = question.options.get(o).map(|x| x.label.clone()).unwrap_or_default();
                    self.answer(id, Answer::Question { answers: BTreeMap::from([(question.question.clone(), label)]) });
                    return;
                }
                let multi = question.multi_select;
                let list = self.picked.entry((id, q)).or_default();
                if multi { if let Some(i) = list.iter().position(|x| *x == o) { list.remove(i); } else { list.push(o); } } else { *list = vec![o]; }
                self.clear_field(&FieldId::Own(q));
            }
            Action::SendAnswers(id) => {
                let Some(Ask::Question { questions, .. }) = self.sessions.iter().find(|s| s.id == id).and_then(|s| s.ask.clone()) else { return };
                let mut answers = BTreeMap::new();
                for (i, q) in questions.iter().enumerate() {
                    let own = self.field_text(&FieldId::Own(i)).trim().to_string();
                    let picked = self.picked.get(&(id.clone(), i)).map(|l| l.iter().filter_map(|o| q.options.get(*o).map(|x| x.label.clone())).collect::<Vec<_>>().join(", ")).unwrap_or_default();
                    let a = if own.is_empty() { picked } else { own };
                    if a.is_empty() { return } // every question needs an answer
                    answers.insert(q.question.clone(), a);
                }
                for i in 0..questions.len() { self.clear_field(&FieldId::Own(i)); }
                self.focus_field(None);
                self.answer(id, Answer::Question { answers });
            }
            Action::Approve(id) if armed => self.answer(id, Answer::Plan { approve: true, feedback: None }),
            Action::KeepPlanning(id) if armed => {
                let f = self.field_text(&FieldId::Feedback).trim().to_string();
                self.clear_field(&FieldId::Feedback);
                self.answer(id, Answer::Plan { approve: false, feedback: (!f.is_empty()).then_some(f) });
            }
            Action::OpenOn(id) => { self.page.select(&id); self.open = true; }
            Action::Tab(id) => self.page.select(&id),
            Action::History => self.page.toggle_history(),
            Action::Usage => self.page.toggle_usage(),
            Action::SendReply(id) => {
                let text = self.field_text(&FieldId::Reply);
                if text.trim().is_empty() { return }
                self.clear_field(&FieldId::Reply);
                self.love();
                self.effects.push(Effect::Reply(id, text));
            }
            Action::Suggest(id, i) => {
                let Some(text) = self.sessions.iter().find(|s| s.id == id).and_then(|s| s.suggest.as_ref()).and_then(|x| x.options.get(i).cloned()) else { return };
                self.love();
                self.effects.push(Effect::Reply(id, text));
            }
            Action::Jump(id) => self.effects.push(Effect::Jump(id)),
            Action::Hide(id) => self.effects.push(Effect::Dismiss(id)),
            Action::Field(id) => { self.focus_field(Some(id)); self.effects.push(Effect::TakeKeyboard); }
            Action::Page(p) => { self.page_id = p; self.page.scroll = 0.0; if p == PageId::Chat { self.chat_focus(); } }
            Action::Do(Do::ChatSetBox(s)) => self.set_box(&s),
            Action::Do(Do::ChatEnter(_)) => { let text = self.field_text(&FieldId::Chat); self.effects.push(Effect::Do(Do::ChatEnter(text))); }
            Action::Do(d) => {
                if !self.views.confirm(&d, self.t) { return }
                if let Do::ClipCopy(id) = &d { self.views.copied = Some((*id, self.t + 1.2)); }
                if let Do::NoteNew = &d { self.views.note = None; self.views.editing = None; }
                self.effects.push(Effect::Do(d));
            }
            Action::View(v) => match v {
                View::Lyrics(on) => self.views.lyrics = on,
                View::Mixer => self.views.mixer = !self.views.mixer,
                View::TipOk => self.views.tip = None,
                View::ClipKind(k) => self.views.clip_kind = k,
                View::Todo(on) => self.views.todo = on,
                View::Note(id) => { self.save_note(); self.views.note = Some(id); }
                View::Minutes(n) if n > 0 => { self.views.minutes = n; self.clear_field(&FieldId::Minutes); }
                View::Minutes(_) => self.add_task(),
                View::Daily => self.views.daily = !self.views.daily,
                View::WeekBy(by) if by != self.views.week_by => {
                    self.views.week_was = (self.views.week_by, self.t);
                    self.views.week_by = by;
                    self.views.moves_until = self.views.moves_until.max(self.t + 0.5);
                }
                View::WeekBy(_) | View::WeekDay(_) => {} // a day shows while you point at it
            },
            _ => {}
        }
        self.retarget();
    }

    // ---------- accessibility ----------

    /// What the island shows, for screen readers: the island (a button that opens and closes it), Pip, the line,
    /// and the controls drawn last frame.
    pub fn a11y(&self) -> Item {
        let b = self.bounds();
        let frame = Frame { x: b.x, y: b.y, w: b.w, h: b.h };
        let mut island = Item::button(A11Y_ISLAND, &t("i.island.name", &[]), frame);
        island.role = Role::Region; // a labelled region: "Pebble island" (it still opens and closes by being pressed)
        let mut kids = vec![Item::new(A11Y_PIP, Role::Image, &self.settings.pip.name, frame)];
        // the line, or the question on the ask card (its buttons alone don't say what is asked)
        if matches!(self.mode(), Mode::Medium | Mode::Ask) && let Some(top) = self.shown().first().filter(|s| s.status != Status::Ready) {
            kids.push(Item::new(A11Y_LINE, Role::Label, &format!("{} · {}", top.project, words::one_line(&words::detail_text(&top.detail))), frame));
        }
        for (i, h) in self.hits.iter().enumerate() {
            let mut item = Item::new(A11Y_CONTROLS + i as u64, h.role, &h.label, h.frame);
            item.clickable = !matches!(h.action, Action::Field(_));
            (item.toggled, item.value) = (h.toggled, h.value.clone());
            let g = &self.settings.general;
            item.shortcut = match h.action {
                Action::Allow(_) | Action::Approve(_) => Some(words::keys(&g.allow_shortcut)),
                Action::Deny(_) | Action::KeepPlanning(_) => Some(words::keys(&g.deny_shortcut)),
                _ => None,
            };
            kids.push(item);
        }
        // what changed is read out by itself: done and stopped politely, a question at once
        for (id, text, live) in [(A11Y_SAY, &self.say, pebble_ui::a11y::Live::Polite), (A11Y_ALERT, &self.alert, pebble_ui::a11y::Live::Assertive)] {
            let mut say = Item::new(id, Role::Label, text, frame);
            say.live = Some(live);
            kids.push(say);
        }
        island.children = kids;
        Item::new(A11Y_ROOT, Role::Window, "Pebble Native", Frame { x: 0.0, y: 0.0, w: self.window_w, h: WINDOW_HEIGHT }).with(vec![island])
    }

    /// The a11y id of the control with the keyboard (else the island).
    pub fn a11y_focus(&self) -> u64 {
        self.focus.as_ref().and_then(|f| self.hits.iter().position(|h| &h.action == f)).map_or(A11Y_ISLAND, |i| A11Y_CONTROLS + i as u64)
    }

    // ---------- drawing ----------

    pub fn render(&mut self, c: &mut Canvas) -> Result<()> {
        self.render_island(c)?;
        self.draw_moving(c)?;
        self.particles.draw(c)
    }

    /// The island without what `draw_moving` draws.
    pub fn render_still(&mut self, c: &mut Canvas) -> Result<()> { self.render_island(c) }

    pub fn now(&self) -> f32 { self.t }

    /// Only Pip (a blink, a dance), the sound wave and the split pill's line move: the app draws them on top of the rest as last drawn.
    pub fn apart(&self, t: f32) -> bool {
        (self.blinking(t) || self.swaying()) && !self.moving(t)
            && !(self.settings.island.skins && self.mode() == Mode::Resting) // the skin moves behind Pip
    }

    /// A song's words show and light up as they are sung.
    pub fn words(&self) -> bool {
        // (on the small island most of the time none is just lighting up)
        self.day.playing() && !self.day.lyrics.is_empty() && self.views.wave.get().is_some() && (self.mode() != Mode::Medium || self.views.lit != self.lit_words())
    }

    /// The lyric line the small island shows now, and its words not sung yet.
    fn lit_words(&self) -> Option<Lit> {
        let pos = self.day.media.as_ref()?.position_now(self.now_ms);
        let line = self.day.lyric_at(pos).filter(|i| !self.day.lyrics[*i].1.trim().is_empty());
        Some((line, line.filter(|_| !self.reduced()).map_or_else(Vec::new, |i| self.day.sung(i, pos))))
    }

    fn content_opacity(&self) -> f32 {
        if self.phase == Phase::Normal { content_opacity(self.rect.progress(), if self.mode() == Mode::Open { 0.7 } else { 0.9 }) } else { 0.0 }
    }

    /// The split pill: x, y, w, h.
    fn split_box(&self, b: Box) -> (f32, f32, f32, f32) {
        let w = self.split.value;
        (b.x - 8.0 - w, b.y, w, b.h.min(self.settings.island.height as f32))
    }

    /// The ring in it and its colour. None: no split pill, or no room yet.
    fn split_ring(&self, b: Box, status: Status) -> Option<(Box, Color)> {
        let ((x, y, w, h), inset) = (self.split_box(b), 5.0);
        let (iw, ih) = (w - inset * 2.0, h - inset * 2.0);
        (w > 0.5 && iw >= 4.0 && ih >= 4.0).then(|| (Box { x: x + inset, y: y + inset, w: iw, h: ih, r: ih / 2.0, bump: None }, Color { a: (w / 30.0).min(1.0), ..self.pal.status(status) }))
    }

    /// How far round that ring its line has run (0–1).
    fn split_run(&self) -> f32 { if self.reduced() { 0.0 } else { self.t / 1.6 * 0.9 } }

    /// A turning ring with the page's opacity now.
    fn slid(&self, s: crate::widgets::Spin) -> crate::widgets::Spin { crate::widgets::Spin { color: self.wave_color(s.color), rest: self.wave_color(s.rest), ..s } }
    /// The wave's colour now.
    fn wave_color(&self, c: Color) -> Color {
        let slide = if self.mode() == Mode::Open { self.slide.map_or(1.0, |(at, _)| feel::slide_alpha(self.t - at, self.reduced())) } else { 1.0 };
        c.alpha(slide * self.content_opacity())
    }

    /// `draw_moving` right onto the pixels while the island stands still (`apart`), nearly without Direct2D: its software
    /// target runs on Windows' software GPU, which counts as this app's GPU use for as long as a job waits for the CPU.
    /// False: Pip blinks, so `draw_moving` has to do it.
    pub fn draw_moving_onto(&mut self, gfx: &Gfx, s: &mut Surface, scale: f32) -> Result<bool> {
        if self.blinks().is_some() { return Ok(false) }
        let (b, mood, status) = (self.bounds(), self.mood(), self.top_status());
        if b.h < 1.0 { return Ok(true) }
        if let Some((ring, color)) = self.split_ring(b, status).filter(|_| status != Status::Done) {
            let track = Track::of(self.ring.take(), s, scale, ring, false, 2.5);
            track.draw_part(s, color, self.split_run(), 0.3);
            self.ring = Some(track);
        }
        let mut poses = std::mem::take(&mut self.poses);
        let (x, y, size) = self.pip_place(b, self.has_hat());
        let (top, bottom) = if self.pearl() { (y - size * 2.0, y + size * 1.2) } else { ((y - size * 2.0).max(b.y), (y + size * 1.2).min(b.y + b.h)) };
        let of = format!("{:?}", ((scale, b, x, y, size, mood, status), self.look_x.value, self.look_y.value, self.eyes.value, self.outfit(),
            self.tint, self.mode() == Mode::Open, self.day.focus.as_ref().map(|f| (f.left_s, f.total_s, f.on_break)), self.day.mic_muted));
        let t = if mood == Mood::Dancing && !self.reduced() { self.t } else { 0.0 };
        let done = poses.stamp(gfx, s, scale, of, t, (x - size * 1.6, top, size * 3.2, bottom - top), |c, t| {
            if self.pearl() { return self.draw_pip(c, b, t) } // (his hat may stick out)
            let path = shape::path(c.gfx, b, self.settings.island.style == "notch")?;
            c.layer(&path, 1.0, |c| self.draw_pip(c, b, t))?
        });
        self.poses = poses;
        done?;
        if let Some((x, y, bars, h, color)) = self.views.wave.get() {
            pages::wave_onto(s, scale, (x, y, bars, h), self.wave_color(color), self.day.level, self.t, self.reduced());
        }
        for spin in self.views.spins.borrow().iter() { crate::widgets::spin_onto(s, scale, self.slid(*spin), self.t); }
        if let Some(at) = self.views.globe.get() { crate::chat::globe_onto(s, scale, at, self.wave_color(self.pal.accent_text), self.t); }
        Ok(true)
    }

    /// How far a blink of Pip's is (0–1).
    fn blinks(&self) -> Option<f32> {
        let bt = (self.t - self.blink_at) / 0.14;
        ((0.0..1.0).contains(&bt) && matches!(self.mood(), Mood::Idle | Mood::Curious | Mood::Focused)).then_some(bt)
    }

    /// Pip, the sound wave and the split pill's running line: what moves for long while the rest stands still.
    pub fn draw_moving(&self, c: &mut Canvas) -> Result<()> {
        let (b, status) = (self.bounds(), self.top_status());
        if b.h < 1.0 { return Ok(()) }
        let path = shape::path(c.gfx, b, self.settings.island.style == "notch")?;
        if status != Status::Done && let Some((ring, color)) = self.split_ring(b, status) {
            let around = 2.0 * (ring.w - ring.h) + std::f32::consts::PI * ring.h;
            c.stroke_dashed(&shape::path(c.gfx, ring, false)?, color, 2.5, around * 0.3, around * 0.7, -self.split_run() * around)?;
        }
        let pip_t = if self.reduced() { 0.0 } else { self.t };
        if self.pearl() { self.draw_pip(c, b, pip_t)?; }
        c.layer(&path, 1.0, |c| -> Result<()> {
            if !self.pearl() { self.draw_pip(c, b, pip_t)?; }
            if let Some((x, y, bars, h, color)) = self.views.wave.get() {
                pages::wave(c, (x, y, bars, h), self.wave_color(color), self.day.level, self.t, self.reduced())?;
            }
            for spin in self.views.spins.borrow().iter() { crate::widgets::spin(c, self.slid(*spin), if self.reduced() { 0.0 } else { self.t })?; }
            if let Some((x, y)) = self.views.globe.get() {
                let color = self.wave_color(self.pal.accent_text);
                for (dx, dy, r, a) in crate::chat::globe(if self.reduced() { 0.0 } else { self.t }) { c.circle(x + dx, y + dy, r, color.alpha(a)); }
            }
            Ok(())
        })?
    }

    /// Pip and what sits on him, as at `pip_t` of his dance.
    fn draw_pip(&self, c: &mut Canvas, b: Box, pip_t: f32) -> Result<()> {
        let (mode, pal, status, mood, tok) = (self.mode(), &self.pal, self.top_status(), self.mood(), &self.theme.tokens);
        let sp = &self.settings.pip;
        let (body, visor) = pip::colors(&sp.look, &sp.body, &sp.visor, tok);
        let openness = self.eyes.value / 100.0;
        let outfit = self.outfit();
        let custom = outfit.as_ref().and_then(|o| self.custom_outfits.iter().find(|(id, _)| id == o)).map(|(_, svg)| svg);
        let (px, py, size) = self.pip_place(b, self.has_hat());
        let blink = self.blinks();
        let squash = self.kick_at.map_or(0.0, |at| jelly(self.t - at, JELLY)) * 1.6;
        let (look_x, look_y, wink) = (self.look_x.value / 100.0, self.look_y.value / 100.0, self.wink);
        let ring = self.day.focus.as_ref().filter(|f| !f.on_break);
        let mic_off = self.day.mic_muted == Some(true);
        if openness > 0.02 && b.h > 14.0 && mode != Mode::Tucked {
            let (r, on_light, rush) = (size * pearl::RADIUS, pip::is_light(pal.bg), (self.eye_dx.velocity.abs() * 1.2e-4).min(0.1));
            let pearl = self.pearl().then(|| pearl::Pearl { tint: self.tint, was: self.was, fade: self.fade.value / 100.0, eye: Some(self.eye.map(|s| s.value / 100.0)), on_light });
            if pearl.is_some() { pearl::draw_seat(c, px, py, r, on_light)?; }
            // (the pearl stretches a little the way he goes)
            let squash = if pearl.is_some() { squash + rush } else { squash };
            pip::draw(c, &PipLook {
                pearl, x: px, y: py, size, mood, t: pip_t, squash,
                color: if status == Status::Ready { crate::pip::resting_eyes(pal.text, visor) } else { pal.status(status) }, body, visor,
                open: openness * match blink { Some(at) if !wink => (1.0 - 2.0 * at).abs(), _ => 1.0 }, wink: blink.is_some() && wink,
                look_x, look_y, outfit: outfit.as_deref(), custom,
            })?;
            // a focus round: a ring round Pip that empties as the time passes
            if let Some(f) = ring && mode != Mode::Open {
                let r = if self.pearl() { r + 3.0 } else { (size * 0.95).min(b.h / 2.0 - 2.0) }; // the pearl's: the rim of his seat
                let a0 = -std::f32::consts::FRAC_PI_2;
                let left = (f.left_s as f32 / f.total_s.max(1) as f32).clamp(0.001, 1.0);
                let arc = |to: f32| c.gfx.path().and_then(|mut b| { b.arc(px, py, r, r, a0, a0 + std::f32::consts::TAU * to); b.finish() });
                c.stroke(&arc(0.9999)?, pal.s3, 2.0);
                c.stroke_round(&arc(left)?, self.glow(), 2.0)?;
            }
            // every microphone muted: a red badge on Pip while the island rests or shows a line
            if mic_off && matches!(mode, Mode::Resting | Mode::Medium) {
                let (bx, by) = (px - size * 0.75, py + size * 0.2);
                c.circle(bx, by, 7.5, pal.bg);
                crate::icons::draw(c, "micoff", bx - 5.5, by - 5.5, 11.0, pal.error)?;
            }
        }
        Ok(())
    }

    fn render_island(&mut self, c: &mut Canvas) -> Result<()> {
        let window_w = self.window_w;
        let pal = self.pal.clone();
        let mode = self.mode();
        let b = self.bounds();
        let shown = self.shown();
        let status = shown.first().map_or(Status::Ready, |s| s.status);
        let notch = self.settings.island.style == "notch";
        let thin = b.h < 8.0 && mode == Mode::Tucked;
        let line = if status == Status::Ready { pal.muted } else { pal.status(status) };
        // tucked, the line's pattern says the state without its colour: dashed = stopped, dotted = needs you
        let pieces = if thin { feel::tucked_pieces(b.x, b.w, status) } else { vec![] };
        let patterned = pieces.len() > 1;
        // the album's colour on the rim while music plays, else a neutral light
        let edge = self.album.filter(|_| self.day.playing()).unwrap_or(Color::rgb(255, 255, 255));
        shape::draw(c, b, &shape::Look {
            notch, fill: if thin { line } else { pal.bg }, alpha: if patterned { 0.0 } else if thin { 1.0 } else { 1.0 - self.settings.island.see_through as f32 / 100.0 },
            shadow: self.settings.island.style == "floating" && !thin, edge: (!thin).then_some(edge),
        })?;
        if !thin && !patterned { self.light.draw(c, b, notch, self.eye_y.value, self.theme.tokens.light)?; }
        if self.split.value > 0.5 && !thin {
            // the split pill: a ring that runs while the agent works, a tick when it is done
            let (x, y, w, h) = self.split_box(b);
            let pill = c.gfx.rrect(x, y, w, h, h / 2.0, h / 2.0)?;
            c.fill(&pill, Color { a: 1.0 - self.settings.island.see_through as f32 / 100.0, ..pal.bg });
            // (not done yet: `draw_moving` draws the ring)
            if status == Status::Done && let Some((ring, color)) = self.split_ring(b, status) {
                c.stroke(&shape::path(c.gfx, ring, false)?, color, 2.5);
                let (cx, cy) = (x + w / 2.0, y + h / 2.0);
                let mut tick = c.gfx.path()?;
                tick.move_to(cx - 4.0, cy);
                tick.line_to(cx - 1.0, cy + 3.0);
                tick.line_to(cx + 4.5, cy - 3.5);
                c.stroke_round(&tick.finish()?, color, 2.0)?;
            }
        }
        if patterned {
            let whole = shape::path(c.gfx, b, notch)?;
            c.layer(&whole, 1.0, |c| -> Result<()> {
                for (x, w) in &pieces { let p = c.gfx.rrect(*x, b.y - 1.0, *w, b.h + 2.0, 0.0, 0.0)?; c.fill(&p, line); }
                Ok(())
            })??;
        }
        if b.h < 1.0 { self.hits.clear(); return Ok(()) }
        let path = shape::path(c.gfx, b, notch)?;
        let target = self.rect.target();
        let opacity = self.content_opacity();
        self.views.wave.set(None);
        self.views.globe.set(None);
        self.views.spins.borrow_mut().clear();
        self.glide.begin(self.t, self.reduced());
        self.views.lit = self.lit_words();
        // the content rides along inside the island's current outline, laid out at the target width
        let (ox, oy) = (window_w / 2.0 - target.w / 2.0, b.y);
        let mut content_h = self.content_h;
        let mut hits = vec![];
        let focus = self.focus.clone();
        let mouse = self.mouse;
        // a new page slides in from the side it sits on in the row (not when the island itself just opened)
        let now_page = (mode == Mode::Open).then_some(self.page_id);
        if let (Some(prev), Some(now)) = (self.slide_prev, now_page) && prev != now {
            let at = |p: PageId| PageId::ALL.iter().position(|x| *x == p).unwrap_or(0);
            self.slide = Some((self.t, feel::slide_dir(at(prev), at(now))));
        }
        self.slide_prev = now_page;
        let reduced = self.reduced();
        let slide_x = self.slide.map_or(0.0, |(at, dir)| feel::slide_offset(dir, self.t - at, reduced));
        let slide_a = self.slide.map_or(1.0, |(at, _)| feel::slide_alpha(self.t - at, reduced));
        let pressed = self.pressed_at.filter(|(at, _)| self.t - at < PRESSED).map(|(_, f)| f);
        let openness = self.eyes.value / 100.0;
        let pip_t = if self.reduced() { 0.0 } else { self.t };
        if self.settings.island.skins && !thin && mode == Mode::Resting {
            let skin = skins::skin_for(f32::from(self.day.cpu), pebble_core::time::local(self.now_ms).0, skins::day_hours(self.now_ms, self.day_start_ms));
            c.layer(&path, 1.0, |c| skins::draw(c, b, notch, skin, pip_t))??;
        }
        // a file dragged over the island: it glows warm from the bottom, ready to catch it
        if self.dropping && b.h > 8.0 {
            let warm = Color::rgb(255, 209, 102);
            c.layer(&path, 1.0, |c| -> Result<()> {
                let all = c.gfx.rrect(b.x - BUMP_ROOM, b.y - BUMP_ROOM, b.w + 2.0 * BUMP_ROOM, b.h + 2.0 * BUMP_ROOM, 0.0, 0.0)?;
                c.fill_vertical(&all, b.y, warm.alpha(0.0), b.y + b.h, warm.alpha(0.55))
            })??;
        }
        if openness > 0.02 && b.h > 14.0 && mode != Mode::Tucked { self.pip_at = self.pip_place(b, self.has_hat()); }
        // the cover's own colours, over the whole island (behind the page row too)
        if mode == Mode::Open && self.page_id == PageId::Music && self.day.music_on && self.day.media.is_some() && let Some(wash) = &self.wash {
            let inner = if pebble_core::i18n::rtl() { Affine { a: -1.0, e: 2.0 * b.x + b.w, ..Affine::IDENTITY } } else { Affine::IDENTITY };
            c.image_in(wash, &path, (b.x, b.y, b.w, b.h), inner, true, 0.42 * opacity)?;
        }
        let mut stage = None;
        if opacity > 0.0 {
            c.layer(&path, opacity, |c| -> Result<()> {
                let mut ui = Ui { c, pal: &pal, hits: &mut hits, mouse, focus: focus.as_ref(), pressed, glide: &self.glide };
                content_h = match mode {
                    Mode::Medium => { self.medium(&mut ui, ox, oy, target.w, &shown)?; content_h }
                    Mode::Resting => { self.resting(&mut ui, ox, oy, target.w)?; content_h }
                    Mode::Ask => self.ask_card(&mut ui, ox, oy, target.w, &shown)?,
                    Mode::Open => {
                        // another page or tab: its bars fill, its rows arrive
                        let agents = self.page_id == PageId::Agents;
                        let key = Some((self.page_id, agents && self.page.history, agents && self.page.usage));
                        if self.views.shown != key { (self.views.shown, self.views.shown_at) = (key, self.t); self.views.moves_until = self.views.moves_until.max(self.t + 1.0); }
                        let badges: Vec<PageId> = if shown.iter().any(|s| s.ask.is_some()) && self.page_id != PageId::Agents { vec![PageId::Agents] } else { vec![] };
                        let mut open = |ui: &mut Ui| -> Result<f32> {
                            pages::nav(ui, &mut self.views, self.t, reduced, ox, oy + 12.0, self.page_id, &badges, &self.settings.island.hidden_pages)?;
                            let (ox, top) = (ox + slide_x, oy + pages::TOP);
                            let mut page = |ui: &mut Ui| -> Result<f32> {
                                Ok(if self.page_id == PageId::Agents {
                                    agents::page(ui, &mut agents::State { page: &mut self.page, fields: &mut self.fields, picked: &self.picked, views: &self.views, week: &self.day.week, t: self.t, reduced },
                                        ox, top - 10.0, target.w, &shown, &self.usage, &self.history, self.now_ms, &self.settings)? - 10.0
                                } else {
                                    let mut cx = pages::Ctx { day: &self.day, views: &mut self.views, fields: &mut self.fields, now: self.now_ms, t: self.t, reduced, chat: &self.chat, page: &mut self.page, usage: &self.usage, album: self.album, stage: None };
                                    let h = pages::draw(ui, &mut cx, self.page_id, ox, top, target.w, &shown)? + 8.0;
                                    stage = cx.stage.map(|y| y - oy);
                                    h
                                })
                            };
                            // the new page fades in while it slides (a layer only then: it costs a little each frame)
                            Ok(pages::TOP + if slide_a < 1.0 {
                                let Ui { c, pal, hits, mouse, focus, pressed, glide } = ui;
                                c.layer(&path, slide_a, |c| page(&mut Ui { c, pal, hits, mouse: *mouse, focus: *focus, pressed: *pressed, glide }))??
                            } else { page(ui)? })
                        };
                        // a language written from right to left turns the pages round (Pip keeps his corner)
                        if pebble_core::i18n::rtl() { ui.turn(ox, target.w, open)? } else { open(&mut ui)? }
                    }
                    _ => content_h,
                };
                Ok(())
            })??;
        }
        if mode != Mode::Open { self.views.shown = None; }
        if mode == Mode::Open && self.page_id == PageId::Notes { self.note_changed(); }
        if mode == Mode::Open && self.page_id == PageId::Chat { self.chat_changed(); }
        // done and stopped sessions count as seen once you look at them on the Agents page
        if mode == Mode::Open && self.page_id == PageId::Agents && !self.page.history && !self.page.usage
            && let Some(s) = self.page.current(&shown).and_then(|id| shown.iter().find(|s| s.id == id))
            && matches!(s.status, Status::Done | Status::Error) && s.seen_at.is_none()
            && !self.effects.iter().any(|e| matches!(e, Effect::Seen(_))) {
            self.effects.push(Effect::Seen(vec![s.id.clone()]));
        }
        self.hits = hits;
        if self.focus_first && self.open && let Some(h) = self.hits.first() {
            self.focus_first = false;
            if self.focus.is_none() { self.focus = Some(h.action.clone()); }
        }
        if (content_h - self.content_h).abs() > 0.5 || stage != self.stage { (self.content_h, self.stage) = (content_h, stage); self.retarget(); }
        Ok(())
    }

    /// Pip's page: what the app says changed (the conversation, the instant answer, words for the box).
    pub fn set_chat(&mut self, chat: crate::chat::Chat) {
        // new words, or a card that waits for you: back to the newest
        let grew = chat.messages.len() > self.chat.messages.len() || (chat.waiting() && !self.chat.waiting());
        if let Some((n, s)) = &chat.set_box && *n != self.views.chat_set { self.views.chat_set = *n; self.set_box(s); }
        self.chat = chat;
        if grew { self.views.chat_scroll = 0.0; }
    }

    /// The mouse wheel over the open island: the page under it scrolls.
    pub fn wheel(&mut self, dy: f32) {
        if self.page_id == PageId::Chat { self.views.chat_scroll = (self.views.chat_scroll - dy).clamp(0.0, self.views.chat_scroll_max); } else { self.page.wheel(dy); }
    }

    /// Pip's box gets the keyboard (its page opened, or its shortcut).
    pub fn chat_focus(&mut self) { let t = self.field_text(&FieldId::Chat); self.set_box(&t); }

    /// The words in Pip's box, and whether Windows may still change some (an IME, voice typing).
    pub fn chat_words(&self) -> (String, bool) {
        self.fields.get(&FieldId::Chat).map_or_else(Default::default, |f| (f.edit.text.clone(), !f.edit.composing.is_empty()))
    }

    fn set_box(&mut self, s: &str) {
        let pal = crate::ui::Pal::new(&self.theme);
        let f = self.fields.entry(FieldId::Chat).or_insert_with(|| pebble_ui::field::Field::area(pal.font(1.0), "", 0.0, 0.0, 0.0, 0.0));
        f.edit = pebble_ui::edit::Edit::new(s);
        f.edit.multiline = true;
        f.edit.enter_sends = true;
        self.focus_field(Some(FieldId::Chat));
        self.effects.push(Effect::TakeKeyboard);
    }

    /// The words in Pip's box changed: the app works out the instant answer.
    fn chat_changed(&mut self) {
        let Some(f) = self.fields.get_mut(&FieldId::Chat) else { return };
        f.edit.enter_sends = true;
        let text = f.edit.text.clone();
        if text != self.views.chat_typed { self.views.chat_typed = text.clone(); self.effects.push(Effect::Do(Do::ChatTyped(text))); }
    }

    /// The note editor: saved half a second after you stop typing.
    fn note_changed(&mut self) {
        let Some(id) = self.views.editing.clone() else { return };
        let text = self.field_text(&FieldId::Note);
        let stored = self.day.notes.iter().find(|n| n.id == id).map(|n| n.text.as_str());
        if stored.is_none() || stored == Some(text.as_str()) { self.note_dirty = None; return }
        match self.note_dirty {
            None => self.note_dirty = Some(self.t),
            Some(at) if self.t - at > 0.5 => self.save_note(),
            _ => {}
        }
    }

    /// A note edit still waiting for its half second is saved now (closing, leaving the page, quitting, shutdown).
    pub fn flush_note(&mut self) { if self.note_dirty.is_some() { self.save_note() } }

    fn save_note(&mut self) {
        let Some(id) = self.views.editing.clone() else { return };
        let text = self.field_text(&FieldId::Note);
        if let Some(n) = self.day.notes.iter_mut().find(|n| n.id == id) && n.text != text {
            n.text = text.clone();
            self.effects.push(Effect::Do(Do::NoteSave(id, text)));
        }
        self.note_dirty = None;
    }

    /// The resting island: its chips left and right of Pip.
    fn resting(&self, ui: &mut Ui, x: f32, y: f32, w: f32) -> Result<()> {
        let h = self.target().h;
        let pal = ui.pal;
        if self.peeking() {
            let sky = self.day.widgets.iter().find(|w| w.connector == "weather" && w.kind == crate::widgets::Kind::Chip).map_or_else(|| pebble_core::time::short_date(self.now_ms), |w| w.text.clone());
            let left = ui.layout(&pebble_core::time::clock_time(self.now_ms), &pal.font(1.04).semibold(), 90.0)?;
            ui.c.text(&left, x + 20.0, y + (h - left.height) / 2.0, pal.text);
            let right = ui.layout(&sky, &pal.font(1.04), 90.0)?;
            ui.c.text(&right, x + w - 20.0 - right.width, y + (h - right.height) / 2.0, pal.muted);
            return Ok(())
        }
        let [left, right] = self.chips();
        for (text, at_right) in [(left, false), (right, true)] {
            let Some((text, tone)) = text else { continue };
            let tl = ui.layout(&text, &pal.font(0.72).semibold(), if text.chars().count() > 8 { 104.0 } else { 70.0 })?;
            let tx = if at_right { x + w - 10.0 - tl.width } else { x + 10.0 };
            ui.c.text(&tl, tx, y + (h - tl.height) / 2.0, match tone { Tone::Low => pal.error, Tone::Charging => pal.done, Tone::Plain => pal.muted });
        }
        Ok(())
    }

    /// The one-line island: a peek, or what the busiest session does.
    fn medium(&self, ui: &mut Ui, x: f32, y: f32, w: f32, shown: &[Session]) -> Result<()> {
        let h = self.target().h;
        let pal = ui.pal;
        if let (Line::Peek, Some((p, _))) = (self.line(shown), &self.peek) {
            let tone = if p.warn { pal.question } else { pal.done };
            let (cx, cy) = (x + 31.0, y + h / 2.0);
            ui.c.circle(cx, cy, 15.0, pal.s3);
            let a0 = -std::f32::consts::FRAC_PI_2;
            let ring = ui.c.gfx.path().and_then(|mut b| { b.arc(cx, cy, 13.5, 13.5, a0, a0 + std::f32::consts::TAU * p.ring.clamp(0.001, 1.0)); b.finish() })?;
            ui.c.stroke(&ring, tone, 3.0);
            ui.c.circle(cx, cy, 12.0, pal.bg);
            crate::icons::draw(ui.c, p.icon, cx - 6.5, cy - 6.5, 13.0, tone)?;
            let value = (!p.value.is_empty()).then(|| ui.layout(&p.value, &pal.font(1.15).bold(), 200.0)).transpose()?;
            let tw = w - 56.0 - 56.0 - value.as_ref().map_or(0.0, |v| v.width + 8.0);
            ui.text(&p.title, &pal.font(1.0).semibold(), x + 56.0, cy - 17.0, tw, pal.text)?;
            ui.text(&p.sub, &pal.font(0.82), x + 56.0, cy + 1.0, tw, pal.muted)?;
            if let Some(v) = value { ui.c.text(&v, x + w - 56.0 - v.width, y + (h - v.height) / 2.0, pal.text); }
            return Ok(())
        }
        if self.line(shown) == Line::Strip {
            let (items, _) = self.strip_items();
            return crate::widgets::strip(ui, &items, x, y, w, h)
        }
        if let (Line::Activity, Some(a)) = (self.line(shown), self.activity()) {
            return crate::widgets::activity(ui, a, self.now_ms, x, y, w, h)
        }
        let mid = y + h / 2.0;
        let clock = |s: i64| { let s = s.max(0); if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } };
        match self.line(shown) {
            Line::Reminder => {
                let r = self.day.reminder.as_ref().unwrap();
                ui.c.circle(x + 31.0, mid, 15.0, pal.s3);
                crate::icons::draw(ui.c, r.icon, x + 24.5, mid - 6.5, 13.0, pal.done)?;
                let font = pal.font(0.93).semibold();
                let (yw, nw) = (ui.layout(&r.yes, &font, 160.0)?.width + 28.0, ui.layout(&r.no, &pal.font(0.93), 160.0)?.width + 28.0);
                let bx = x + w - 56.0 - nw;
                ui.button(&r.no, None, bx, mid - 15.0, nw, Style::Normal, Action::Do(Do::Remind(false)))?;
                ui.button(&r.yes, None, bx - 8.0 - yw, mid - 15.0, yw, Style::Likely, Action::Do(Do::Remind(true)))?;
                let tw = bx - 16.0 - yw - (x + 56.0);
                ui.text(&r.title, &pal.font(1.0).semibold(), x + 56.0, mid - 17.0, tw, pal.text)?;
                ui.text(&r.sub, &pal.font(0.82), x + 56.0, mid + 1.0, tw, pal.muted)?;
                return Ok(())
            }
            Line::Drop => {
                crate::icons::draw(ui.c, "files", x + 16.0, mid - 7.0, 14.0, pal.accent)?;
                let tl = ui.layout(&t("i.island.dropHere", &[]), &pal.font(1.0).semibold(), w - 40.0 - 56.0)?;
                ui.c.text(&tl, x + 40.0, mid - tl.height / 2.0, pal.text);
                return Ok(())
            }
            Line::Timer | Line::Focus => {
                let text = match (&self.line(shown), self.day.timers.first(), &self.day.focus) {
                    (Line::Timer, Some(tm), _) => {
                        let more = if self.day.timers.len() > 1 { format!("  +{}", self.day.timers.len() - 1) } else { String::new() };
                        let name = if tm.name.is_empty() { t("i.timer.name", &[]) } else { tm.name.clone() };
                        format!("{name} · {}{more}", clock((tm.ends_at - self.now_ms + 999) / 1000))
                    }
                    (_, _, Some(f)) => format!("{} · {}", t("i.page.focus", &[]), if f.paused { t("i.focus.paused", &[]) } else { clock(f.left_s) }),
                    _ => String::new(),
                };
                crate::icons::draw(ui.c, "focus", x + 16.0, mid - 7.0, 14.0, pal.accent)?;
                let tl = ui.layout(&text, &pal.font(1.0).semibold(), w - 40.0 - 56.0)?;
                ui.c.text(&tl, x + 40.0, mid - tl.height / 2.0, pal.text);
                return Ok(())
            }
            Line::Music => {
                let m = self.day.media.as_ref().unwrap();
                match &self.day.cover { Some(img) => ui.c.image(img, x + 12.0, mid - 13.0, 26.0, 26.0, 7.0, 1.0)?, None => crate::icons::draw(ui.c, "music", x + 16.0, mid - 7.0, 14.0, pal.muted)? }
                let (sung, faint) = self.lit_words().unwrap_or_default();
                let text = match sung {
                    Some(i) => self.day.lyrics[i].1.trim().to_string(),
                    None if m.artist.is_empty() => m.title.clone(),
                    None => format!("{} · {}", m.title, m.artist),
                };
                let wave_x = x + w - 56.0 - 30.0;
                let tl = ui.layout(&text, &pal.font(0.95), wave_x - 10.0 - (x + 46.0))?;
                ui.c.text_faint(&tl, x + 46.0, mid - tl.height / 2.0, pal.text, &faint)?;
                self.views.wave.set(Some((wave_x, mid - 8.0, 5, 16.0, self.album.unwrap_or(pal.text))));
                return Ok(())
            }
            _ => {}
        }
        let Some(top) = shown.first() else { return Ok(()) };
        let detail = if top.detail.is_empty() { words::status(top.status) } else { words::one_line(&words::detail_text(&top.detail)) };
        // Pip stands in front: the project, what it does, how many more, how long, and its sign
        let mut rx = x + w - 16.0;
        if self.big_done(shown) {
            rx -= 30.0;
            done_tick(ui.c, rx, mid - 15.0, if self.reduced() { 9.0 } else { (self.now_ms - top.at) as f32 / 1000.0 }, pal.done)?;
            let tw = rx - 8.0 - (x + 62.0);
            let project = ui.layout(&top.project, &pal.font(1.08).semibold(), tw)?;
            let sub = ui.layout(&detail, &pal.font(0.88), tw)?;
            let ty = mid - (project.height + sub.height) / 2.0;
            ui.c.text(&project, x + 62.0, ty, pal.text);
            ui.c.text(&sub, x + 62.0, ty + project.height, pal.muted);
            return Ok(())
        }
        crate::ui::status_mark(ui.c, top.status, rx - 10.0, mid - 5.0, 10.0, pal)?;
        if self.settings.island.compact == "minimal" { return Ok(()) } // the small island keeps its signs only
        rx -= 18.0;
        let since = top.started_at.filter(|_| top.status == Status::Running).map(|at| words::clock(self.now_ms - at));
        for s in since.into_iter().chain((shown.len() > 1).then(|| format!("+{}", shown.len() - 1))) {
            let tl = ui.layout(&s, &pal.font(0.85), 80.0)?;
            rx -= tl.width;
            ui.c.text(&tl, rx, mid - tl.height / 2.0, pal.muted);
            rx -= 8.0;
        }
        let project = ui.layout(&top.project, &pal.font(1.0).semibold(), (w - 70.0) * 0.45)?;
        ui.c.text(&project, x + 54.0, mid - project.height / 2.0, pal.text);
        let dx = x + 62.0 + project.width;
        if rx > dx {
            let tl = ui.layout(&detail, &pal.font(1.0), rx - dx)?;
            ui.c.text(&tl, dx, mid - tl.height / 2.0, pal.text.alpha(0.78));
        }
        Ok(())
    }

    /// The ask card: what the waiting session wants, answerable right here when it is small enough.
    fn ask_card(&self, ui: &mut Ui, x: f32, y: f32, w: f32, shown: &[Session]) -> Result<f32> {
        let Some(s) = shown.iter().find(|s| s.ask.is_some()) else { return Ok(self.content_h) };
        let pal = ui.pal;
        // room for a big Pip on the left, else a small one in the corner
        let big = self.big_ask();
        let (x0, inner) = if big { (x + 116.0, w - 136.0) } else { (x + 16.0, w - 32.0) };
        let text_w = if big { inner } else { inner - 52.0 };
        let mut cy = y + if big { 18.0 } else { 12.0 };
        let waiting = shown.iter().filter(|x| x.ask.is_some()).count();
        let who = if waiting > 1 { format!("{} · {}", s.agent.name(), t("i.ask.queue", &[("n", "1"), ("total", &waiting.to_string())])) } else { s.agent.name().into() };
        cy += ui.text(&who, &pal.font(0.78), x0, cy, text_w, if big { pal.text.mix(pal.question, 0.75) } else { pal.muted })? + 2.0;
        if self.views.tip == Some("ask") {
            let keys = self.settings.general.toggle_shortcut.replace("Control", "Ctrl");
            cy += ui.text(&t("i.tip.ask", &[("keys", &keys)]), &pal.font(0.8).lines(2), x0, cy, text_w, pal.accent_text)? + 4.0;
        }
        let wrapped = |n| if big { pal.font(1.16).semibold().lines(n) } else { pal.font(1.0).lines(n) };
        let small = |n| pal.font(if big { 0.88 } else { 1.0 }).lines(n);
        let code = Font::new("Cascadia Mono", pal.size * if big { 0.88 } else { 0.93 }).lines(3);
        let gap = if big { 4.0 } else { 0.0 };
        let buttons: Vec<(String, Style, Action)> = match s.ask.as_ref().unwrap() {
            Ask::Permission { tool, summary, .. } => {
                cy += ui.text(&t("i.ask.wantsToUse", &[("project", &s.project), ("tool", tool)]), &wrapped(2), x0, cy, text_w, pal.text)?;
                cy += gap + ui.text(summary, &code, x0, cy + gap, text_w, pal.muted)?;
                vec![
                    (t("i.ask.allow", &[]), Style::yes(tool), Action::Allow(s.id.clone())),
                    (t("i.ask.deny", &[]), Style::Normal, Action::Deny(s.id.clone())),
                ]
            }
            Ask::Question { questions, .. } if questions.len() == 1 && !questions[0].multi_select && questions[0].options.len() <= 3 => {
                let q = &questions[0];
                cy += ui.text(&t("i.ask.asks", &[("project", &s.project)]), &wrapped(2), x0, cy, text_w, pal.text)?;
                cy += gap + ui.text(&q.question, &small(3), x0, cy + gap, text_w, pal.text)?;
                let mut b: Vec<(String, Style, Action)> = q.options.iter().enumerate()
                    .map(|(i, o)| (o.label.clone(), if pebble_state::recommended(&o.label) { Style::Likely } else { Style::Normal }, Action::Pick(s.id.clone(), 0, i))).collect();
                b.push((t("i.ask.other", &[]), Style::Normal, Action::OpenOn(s.id.clone())));
                b
            }
            ask => {
                let plan = matches!(ask, Ask::Plan { .. });
                cy += ui.text(&t(if plan { "i.ask.planFor" } else { "i.ask.questionsFor" }, &[("project", &s.project)]), &wrapped(2), x0, cy, text_w, pal.text)?;
                cy += gap + ui.text(s.prompt.as_deref().unwrap_or(""), &small(3), x0, cy + gap, text_w, pal.muted)?;
                vec![(t(if plan { "i.ask.reviewPlan" } else { "i.ask.answer" }, &[]), Style::Likely, Action::OpenOn(s.id.clone()))]
            }
        };
        cy += 12.0;
        let n = buttons.len() as f32;
        let bw = (inner - 8.0 * (n - 1.0)) / n;
        for (i, (label, style, action)) in buttons.into_iter().enumerate() {
            ui.button(&label, None, x0 + i as f32 * (bw + 8.0), cy, bw, style, action)?;
        }
        Ok(if big { (cy + 30.0 + 18.0 - y).max(124.0) } else { cy + 30.0 + 14.0 - y })
    }
}

/// How long a finished task keeps its bigger line.
const BIG_DONE_MS: i64 = 6_000;

/// Done: a ring draws itself, then the tick (30 px, `t` seconds after it finished).
fn done_tick(c: &mut Canvas, x: f32, y: f32, t: f32, color: Color) -> Result<()> {
    let part = |from: f32, len: f32| { let k = ((t - from) / len).clamp(0.0, 1.0); 1.0 - (1.0 - k).powi(3) };
    let (ring, tick) = (part(0.2, 0.7), part(0.65, 0.35));
    let k = 30.0 / 32.0;
    c.with(Affine::translate(x, y).then(Affine::scale(k, k)), |c| -> Result<()> {
        if ring > 0.0 {
            let mut p = c.gfx.path()?;
            p.arc(16.0, 16.0, 13.0, 13.0, 0.0, std::f32::consts::TAU * ring.min(0.9999));
            c.stroke_round(&p.finish()?, color, 2.6)?;
        }
        if tick > 0.0 {
            // (10, 16.5) → (14.2, 20.7) → (22.5, 12): the first leg is a third of the way
            let mut p = c.gfx.path()?;
            p.move_to(10.0, 16.5);
            let a = (tick / 0.33).min(1.0);
            p.line_to(10.0 + 4.2 * a, 16.5 + 4.2 * a);
            if tick > 0.33 { let b = (tick - 0.33) / 0.67; p.line_to(14.2 + 8.3 * b, 20.7 - 8.7 * b); }
            c.stroke_round(&p.finish()?, color, 2.6)?;
        }
        Ok(())
    })
}

/// the split pill's width (app px)
const SPLIT_W: f32 = 36.0;

/// What the medium line shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line { Quiet, Strip, Drop, Peek, Reminder, Agent, Activity, Timer, Focus, Music }

/// "14:30" today as Unix ms, or tomorrow when that time has passed; None when empty or not a time.
fn due_at(text: &str, now: i64) -> Option<i64> {
    let (h, m) = text.trim().split_once(':')?;
    let (h, m) = (h.trim().parse::<i64>().ok()?, m.trim().parse::<i64>().ok()?);
    if !(0..24).contains(&h) || !(0..60).contains(&m) { return None }
    let off = pebble_core::time::utc_offset_minutes(now) as i64 * 60_000;
    let local = now + off;
    let due = local - local.rem_euclid(86_400_000) + (h * 60 + m) * 60_000 - off;
    Some(if due <= now { due + 86_400_000 } else { due })
}

/// The tip whose moment is now and that wasn't shown before: answering from the keyboard on the first question, dragging
/// a file out on the first Files page with one, right-click to tuck on the first open island.
pub fn next_tip(mode: Mode, page: PageId, shelf: usize, seen: &[String]) -> Option<&'static str> {
    let new = |t: &str| !seen.iter().any(|s| s == t);
    if mode == Mode::Ask && new("ask") { return Some("ask") }
    if mode != Mode::Open { return None }
    if page == PageId::Files && shelf > 0 && new("drop") { return Some("drop") }
    new("tuck").then_some("tuck")
}

#[cfg(test)]
mod due_tests {
    #[test]
    fn due_is_today_or_tomorrow() {
        let now = pebble_core::time::now_ms();
        let d = super::due_at("12:00", now).unwrap();
        assert!(d > now && d - now <= 86_400_000);
        assert_eq!(super::due_at("", now), None);
        assert_eq!(super::due_at("25:00", now), None);
    }
}

#[cfg(test)]
mod tip_tests {
    use super::{Mode, PageId, next_tip};

    #[test]
    fn each_tip_once_at_its_moment() {
        let seen = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(next_tip(Mode::Ask, PageId::Home, 0, &[]), Some("ask"));
        assert_eq!(next_tip(Mode::Ask, PageId::Home, 0, &seen(&["ask"])), None);
        assert_eq!(next_tip(Mode::Open, PageId::Files, 2, &[]), Some("drop"));
        assert_eq!(next_tip(Mode::Open, PageId::Files, 0, &[]), Some("tuck"));
        assert_eq!(next_tip(Mode::Open, PageId::Home, 0, &seen(&["tuck"])), None);
        assert_eq!(next_tip(Mode::Resting, PageId::Home, 0, &[]), None);
    }
}

#[cfg(test)]
mod look_tests {
    use super::*;

    #[test]
    fn a_finished_task_is_big_for_six_seconds_and_work_runs_a_light() {
        let mut i = Island::new(Default::default(), pebble_core::theme::built_in("default").unwrap(), 600.0);
        i.system_animations = true;
        let s = |status, at| Session { id: "a".into(), status, at, ..Default::default() };
        i.set_state(vec![s(Status::Running, 0)], vec![], vec![], 1_000);
        i.settle();
        assert!(i.lapping() && i.target().h < 56.0 && i.eye_dx.target < 0.0, "Pip in front, the light runs");
        i.set_state(vec![s(Status::Done, 2_000)], vec![], vec![], 2_000);
        i.step(0.016, 1.0, 2_100);
        assert!(!i.lapping() && i.target().h == 56.0);
        i.step(0.016, 9.0, 8_100);
        assert!(i.target().h < 56.0 && i.rect.target().h < 56.0);
        // nobody looks: the seconds keep coming until it is quiet, then they stop
        assert!(i.mode() == Mode::Medium && i.ticking());
        i.step(0.016, 11.5, 10_600);
        assert!(i.mode() == Mode::Resting && !i.ticking() && i.rect.target() == i.target());
        // later events don't bring it back, a new `pebble notify` under the same title does
        i.set_state(vec![s(Status::Done, 11_000)], vec![], vec![], 11_000);
        assert!(i.mode() == Mode::Resting);
        let cli = |at| Session { agent: Agent::Cli, ..s(Status::Done, at) };
        i.set_state(vec![cli(20_000)], vec![], vec![], 20_000);
        i.set_state(vec![cli(20_000)], vec![], vec![], 30_000);
        assert!(i.mode() == Mode::Resting);
        i.set_state(vec![cli(30_000)], vec![], vec![], 30_000);
        assert!(i.mode() == Mode::Medium);
    }

    #[test]
    fn an_answered_reminder_gives_its_width_back_to_the_line_under_it() {
        use crate::day::{Day, Media, Reminder};
        let mut i = Island::new(Default::default(), pebble_core::theme::built_in("default").unwrap(), 600.0);
        i.phase = Phase::Normal;
        let day = Day { music_on: true, media: Some(Media { title: "Blue in Green".into(), playing: true, ..Default::default() }), ..Default::default() };
        i.set_day(day.clone());
        let (w, eye) = (i.rect.target().w, i.eye_dx.target);
        i.set_day(Day { reminder: Some(Reminder { icon: "water", title: "Drink water".into(), sub: String::new(), yes: "Drank".into(), no: "Later".into() }), ..day.clone() });
        assert!(i.rect.target().w > w);
        i.set_day(day);
        assert!(i.rect.target().w == w && i.eye_dx.target == eye && i.mode() == Mode::Medium);
    }

    #[test]
    fn music_is_drawn_at_half_the_rate_and_only_where_the_island_is() {
        let gfx = pebble_ui::Gfx::new().unwrap();
        for style in ["notch", "floating"] {
            let mut settings = pebble_core::settings::Settings::default();
            settings.island.style = style.into();
            let mut i = Island::new(settings, pebble_core::theme::built_in("default").unwrap(), 600.0);
            i.system_animations = true;
            i.day.music_on = true;
            i.day.media = Some(crate::day::Media { title: "Blue in Green".into(), playing: true, ..Default::default() });
            i.phase = Phase::Normal;
            i.settle();
            let mut s = pebble_ui::Surface::new(&gfx, 600, 700).unwrap();
            for _ in 0..2 { i.settle(); s.draw(&gfx, 1.0, |c| i.render(c)).unwrap(); }
            i.settle();
            assert!(i.animating(50.0) && !i.moving(50.0), "{style}: the song alone runs the half rate");
            let rows = i.reach().unwrap().ceil() as u32;
            assert!(rows < 128, "{style}: {rows}");
            let whole = s.pixels().to_vec();
            assert!(whole[(rows * 600 * 4) as usize..].iter().all(|b| *b == 0), "{style}: something is drawn below what `reach` says");
            // fewer rows bound: the same picture; the whole window again for an open island
            s.reach(rows).unwrap();
            assert!(s.rows() < 200);
            s.draw(&gfx, 1.0, |c| i.render(c)).unwrap();
            assert!(s.pixels() == whole, "{style}: the same picture");
            i.open_page(PageId::Home);
            assert_eq!(i.reach(), None);
            s.reach(u32::MAX).unwrap();
            assert_eq!(s.rows(), 700);
            // Pip and the wave on top of the kept rest give the picture of a whole frame, on a page and on the small island,
            // there also with an agent's split pill
            for (page, agent) in [(Some(PageId::Home), false), (Some(PageId::Music), false), (None, false), (None, true)] {
                match page { Some(p) => i.open_page(p), None => i.open = false }
                if agent { i.set_state(vec![Session { id: "a".into(), project: "pebble".into(), status: Status::Running, ..Default::default() }], vec![], vec![], 0); }
                for _ in 0..3 { i.settle(); s.draw(&gfx, 1.0, |c| i.render(c)).unwrap(); }
                (i.t, i.now_ms) = (i.t + 60.0, 0);
                for _ in 0..2 { i.settle(); s.draw(&gfx, 1.0, |c| i.render_still(c)).unwrap(); }
                assert!(i.apart(i.t) && (i.split.value > 0.5) == agent, "{style} {page:?} {agent}");
                let mut kept = vec![];
                s.keep(700, &mut kept);
                i.t += 0.1;
                s.overlay(&gfx, 1.0, &kept, |c| i.draw_moving(c)).unwrap();
                let apart = s.pixels().to_vec();
                s.draw(&gfx, 1.0, |c| i.render(c)).unwrap();
                assert!(apart != kept && s.pixels() == apart, "{style} {page:?}: the same picture");
                // and nearly so right onto the pixels: only soft edges differ (at the times Pip's dance is kept for)
                for step in 0..4 {
                    i.t = 100.0 + 0.15 * step as f32;
                    s.overlay(&gfx, 1.0, &kept, |c| i.draw_moving(c)).unwrap();
                    let drawn = s.pixels().to_vec();
                    s.restore(&kept);
                    assert!(i.draw_moving_onto(&gfx, &mut s, 1.0).unwrap());
                    let off = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b) as u64).sum::<u64>();
                    let (wrong, all) = (off(s.pixels(), &drawn), off(&kept, &drawn));
                    assert!(wrong * 25 < all, "{style} {page:?} {agent} {step}: {wrong} of {all}");
                }
            }
        }
    }

    #[test]
    fn resting_under_the_mouse_peeks_before_it_opens() {
        let mut i = Island::new(Default::default(), pebble_core::theme::built_in("default").unwrap(), 600.0);
        i.settle();
        let w = i.target().w;
        i.t = 5.0;
        i.mouse_move(Some((300.0, 10.0)));
        assert!(i.peeking() && i.rect.target().w >= 264.0 && w < 264.0);
        i.last_move = None;
        i.step(0.016, 5.5, 0);
        assert!(!i.open);
        i.step(0.016, 5.9, 0);
        assert!(i.open);
    }
}

#[cfg(test)]
mod game_tests {
    use super::*;

    #[test]
    fn a_question_during_a_game_is_the_thin_line_until_pointed_at() {
        let theme = pebble_core::theme::built_in("default").unwrap();
        let mut i = Island::new(Default::default(), theme, 600.0);
        let ask = Session { id: "a".into(), status: Status::Question, ask: Some(pebble_state::Ask::Plan { input: Default::default(), plan: "p".into() }), ..Default::default() };
        i.set_state(vec![ask], vec![], vec![], 0);
        i.settle();
        assert_eq!(i.mode(), Mode::Ask);
        i.set_game(true);
        assert_eq!(i.mode(), Mode::Tucked);
        i.mouse_move(Some((300.0, 4.0)));
        i.step(0.016, 20.0, 0);
        assert_eq!(i.mode(), Mode::Ask);
        i.set_game(false);
        i.mouse_move(None);
        i.step(0.016, 21.0, 0);
        assert_eq!(i.mode(), Mode::Ask);
    }
}
