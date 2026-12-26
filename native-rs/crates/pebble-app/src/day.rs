// "Your day" on the app's side: what fills the Home, Music, Files, Clipboard, Notes and Focus pages (media, sound,
// radios, the shelf, the clipboard list, notes, to-dos, focus, timers, water and stand-up, prayer, screen time), and
// what those pages ask for. Windows' blocking calls run on one worker thread (and the sound's level on another);
// their results come back through the agents' channel as Msg::Day.
mod pip;
pub(crate) use pip::when;

use crate::App;
use crate::agents::{Msg, post};
use pebble_core::time::{clock_time, now_ms, utc_offset_minutes};
use pebble_core::{info, t, warn};
use pebble_extras::{Local, focus, notes::Notes, screentime::Screen, timers::Timers, todos::Todos, wellness};
use pebble_island::day::{self as d, Day, Do, PageId};
use pebble_island::island::Peek;
use pebble_shell::clip::{self, Content, History};
use pebble_ui::gfx::Image;
use pebble_win::{audio, media, mixer, power, radios, sound, sysinfo};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// What the worker threads found.
pub enum Sys {
    Media(Option<media::NowPlaying>),
    /// a new track's cover: (its key, the picture)
    Cover(String, Option<Image>),
    /// a track's timed lyrics: (its key, lines)
    Lyrics(String, Vec<(i64, String)>),
    Sound(Sound),
    Mixer(Vec<mixer::App>),
    /// a snip's text
    Ocr(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sound {
    volume: Option<(f32, bool)>,
    mic: Option<bool>,
    power: Option<power::PowerMode>,
    wifi: Option<bool>,
    bluetooth: Option<bool>,
    cpu: u8,
    ram: u8,
}

type Job = Box<dyn FnOnce() + Send>;

/// The tools rest (tucked, away, a game, on battery): media and sound are read every 3 s instead of every second.
pub static RESTING: AtomicBool = AtomicBool::new(false);
static WANT_PEAK: AtomicBool = AtomicBool::new(false);
static WANT_MIXER: AtomicBool = AtomicBool::new(false);
static LEVEL: AtomicU32 = AtomicU32::new(0);
/// files dragged over the island (drop.rs posts it)
pub const WM_DROP: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 8;
const UNDO_FOR: Duration = Duration::from_secs(6);

/// What Undo brings back.
enum Undone { Note, Todo, Files(Vec<(usize, PathBuf)>), Clips(Vec<clip::Item>) }

/// What the reminder on the island's line is about.
enum Remind { Task(String), Water, Stand }
/// A reminder stays on the line this long unanswered.
const REMIND_FOR: Duration = Duration::from_secs(600);

pub struct Today {
    dir: PathBuf,
    jobs: Sender<Job>,
    np: Option<media::NowPlaying>,
    track: String,
    cover: Option<Image>,
    lyrics: (String, Vec<(i64, String)>),
    sound: Sound,
    apps: Vec<mixer::App>,
    clips: History,
    thumbs: HashMap<u64, Image>,
    shelf: Vec<PathBuf>,
    /// the shelf as shelf.json last held it (written only when it changes)
    shelf_saved: Vec<PathBuf>,
    snip: Option<pebble_shell::snip::Snip>,
    notes: Notes,
    todos: Todos,
    focus: focus::Focus,
    pub(crate) timers: Timers,
    screen: Screen,
    well: wellness::State,
    undo: Option<(Undone, String, Instant)>,
    remind: Option<(Remind, String, Instant)>,
    guard: pebble_extras::guard::Guard,
    /// the next prayer's time, to notice when it comes
    prayer: Option<(String, i64)>,
    minute: i64,
    fg: String,
}

pub fn local() -> Local { Local { tz_min: utc_offset_minutes(now_ms()) } }

/// Runs on the worker: media each second, sound, radios and load every two, the mixer while it shows.
fn worker(rx: mpsc::Receiver<Job>) {
    let mut cpu = sysinfo::Cpu::new();
    let (mut np_was, mut track, mut sound_was, mut mixer_was) = (None, String::new(), None, None);
    let (mut i, mut quick) = (0u64, 0u8);
    loop {
        let mut ran = false;
        quick = quick.saturating_sub(1);
        // after a control, look again soon: the player takes a moment to report its new state
        let every = if quick > 0 { 150 } else if RESTING.load(Ordering::Relaxed) { 3000 } else { 1000 };
        match rx.recv_timeout(Duration::from_millis(every)) {
            Ok(job) => { job(); ran = true; quick = 6; while let Ok(j) = rx.try_recv() { j(); } }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let np = media::now_playing().unwrap_or_else(|e| { if i == 0 { warn!("media", "{e}"); } None });
        let key = np.as_ref().map(track_key).unwrap_or_default();
        // the song first: a new cover starts the lyrics lookup, which reads the song
        if np_was.as_ref() != Some(&np) { np_was = Some(np.clone()); post(Msg::Day(Sys::Media(np))); }
        if key != track {
            track = key.clone();
            let cover = if key.is_empty() { None } else { media::cover().ok().flatten().and_then(|c| Image::decode(&c.bytes, 192).ok()) };
            post(Msg::Day(Sys::Cover(key, cover)));
        }
        if ran || i.is_multiple_of(2) {
            let sp = audio::speakers().ok();
            let rs = radios::radios().unwrap_or_default();
            let on = |k| rs.iter().find(|r| r.kind == k).map(|r| r.on);
            let s = Sound {
                volume: sp.map(|s| (s.volume, s.muted)), mic: audio::mic_muted().ok().flatten(), power: power::power_mode(),
                wifi: on(radios::Kind::Wifi), bluetooth: on(radios::Kind::Bluetooth),
                cpu: cpu.sample().round() as u8, ram: sysinfo::memory().used_percent().round() as u8,
            };
            if sound_was.as_ref() != Some(&s) { sound_was = Some(s.clone()); post(Msg::Day(Sys::Sound(s))); }
        }
        if WANT_MIXER.load(Ordering::Relaxed) {
            let apps = mixer::list().unwrap_or_default();
            if mixer_was.as_ref() != Some(&apps) { mixer_was = Some(apps.clone()); post(Msg::Day(Sys::Mixer(apps))); }
        } else { mixer_was = None; }
        i += 1;
    }
}

fn track_key(n: &media::NowPlaying) -> String { format!("{}\u{1}{}", n.title, n.artist) }

/// The sound's level now (0–1), read 30 times a second while the Music page shows.
pub fn level() -> f32 { f32::from_bits(LEVEL.load(Ordering::Relaxed)) }

fn name_of(p: &Path) -> String { p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned()) }

/// A to-do's or timer's id as the island's u64.
pub(crate) fn id64(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

impl Today {
    pub fn start(dir: &Path) -> Today {
        let (tx, rx) = mpsc::channel::<Job>();
        let _ = std::thread::Builder::new().name("day".into()).spawn(move || worker(rx));
        let _ = std::thread::Builder::new().name("level".into()).spawn(|| loop {
            if WANT_PEAK.load(Ordering::Relaxed) {
                LEVEL.store(audio::peak().unwrap_or(0.0).to_bits(), Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(33));
            } else {
                LEVEL.store(0, Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(250));
            }
        });
        Today::with(dir, tx)
    }

    /// The day read from its files; `jobs` go to the worker.
    fn with(dir: &Path, jobs: Sender<Job>) -> Today {
        let (now, l) = (now_ms(), local());
        Today {
            dir: dir.to_path_buf(), jobs, np: None, track: String::new(), cover: None, lyrics: Default::default(), sound: Sound::default(),
            apps: vec![], clips: History::default(), thumbs: HashMap::new(), shelf: load_shelf(dir), shelf_saved: load_shelf(dir), snip: None,
            notes: Notes::load(dir), todos: Todos::load(dir), focus: focus::Focus::default(), timers: Timers::default(),
            screen: Screen::load(dir, now, l), well: wellness::fresh(now, l), undo: None, remind: None, guard: Default::default(), prayer: None, minute: 0, fg: String::new(),
        }
    }

    fn job(&self, f: impl FnOnce() + Send + 'static) { let _ = self.jobs.send(Box::new(f)); }

    pub fn save(&mut self) {
        if let Err(e) = self.screen.save() { warn!("screen time", "not saved: {e}"); }
    }
}

impl App {
    /// Everything the pages show, from what the services know now.
    /// Home's "Today with your agents": today's once it has something, yesterday's until then.
    fn agents_day(&self) -> Option<(bool, pebble_state::today::Day)> {
        let now = now_ms();
        let d = pebble_state::today::days_at(&self.agents.days, now, pebble_core::time::utc_offset_minutes(now));
        let busy = |x: &pebble_state::today::Day| x.tasks > 0 || x.spent.values().any(|s| pebble_state::today::spent_of(s) > 0.0);
        if busy(&d.today) { Some((true, d.today)) } else { d.yesterday.filter(busy).map(|y| (false, y)) }
    }

    pub fn push_day(&mut self) {
        if self.scene.is_some() { return }
        crate::phone::set_shelf(&self.today.shelf);
        if self.today.shelf != self.today.shelf_saved {
            self.today.shelf_saved = self.today.shelf.clone();
            let list: Vec<serde_json::Value> = self.today.shelf.iter().map(|p| serde_json::json!({ "path": p.display().to_string() })).collect();
            if let Err(e) = pebble_core::store::write_json_atomic(&self.today.dir.join("shelf.json"), &serde_json::Value::Array(list)) { warn!("shelf", "not saved: {e}"); }
        }
        let s = &self.store.settings;
        let (now, l) = (now_ms(), local());
        let td = &self.today;
        let media = td.np.as_ref().filter(|n| !n.title.is_empty()).map(|n| d::Media {
            title: n.title.clone(), artist: n.artist.clone(), album: n.album.clone(), app: n.app.clone(),
            playing: n.status == media::Status::Playing, can_previous: n.can_previous, can_next: n.can_next, can_seek: n.can_seek,
            position_ms: n.position_ms, duration_ms: n.duration_ms, at_ms: n.updated_at_ms,
        });
        let focus = td.focus.timer.map(|tm| {
            // the island counts rounds from 0
            let (round, rounds) = (td.focus.in_cycle(now, l), focus::ROUNDS);
            d::Focus { left_s: i64::from(td.focus.left(now).unwrap_or(0)), total_s: i64::from(tm.seconds), paused: tm.left.is_some(), on_break: tm.is_break, round, rounds }
        });
        let focus_done = td.focus.offer(now, l).map(|o| d::FocusDone {
            was_break: o.was_break, round_s: i64::from(o.round_seconds), today: o.today, long_break_due: o.break_seconds == Some(focus::LONG_BREAK_SECONDS),
        });
        let clips = td.clips.items().iter().map(|it| match &it.content {
            Content::Text(text) => d::Clip { id: it.id, text: Some(if clip::looks_secret(text) { clip::mask(text) } else { text.chars().take(300).collect() } /* the list shows its start */), thumb: None, size: String::new(), pinned: it.pinned, at: it.at },
            Content::Picture(p) => d::Clip { id: it.id, text: None, thumb: td.thumbs.get(&it.id).cloned(), size: format!("{} × {}", p.width, p.height), pinned: it.pinned, at: it.at },
        }).collect();
        let day = Day {
            music_on: s.music.enabled, media, cover: td.cover.clone(),
            lyrics: if s.music.lyrics { td.lyrics.1.clone() } else { vec![] }, level: level(),
            volume: td.sound.volume, apps: td.apps.iter().map(|a| d::AppSound { name: a.name.clone(), pid: a.pid, volume: a.volume, muted: a.muted }).collect(),
            mic_muted: td.sound.mic,
            power: td.sound.power.map(|p| match p { power::PowerMode::Efficiency => d::Power::Efficiency, power::PowerMode::Balanced => d::Power::Balanced, power::PowerMode::Performance => d::Power::Performance }),
            cpu: td.sound.cpu, ram: td.sound.ram, wifi: td.sound.wifi, bluetooth: td.sound.bluetooth,
            shelf: td.shelf.iter().map(|p| d::ShelfFile { path: p.display().to_string(), name: name_of(p), size: std::fs::metadata(p).map_or(0, |m| m.len()), icon: None }).collect(),
            clipboard_on: s.clipboard.enabled, clips,
            notes: td.notes.list.iter().map(|n| d::Note { id: n.id.clone(), text: n.text.clone(), at: n.at }).collect(),
            tasks: td.todos.list.iter().map(|x| d::Task { id: x.id.clone(), text: x.text.clone(), due: x.due, daily: x.daily.unwrap_or(false), done: x.done, done_at: x.done_at }).collect(),
            focus, focus_done, focus_sound: s.music.focus_sound.clone(),
            timers: td.timers.running().iter().map(|x| d::Timer { id: id64(&x.id), name: x.name.clone(), ends_at: x.ends_at }).collect(),
            prayer: td.prayer.clone(),
            screen: if s.screen_time.enabled { td.screen.top(5).into_iter().map(|a| (a.name, a.seconds.max(0) as u64)).collect() } else { vec![] },
            glasses: td.well.glasses,
            update: crate::updates::ready(),
            drop: self.phone_view(),
            agents_day: self.agents_day(),
            week: pebble_state::today::week_of(&self.agents.days, now, utc_offset_minutes(now)),
            undo: td.undo.as_ref().map(|u| u.1.clone()),
            reminder: td.remind.as_ref().map(|(r, sub, _)| match r {
                Remind::Task(_) => d::Reminder { icon: "task", title: t("m.todoDue", &[]), sub: sub.clone(), yes: t("i.todo.done", &[]), no: t("i.todo.snooze", &[]) },
                Remind::Water => d::Reminder { icon: "water", title: t("well.water", &[]), sub: sub.clone(), yes: t("i.well.drank", &[]), no: t("i.well.later", &[]) },
                Remind::Stand => d::Reminder { icon: "stand", title: t("well.stand", &[]), sub: sub.clone(), yes: t("i.todo.done", &[]), no: t("i.well.later", &[]) },
            }),
            ..Default::default()
        };
        let day = self.pc_day(day);
        self.island.set_day(day);
    }

    /// The music page or mixer came into view or left it: read the level and the apps only while they show.
    pub fn day_watch(&self) {
        WANT_PEAK.store(self.island.music_showing(), Ordering::Relaxed);
        WANT_MIXER.store(self.island.mixer_showing(), Ordering::Relaxed);
    }

    pub fn day_msg(&mut self, m: Sys) {
        match m {
            Sys::Media(np) => self.today.np = np,
            Sys::Cover(key, img) => {
                self.today.cover = img;
                self.today.lyrics = (key.clone(), vec![]);
                self.today.track = key.clone();
                self.fetch_lyrics(key);
            }
            Sys::Lyrics(key, lines) => if key == self.today.track { self.today.lyrics = (key, lines) },
            Sys::Sound(s) => self.today.sound = s,
            Sys::Mixer(apps) => self.today.apps = apps,
            Sys::Ocr(text) => if self.store.settings.clipboard.enabled { self.today.clips.push(Content::Text(text), now_ms()); },
        }
        self.push_day();
    }

    /// Lyrics (or Music) switched on during a song: this one's too, not only the next one's.
    pub(crate) fn lyrics_now(&self) { if self.today.lyrics.1.is_empty() { self.fetch_lyrics(self.today.track.clone()); } }

    fn fetch_lyrics(&self, key: String) {
        let s = &self.store.settings.music;
        let Some(n) = self.today.np.as_ref().filter(|_| s.enabled && s.lyrics && !key.is_empty()) else { return };
        let song = pebble_extras::lyrics::Song { title: n.title.clone(), artist: n.artist.clone(), album: n.album.clone(), duration_ms: n.duration_ms };
        let dir = self.today.dir.clone();
        let _ = std::thread::Builder::new().name("lyrics".into()).spawn(move || {
            match pebble_extras::lyrics::Lyrics::new(&dir).get(&song) {
                Ok(Some(lines)) => post(Msg::Day(Sys::Lyrics(key, lines.into_iter().map(|l| (l.t, l.text)).collect()))),
                Ok(None) => {}
                Err(e) => info!("lyrics", "none for this song: {e}"),
            }
        });
    }

    fn offer_undo(&mut self, what: Undone, key: &str) {
        self.today.undo = Some((what, t(key, &[]), Instant::now()));
    }

    fn peek(&mut self, icon: &'static str, title: String, sub: String) {
        self.island.show_peek(Peek { icon, title, sub, value: String::new(), ring: 0.0, warn: false });
    }

    fn chime(&self) { if self.store.settings.features.sound { sound::play_chime(1.0); } }

    /// The focus sound plays only while a round runs.
    fn focus_sound(&self) {
        let kind = match self.store.settings.music.focus_sound.as_str() { "rain" => Some(sound::Noise::Rain), "deep" => Some(sound::Noise::Deep), "waves" => Some(sound::Noise::Waves), _ => None };
        match kind { Some(k) if self.today.focus.focusing() => sound::start_noise(k, 0.5), _ => sound::stop_noise() }
    }

    /// What a page asked for.
    pub fn day_do(&mut self, what: Do) {
        if matches!(what, Do::DropStart | Do::DropStop | Do::DropHelp | Do::DropNetwork | Do::DropAllow) { return self.phone_do(what) }
        let now = now_ms();
        let td = &mut self.today;
        match what {
            d @ (Do::ChatTyped(_) | Do::ChatEnter(_) | Do::ChatAsk(_) | Do::ChatStop | Do::ChatClear | Do::ChatWindows | Do::ChatLook(_)
                | Do::ChatDictate | Do::ChatSignIn | Do::ChatSay(_) | Do::ChatSetBox(_) | Do::ChatAnswer(..) | Do::ChatUndo(_)
                | Do::WordCheck | Do::WordTick(_) | Do::WordApply | Do::WordClose) => return self.chat_do(d),
            d @ (Do::WidgetOpen(..) | Do::RowOpen(..) | Do::WidgetAct { .. }) => return self.pc_do(d),
            Do::Awake(on) => return self.save(&serde_json::json!({ "features": { "keepAwake": on } })),
            Do::MediaToggle => {
                // the button flips at once; the player's own report follows within ~150 ms
                if let Some(n) = td.np.as_mut() { n.status = if n.status == media::Status::Playing { media::Status::Paused } else { media::Status::Playing }; }
                td.job(|| { let _ = media::control(media::Command::PlayPause); });
            }
            Do::MediaPrevious => td.job(|| { let _ = media::control(media::Command::Previous); }),
            Do::MediaNext => td.job(|| { let _ = media::control(media::Command::Next); }),
            Do::Seek(ms) => td.job(move || { let _ = media::control(media::Command::Seek { ms }); }),
            Do::Volume(v) => { if let Some(x) = &mut td.sound.volume { x.0 = v; } td.job(move || { let _ = audio::set_volume(v); }) }
            Do::Mute(m) => { if let Some(x) = &mut td.sound.volume { x.1 = m; } td.job(move || { let _ = audio::set_muted(m); }) }
            Do::AppVolume(pid, v) => if let Some(a) = td.apps.iter_mut().find(|a| a.pid == pid) {
                a.volume = v;
                let p = a.process.clone();
                td.job(move || { let _ = mixer::set_volume(&p, v); });
            },
            Do::AppMute(pid, m) => if let Some(a) = td.apps.iter_mut().find(|a| a.pid == pid) {
                a.muted = m;
                let p = a.process.clone();
                td.job(move || { let _ = mixer::set_muted(&p, m); });
            },
            Do::MicToggle => if let Some(m) = td.sound.mic { td.sound.mic = Some(!m); td.job(move || { let _ = audio::set_mic_muted(!m); }); },
            Do::Power(p) => {
                let p = match p { d::Power::Efficiency => power::PowerMode::Efficiency, d::Power::Balanced => power::PowerMode::Balanced, d::Power::Performance => power::PowerMode::Performance };
                td.sound.power = Some(p);
                td.job(move || { let _ = power::set_power_mode(p); });
            }
            Do::Radio(wifi, on) => {
                let k = if wifi { radios::Kind::Wifi } else { radios::Kind::Bluetooth };
                if wifi { td.sound.wifi = Some(on) } else { td.sound.bluetooth = Some(on) }
                // Windows may not let an app switch a radio: then its own page opens
                td.job(move || if !radios::set(k, on).unwrap_or(false) { radios::open_settings(k) });
            }
            Do::RadioList(wifi) => td.job(move || if wifi { radios::open_wifi_list() } else { radios::open_bluetooth_list() }),
            Do::Settings(tab) => self.settings_open(pebble_settings::Tab::from_key(tab)),
            Do::TipSeen(tip) => {
                let mut seen = self.store.settings.general.tips_seen.clone();
                if !seen.iter().any(|s| s == tip) { seen.push(tip.to_string()); self.save(&serde_json::json!({ "general": { "tipsSeen": seen } })); }
            }
            Do::Update => unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(self.win.hwnd), windows::Win32::UI::WindowsAndMessaging::WM_COMMAND, windows::Win32::Foundation::WPARAM(crate::tray::UPDATE), windows::Win32::Foundation::LPARAM(0)); },
            Do::DropStart | Do::DropStop | Do::DropHelp | Do::DropNetwork | Do::DropAllow => {} // phone_do
            Do::ShelfOpen(p) => { if let Err(e) = pebble_shell::open::open(Path::new(&p)) { warn!("shelf", "could not open: {e}"); } }
            Do::ShelfReveal(p) => { let _ = pebble_shell::open::show_in_folder(Path::new(&p)); }
            Do::ShelfRemove(p) => if let Some(i) = td.shelf.iter().position(|x| x.display().to_string() == p) {
                let f = td.shelf.remove(i);
                self.offer_undo(Undone::Files(vec![(i, f)]), "i.undo.file");
            },
            Do::ShelfClear => { let all = std::mem::take(&mut td.shelf).into_iter().enumerate().collect(); self.offer_undo(Undone::Files(all), "i.undo.shelf"); }
            Do::ShelfDrag(p) => {
                let hwnd = self.win.hwnd;
                // the drag runs its own loop until you let go; the press is over by then
                unsafe { let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture(); }
                let _ = pebble_shell::drag::drag_files(hwnd, &[Path::new(&p)]);
                self.island.mouse_up(-1.0, -1.0);
            }
            Do::Snip => match pebble_shell::snip::start() { Ok(s) => td.snip = Some(s), Err(e) => warn!("snip", "could not start: {e}") },
            Do::ClipCopy(id) => if let Some(it) = td.clips.get(id) {
                let r = match &it.content { Content::Text(s) => pebble_shell::clipwatch::copy_text(s), Content::Picture(p) => pebble_shell::clipwatch::copy_image(&p.png) };
                if let Err(e) = r { warn!("clipboard", "not copied: {e}"); }
            },
            Do::ClipPin(id) => td.clips.toggle_pin(id),
            Do::ClipRemove(id) => if let Some(it) = td.clips.remove(id) { self.offer_undo(Undone::Clips(vec![it]), "i.undo.clip"); },
            Do::ClipClear => { let all = td.clips.clear(); if !all.is_empty() { self.offer_undo(Undone::Clips(all), "i.undo.clipboard"); } }
            Do::NoteNew => match td.notes.create(now) {
                Some(id) => { self.save_notes(); self.island.show_note(id); }
                None => self.toast(&t("i.page.notes", &[]), &t("i.full", &[("n", &pebble_extras::notes::MAX.to_string())]), None, None),
            },
            Do::NoteDelete(id) => if td.notes.delete(&id) { self.save_notes(); self.offer_undo(Undone::Note, "i.undo.note"); },
            Do::NoteSave(id, text) => if td.notes.edit(&id, &text, now) { self.save_notes(); },
            Do::TaskAdd { text, due, daily } => match td.todos.add(&text, due, daily, now) {
                Some(_) => self.save_todos(),
                None => self.toast(&t("i.todo.title", &[]), &t("i.full", &[("n", &pebble_extras::todos::MAX.to_string())]), None, None),
            },
            Do::TaskToggle(id) => if td.todos.toggle(&id, now) { self.save_todos(); },
            Do::TaskRemove(id) => if td.todos.delete(&id) { self.save_todos(); self.offer_undo(Undone::Todo, "i.undo.todo"); },
            Do::FocusStart { seconds, on_break } => { td.focus.start(seconds.clamp(1, i64::from(focus::MAX_SECONDS)) as u32, on_break, now); self.focus_sound(); }
            Do::FocusPause => { td.focus.pause(now); self.focus_sound(); }
            Do::FocusResume => { td.focus.resume(now); self.focus_sound(); }
            Do::FocusStop => { td.focus.stop(); self.focus_sound(); }
            Do::FocusSound(s) => {
                if let Err(e) = self.store.update(&serde_json::json!({ "music": { "focusSound": s } })) { warn!("settings", "focus sound not saved: {e}"); }
                self.store.settings.music.focus_sound = s;
                self.focus_sound();
            }
            Do::TimerStop(id) => if let Some(x) = td.timers.running().iter().find(|x| id64(&x.id) == id).map(|x| x.id.clone()) { td.timers.stop(&x); },
            Do::Remind(yes) => if let Some((r, _, _)) = td.remind.take() {
                let w = self.store.settings.wellness.clone();
                match r {
                    Remind::Task(id) => { if yes { td.todos.finish(&id, now); } else { td.todos.snooze(&id, pebble_extras::todos::SNOOZE_MINUTES, now); } self.save_todos(); }
                    Remind::Water => td.well = wellness::answer(&td.well, wellness::Kind::Water, yes, now, &w),
                    Remind::Stand => td.well = wellness::answer(&td.well, wellness::Kind::Stand, yes, now, &w),
                }
            },
            Do::Undo => if let Some((what, _, _)) = td.undo.take() {
                match what {
                    Undone::Note => { td.notes.undo_delete(); self.save_notes(); }
                    Undone::Todo => { td.todos.undo_delete(); self.save_todos(); }
                    Undone::Files(files) => for (i, f) in files { let i = i.min(td.shelf.len()); td.shelf.insert(i, f); },
                    Undone::Clips(items) => td.clips.restore(items),
                }
            },
        }
        self.push_day();
    }

    /// The mic shortcut: every microphone muted or on, and a peek that says which.
    pub fn mic_by_key(&mut self) {
        let Some(muted) = self.today.sound.mic else { return };
        self.day_do(Do::MicToggle);
        let value = if muted { t("i.peek.on", &[]) } else { t("i.peek.mutedValue", &[]) };
        self.island.show_peek(Peek { icon: if muted { "mic" } else { "micoff" }, title: t("i.peek.micTitle", &[]), sub: t("i.peek.micSub", &[]), value, ring: 1.0, warn: !muted });
    }

    pub fn today_focusing(&self) -> bool { self.today.focus.focusing() }
    pub fn today_guard(&mut self) -> &mut pebble_extras::guard::Guard { &mut self.today.guard }

    fn save_notes(&self) { if let Err(e) = self.today.notes.save() { warn!("notes", "not saved: {e}"); } }
    fn save_todos(&self) { if let Err(e) = self.today.todos.save() { warn!("to-do", "not saved: {e}"); } }

    /// WM_CLIPBOARDUPDATE: a snip lands on the shelf (its text in the list), anything else copied goes in the list.
    pub fn clip_changed(&mut self) {
        let now = now_ms();
        if let Some(s) = &self.today.snip {
            if let Some(taken) = s.take() {
                self.today.snip = None;
                self.today.shelf.insert(0, taken.file);
                let png = taken.picture.png;
                let _ = std::thread::Builder::new().name("ocr".into()).spawn(move || match pebble_shell::ocr::ocr_png(&png) {
                    Ok(text) if !text.trim().is_empty() => post(Msg::Day(Sys::Ocr(text))),
                    Ok(_) => {}
                    Err(e) => info!("snip", "no text read: {e}"),
                });
                self.island.open_page(PageId::Files);
                self.push_day();
                return;
            }
            if s.expired() { self.today.snip = None; }
        }
        if !self.store.settings.clipboard.enabled { return }
        let Some(c) = pebble_shell::clipwatch::read_clip() else { return };
        let thumb = match &c { Content::Picture(p) => Image::decode(&p.thumb, 96).ok(), _ => None };
        if let Some(id) = self.today.clips.push(c, now) {
            if let Some(img) = thumb { self.today.thumbs.insert(id, img); }
            let live: std::collections::HashSet<u64> = self.today.clips.items().iter().map(|i| i.id).collect();
            self.today.thumbs.retain(|id, _| live.contains(id));
        }
        self.push_day();
    }

    /// A file from the phone goes on the shelf.
    pub(crate) fn shelve(&mut self, f: PathBuf) {
        if !self.today.shelf.contains(&f) { self.today.shelf.insert(0, f); }
        self.today.shelf.truncate(30);
    }

    /// WM_DROP: files dragged over the island make its line say where they go; dropped, they go on the shelf.
    pub fn dropped(&mut self, what: usize) {
        self.island.set_dropping(matches!(what, pebble_shell::drop::ENTER | pebble_shell::drop::OVER) && !self.island.open);
        if what == pebble_shell::drop::DROP {
            // files only: a folder dropped on the island can't be sent to the phone or shown on the shelf
            for f in pebble_shell::drop::take_dropped().into_iter().filter(|f| f.is_file()) {
                if !self.today.shelf.contains(&f) { self.today.shelf.insert(0, f); }
            }
            self.today.shelf.truncate(30);
            let n = self.today.shelf.len().to_string();
            if !self.island.open { self.peek("files", t("i.page.files", &[]), t("i.home.onShelf", &[("n", &n)])); }
            self.push_day();
        }
    }

    /// Each second: reminders, focus and timers ending, the undo offer running out; each minute: water and stand-up,
    /// screen time, prayer, daily tasks on a new day.
    pub fn day_tick(&mut self) {
        self.talk_tick();
        let (now, l) = (now_ms(), local());
        let mut changed = self.today.focus.timer.is_some() || !self.today.timers.running().is_empty();
        if self.today.undo.as_ref().is_some_and(|u| u.2.elapsed() >= UNDO_FOR) { self.today.undo = None; changed = true; }
        if self.today.remind.as_ref().is_some_and(|r| r.2.elapsed() >= REMIND_FOR) { self.today.remind = None; changed = true; }
        for id in self.today.todos.due(now) {
            let text = self.today.todos.list.iter().find(|x| x.id == id).map(|x| x.text.clone()).unwrap_or_default();
            self.chime();
            self.toast(&t("m.todoDue", &[]), &text, None, Some("extras"));
            self.today.remind = Some((Remind::Task(id), text, Instant::now()));
            self.save_todos();
            changed = true;
        }
        if let Some(e) = self.today.focus.tick(now, l) {
            self.chime();
            let (title, body) = match e {
                focus::Event::RoundDone(s) => (t("i.focus.roundDone", &[]), t("m.focusOverBody", &[("n", &(s / 60).to_string())])),
                focus::Event::BreakOver(_) => (t("i.focus.breakOver", &[]), String::new()),
            };
            self.peek("focus", title.clone(), body.clone());
            self.toast(&title, &body, None, Some("extras"));
            self.focus_sound();
            changed = true;
        }
        for x in self.today.timers.ended(now) {
            self.chime();
            let name = if x.name.is_empty() { t("i.timer.name", &[]) } else { x.name };
            self.peek("focus", t("i.timer.done", &[]), name.clone());
            self.toast(&t("m.timerDone", &[]), &name, None, Some("extras"));
            changed = true;
        }
        self.guard_look();
        self.reset_look(now);
        let minute = now / 60_000;
        if minute != self.today.minute {
            self.today.minute = minute;
            self.day_minute(now, l);
            changed = true;
        }
        if changed { self.push_day(); self.changed(); }
    }

    fn day_minute(&mut self, now: i64, l: Local) {
        let idle = pebble_win::idle::idle_seconds() as i64;
        let s = self.store.settings.clone();
        if self.today.todos.reopen_daily(now, l) { self.save_todos(); }
        // water and stand-up
        let (kind, st) = wellness::check(&self.today.well, now, idle, &s.wellness, l);
        self.today.well = st;
        match kind {
            Some(wellness::Kind::Water) => { self.chime(); self.today.remind = Some((Remind::Water, t("i.well.water", &[]), Instant::now())); }
            Some(wellness::Kind::Stand) => { self.chime(); self.today.remind = Some((Remind::Stand, t("i.well.stand", &[]), Instant::now())); }
            None => {}
        }
        // screen time: the app in front, counted while you're there (Settings → Screen time off: nothing is counted)
        if s.screen_time.enabled {
            let fg = foreground_app();
            if fg != self.today.fg { self.today.fg = fg.clone(); self.today.screen.foreground(&fg, now, idle, l); }
            if self.today.screen.tick(now, idle, l) && (now / 60_000) % 5 == 0 { self.today.save(); }
        }
        // prayer: the next one; when its time comes, a peek, a chime and (if asked) a toast and music paused
        let p = &s.prayer;
        let next = match (p.enabled, p.lat, p.lng) {
            (true, Some(lat), Some(lng)) => {
                let method = pebble_prayer::Method::parse(&p.method).unwrap_or(pebble_prayer::Method::MuslimWorldLeague);
                pebble_prayer::next_prayer(lat, lng, method, pebble_prayer::Madhab::parse(&p.madhab), now, utc_offset_minutes(now)).map(|(pr, at)| (pr.name().to_string(), at))
            }
            _ => None,
        };
        if let Some((name, at)) = self.today.prayer.clone() && at <= now && now - at < 5 * 60_000 && next.as_ref().is_none_or(|n| n.1 != at) {
            let title = t("i.prayer.now", &[]);
            let sub = format!("{} · {}", t(&format!("prayer.{name}"), &[]), clock_time(at));
            self.chime();
            self.peek("moon", title.clone(), sub.clone());
            if p.notify { self.toast(&t("m.prayerNow", &[("city", &p.city)]), &sub, None, Some("extras")); }
            if p.pause_music && self.today.np.as_ref().is_some_and(|n| n.status == media::Status::Playing) {
                self.today.job(|| { let _ = media::control(media::Command::Pause); });
            }
        }
        self.today.prayer = next;
    }
}

/// The program in front ("chrome"), or "" for none.
fn foreground_app() -> String {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)); }
    if pid == 0 || pid == std::process::id() { return String::new() }
    pebble_win::process::name_of(pid).unwrap_or_default()
}

/// The shelf kept across restarts (as Electron's shelf.json): the files that are still there.
fn load_shelf(dir: &Path) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(dir.join("shelf.json")) else { return vec![] };
    let list: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap_or_default();
    list.iter().filter_map(|v| v["path"].as_str()).map(PathBuf::from).filter(|p| p.is_file()).take(30).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn ids_are_stable_and_distinct() {
        assert_eq!(super::id64("a"), super::id64("a"));
        assert_ne!(super::id64("a"), super::id64("b"));
    }
}

