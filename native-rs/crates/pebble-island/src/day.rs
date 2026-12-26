// "Your day": what the Home, Music, Files, Clipboard, Notes and Focus pages show, filled in by the app from its
// services (media, audio, shelf, clipboard, notes, timers, prayer…), and what those pages ask the app to do.
// The island stays free of the services themselves: it only draws this and sends back `Do`.
use pebble_ui::gfx::Image;

/// The open island's pages, in the order of the page row (PAGES in pages.ts).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PageId { #[default] Home, Agents, Chat, Music, Files, Clipboard, Notes, Focus, Widgets }

impl PageId {
    pub const ALL: [PageId; 9] = [PageId::Home, PageId::Agents, PageId::Chat, PageId::Music, PageId::Files, PageId::Clipboard, PageId::Notes, PageId::Focus, PageId::Widgets];
    /// its i18n key (`i.page.{key}`) and the name Settings uses
    pub fn key(self) -> &'static str {
        match self {
            PageId::Home => "home", PageId::Agents => "agents", PageId::Chat => "chat", PageId::Music => "music", PageId::Files => "files",
            PageId::Clipboard => "clipboard", PageId::Notes => "notes", PageId::Focus => "focus", PageId::Widgets => "widgets",
        }
    }
    pub fn icon(self) -> &'static str { if self == PageId::Widgets { "grid" } else { self.key() } }
    /// a gap before it in the page row: you and the agents · what you play and keep · your own things
    pub fn group_start(self) -> bool { matches!(self, PageId::Music | PageId::Notes) }
}

/// What plays now (Windows' media session).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// the player's app id ("Spotify.exe", "SpotifyAB.SpotifyMusic_…!Spotify")
    pub app: String,
    pub playing: bool,
    pub can_previous: bool,
    pub can_next: bool,
    pub can_seek: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    /// when position_ms was read (ms): the position moves on from there while it plays
    pub at_ms: i64,
}

impl Media {
    /// The position now, moved on since it was read while playing.
    pub fn position_now(&self, now: i64) -> i64 {
        let p = if self.playing { self.position_ms + (now - self.at_ms).max(0) } else { self.position_ms };
        if self.duration_ms > 0 { p.clamp(0, self.duration_ms) } else { p.max(0) }
    }
    /// The player in words ("Spotify", "Edge"), like MusicPage's sourceOf.
    pub fn source(&self) -> String {
        const SOURCES: &[(&str, &str)] = &[("spotify", "Spotify"), ("msedge", "Edge"), ("edge", "Edge"), ("chrome", "Chrome"), ("firefox", "Firefox"),
            ("brave", "Brave"), ("opera", "Opera"), ("applemusic", "Apple Music"), ("apple", "Apple Music"), ("zune", "Media Player"),
            ("mediaplayer", "Media Player"), ("music.ui", "Media Player"), ("vlc", "VLC"), ("youtube", "YouTube"), ("deezer", "Deezer"), ("tidal", "TIDAL")];
        let low = self.app.to_lowercase();
        if let Some((_, name)) = SOURCES.iter().find(|(k, _)| low.contains(k)) { return name.to_string() }
        let tail = self.app.rsplit('!').next().unwrap_or(&self.app);
        let tail = tail.strip_suffix(".exe").or_else(|| tail.strip_suffix(".EXE")).unwrap_or(tail);
        tail.chars().take(16).collect()
    }
}

/// One app's own volume (Windows' volume mixer).
#[derive(Clone, Debug, PartialEq)]
pub struct AppSound { pub name: String, pub pid: u32, pub volume: f32, pub muted: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power { Efficiency, Balanced, Performance }

impl Power {
    pub const ALL: [Power; 3] = [Power::Efficiency, Power::Balanced, Power::Performance];
    pub fn key(self) -> &'static str { match self { Power::Efficiency => "efficiency", Power::Balanced => "balanced", Power::Performance => "performance" } }
}

/// A file kept on the shelf.
#[derive(Clone, Debug, PartialEq)]
pub struct ShelfFile { pub path: String, pub name: String, pub size: u64, pub icon: Option<Image> }

/// A copied text or picture, newest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub id: u64,
    /// the text (keys and tokens already shortened to their ends), or None for a picture
    pub text: Option<String>,
    pub thumb: Option<Image>,
    /// a picture's size in words ("640 × 480")
    pub size: String,
    pub pinned: bool,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note { pub id: String, pub text: String, pub at: i64 }

#[derive(Clone, Debug, PartialEq)]
pub struct Task { pub id: String, pub text: String, pub due: Option<i64>, pub daily: bool, pub done: bool, pub done_at: Option<i64> }

/// A focus round or break that runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Focus { pub left_s: i64, pub total_s: i64, pub paused: bool, pub on_break: bool, pub round: u32, pub rounds: u32 }

/// A round or a break just ended: offer the next one.
#[derive(Clone, Debug, PartialEq)]
pub struct FocusDone { pub was_break: bool, pub round_s: i64, pub today: u32, pub long_break_due: bool }

/// A reminder on the island's line with its two answers: a to-do (Done / In 10 min), water (Drank / Later), standing up.
#[derive(Clone, Debug, PartialEq)]
pub struct Reminder { pub icon: &'static str, pub title: String, pub sub: String, pub yes: String, pub no: String }

#[derive(Clone, Debug, PartialEq)]
pub struct Timer { pub id: u64, pub name: String, pub ends_at: i64 }

/// Everything the day's pages show.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Day {
    pub music_on: bool,
    pub media: Option<Media>,
    pub cover: Option<Image>,
    /// timed lyrics: (ms, line); empty when there are none
    pub lyrics: Vec<(i64, String)>,
    /// the sound's level now, 0–1 (the island's wave)
    pub level: f32,
    /// the system volume 0–1 and mute
    pub volume: Option<(f32, bool)>,
    pub apps: Vec<AppSound>,
    pub mic_muted: Option<bool>,
    pub power: Option<Power>,
    pub cpu: u8,
    pub ram: u8,
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    pub shelf: Vec<ShelfFile>,
    pub clipboard_on: bool,
    pub clips: Vec<Clip>,
    pub notes: Vec<Note>,
    pub tasks: Vec<Task>,
    pub focus: Option<Focus>,
    pub focus_done: Option<FocusDone>,
    /// "off", "rain", "deep", "waves"
    pub focus_sound: String,
    pub timers: Vec<Timer>,
    /// the next prayer: its i18n key ("fajr") and time
    pub prayer: Option<(String, i64)>,
    /// screen time today: (app, seconds), most first
    pub screen: Vec<(String, u64)>,
    pub glasses: u32,
    /// "Update to {version}"
    pub update: Option<String>,
    /// an undo offer: what just happened ("Note deleted"), until it times out
    pub undo: Option<String>,
    pub reminder: Option<Reminder>,
    /// connectors' widgets, and the ones on but in trouble
    pub widgets: Vec<crate::widgets::Widget>,
    pub trouble: Vec<crate::widgets::Trouble>,
    /// wireless accessories' batteries, lowest first
    pub batteries: Vec<crate::widgets::Battery>,
    /// this PC's battery: (level, charging), None on a desktop
    pub battery: Option<(u8, bool)>,
    pub sensors: crate::widgets::Sensors,
    /// the game strip shows (a full-screen game with the strip on)
    pub strip: bool,
    /// the phone drop, while it runs
    pub drop: Option<PhoneDrop>,
    /// what your agents did: (today's? else yesterday's, the day)
    pub agents_day: Option<(bool, pebble_state::today::Day)>,
    /// the last seven days with your agents, oldest first: (its noon, the day)
    pub week: Vec<(i64, pebble_state::today::Day)>,
}

/// The phone drop on the Files page: a QR code your phone's camera opens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PhoneDrop {
    pub qr: Vec<Vec<bool>>,
    pub connected: bool,
    pub received: u32,
    pub expires_at_ms: i64,
    /// Windows may block the phone: "public" (the network) or "firewall"
    pub blocked: Option<&'static str>,
    /// the troubleshooting steps show in place of the text
    pub help: bool,
}

impl Day {
    /// Today's tasks: (done, total).
    pub fn tasks_today(&self) -> (usize, usize) { (self.tasks.iter().filter(|t| t.done).count(), self.tasks.len()) }
    /// The next task with a time, not done yet.
    pub fn next_task(&self) -> Option<&Task> { self.tasks.iter().filter(|t| !t.done && t.due.is_some()).min_by_key(|t| t.due) }
    /// The lyric line sung at `pos` (a quarter second early reads better), if any.
    pub fn lyric_at(&self, pos: i64) -> Option<usize> { self.lyrics.iter().rposition(|(t, _)| *t <= pos + 250) }
    /// Line i's words that are not sung yet at `pos`, fainter (see `words::sung`).
    pub fn sung(&self, i: usize, pos: i64) -> Vec<(u32, u32, f32)> {
        let (at, text) = &self.lyrics[i];
        crate::words::sung(text.trim(), self.lyrics.get(i + 1).map_or(5_000, |n| n.0 - at), pos + 250 - at)
    }
    /// Music plays and Pebble shows it.
    pub fn playing(&self) -> bool { self.music_on && self.media.as_ref().is_some_and(|m| m.playing) }
}

/// What a page asks the app to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    MediaToggle, MediaPrevious, MediaNext, Seek(i64),
    Volume(f32), Mute(bool),
    AppVolume(u32, f32), AppMute(u32, bool),
    MicToggle,
    Power(Power),
    /// (wifi: else bluetooth, on)
    Radio(bool, bool),
    /// Windows' own list of networks (true) or devices (false)
    RadioList(bool),
    /// open Settings on a section ("" = where it was)
    Settings(&'static str),
    /// a tip was shown: it goes into general.tipsSeen
    TipSeen(&'static str),
    Update,
    /// the phone drop: start, stop, make the network Private, allow it in the firewall, the steps to try
    DropStart, DropStop, DropNetwork, DropAllow, DropHelp,
    ShelfOpen(String), ShelfReveal(String), ShelfRemove(String), ShelfClear, ShelfDrag(String),
    Snip,
    ClipCopy(u64), ClipPin(u64), ClipRemove(u64), ClipClear,
    NoteNew, NoteDelete(String), NoteSave(String, String),
    TaskAdd { text: String, due: Option<i64>, daily: bool }, TaskToggle(String), TaskRemove(String),
    FocusStart { seconds: i64, on_break: bool }, FocusPause, FocusResume, FocusStop, FocusSound(String),
    TimerStop(u64),
    /// the reminder's answer: yes (Done, Drank) or no (In 10 min, Later)
    Remind(bool),
    Undo,
    /// Pip's page: the words typed so far (for the instant answer)
    ChatTyped(String),
    /// Enter (or a click on the instant answer): the app takes the instant answer or sends the words to Pip
    ChatEnter(String),
    /// Tab: the words go to Pip even with an instant answer
    ChatAsk(String),
    ChatStop, ChatClear,
    /// list the windows to look at; look at one (0: none, cancel)
    ChatWindows, ChatLook(isize),
    ChatDictate, ChatSignIn,
    /// your answer to what Pip asks to do; take back something he did
    ChatAnswer(u64, bool), ChatUndo(u64),
    /// read an answer aloud, or stop reading it
    ChatSay(u64),
    /// put words in the box (a starter, a suggestion); the island does it itself
    ChatSetBox(String),
    /// Fix in Word: read the document and ask for fixes; tick or untick one; put the ticked ones in; close
    WordCheck, WordTick(usize), WordApply, WordClose,
    /// open a widget's link: (connector, widget id)
    WidgetOpen(String, String),
    /// open a card row's link: (connector, widget id, row)
    RowOpen(String, String, String),
    /// a card row's button; sure: the island asks for a second press first
    WidgetAct { connector: String, id: String, row: String, button: String, sure: bool },
    /// keep the PC awake while an agent works
    Awake(bool),
}

/// A choice that only changes what a page shows.
#[derive(Clone, Debug, PartialEq)]
pub enum View { Lyrics(bool), Mixer, ClipKind(u8), Todo(bool), Note(String), Minutes(i64), Daily, TipOk, WeekBy(By), WeekDay(usize) }

/// What the week's bars count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By { #[default] Tasks, Time, Cost }

/// Where the page row's pill goes, where it came from (x, width) and since when (island seconds).
#[derive(Clone, Copy, Debug)]
pub struct Pill { pub to: (f32, f32), pub from: (f32, f32), pub at: f32 }

/// The sound wave: x, y, bars, height, colour.
pub type Wave = (f32, f32, usize, f32, pebble_ui::Color);

pub type Lit = (Option<usize>, Vec<(u32, u32, f32)>);

/// The pages' own state (what each shows), kept by the island between frames.
#[derive(Clone, Debug, Default)]
pub struct Views {
    pub lyrics: bool,
    pub mixer: bool,
    /// 0 all, 1 text, 2 pictures
    pub clip_kind: u8,
    pub todo: bool,
    pub note: Option<String>,
    /// the note the editor holds and when it last told the app (to save half a second after you stop)
    pub editing: Option<String>,
    pub minutes: i64,
    pub daily: bool,
    /// "Copied" shows on this item until then (island seconds)
    pub copied: Option<(u64, f32)>,
    /// Pip's conversation: how far up from the newest words, and the most it can go
    pub chat_scroll: f32,
    pub chat_scroll_max: f32,
    /// the box's words last told to the app, and the last `set_box` applied
    pub chat_typed: String,
    pub chat_set: u64,
    /// a once-only tip showing now: "ask", "tuck" or "drop"
    pub tip: Option<&'static str>,
    /// something on a page moves until then (island seconds)
    pub moves_until: f32,
    /// the page row's pill slides
    pub pill: Option<Pill>,
    /// where the sound wave goes this frame (`draw_moving` draws it)
    pub wave: std::cell::Cell<Option<Wave>>,
    /// the words on the small island as last drawn: the line, those not sung yet (see `Day::sung`)
    pub lit: Option<Lit>,
    /// the lyrics column follows the song: the line it shows, how far off it began, since when
    pub sung: Option<(usize, f32, f32)>,
    /// the cover leans to the mouse: how much now (−1 to 1 each way), and when that was
    pub lean: (f32, f32, f32),
    /// Pip's answer you watch arrive: its id and when each of its words landed
    pub land: Option<(u64, Vec<f32>)>,
    /// what is on screen (page, history, usage) and since when: its bars fill and its rows arrive then
    pub shown: Option<(PageId, bool, bool)>,
    pub shown_at: f32,
    /// what the week's bars count; before, and since when it changed
    pub week_by: By,
    pub week_was: (By, f32),
    /// a card row's button that waits for a second press, and since when
    pub sure: Option<(Do, f32)>,
    /// rows that just left the cards, buttons that just worked
    pub left: crate::widgets::Left,
    /// the small globe that turns while Pip thinks: its middle (`draw_moving` draws it)
    pub globe: std::cell::Cell<Option<(f32, f32)>>,
    /// the rings that turn on buttons at work (`draw_moving` draws them too)
    pub spins: std::cell::RefCell<Vec<crate::widgets::Spin>>,
}

/// How long a button asks "Sure?" (seconds); a second press sooner than SURE_FROM is a double click, not a yes.
pub const SURE: f32 = 3.0;
pub const SURE_FROM: f32 = 0.35;

impl Views {
    /// Seconds since this page (or tab) came on screen; long ago without motion.
    pub fn age(&self, t: f32, reduced: bool) -> f32 { if reduced { 99.0 } else { t - self.shown_at } }

    /// A press on a card row's button: does it act now? One that needs a second press only starts asking.
    pub fn confirm(&mut self, d: &Do, t: f32) -> bool {
        if !matches!(d, Do::WidgetAct { sure: true, .. }) { return true }
        match &self.sure {
            Some((asked, at)) if asked == d => { if t - at < SURE_FROM { return false } self.sure = None; true }
            _ => { self.sure = Some((d.clone(), t)); false }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_moves_on_while_playing_and_names_its_player() {
        let mut m = Media { position_ms: 10_000, duration_ms: 12_000, at_ms: 1_000, playing: true, app: "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify".into(), ..Media::default() };
        assert_eq!(m.position_now(2_000), 11_000);
        assert_eq!(m.position_now(99_000), 12_000, "never past the end");
        m.playing = false;
        assert_eq!(m.position_now(99_000), 10_000);
        assert_eq!(m.source(), "Spotify");
        m.app = "foobar2000.exe".into();
        assert_eq!(m.source(), "foobar2000");
    }

    #[test]
    fn merging_takes_a_second_press_that_is_not_a_double_click() {
        let act = |row: &str, sure| Do::WidgetAct { connector: "github".into(), id: "card".into(), row: row.into(), button: "merge".into(), sure };
        let mut v = Views::default();
        assert!(v.confirm(&act("a", false), 1.0), "this one doesn't ask");
        assert!(!v.confirm(&act("a", true), 1.0));
        assert!(!v.confirm(&act("a", true), 1.1), "a double click");
        assert!(!v.confirm(&act("b", true), 2.0), "another row asks for itself");
        assert!(v.confirm(&act("b", true), 3.0));
        assert!(v.sure.is_none());
    }

    #[test]
    fn lyrics_and_tasks() {
        let d = Day { lyrics: vec![(0, "a".into()), (5_000, "b".into())], tasks: vec![
            Task { id: "1".into(), text: "x".into(), due: Some(9), daily: false, done: false, done_at: None },
            Task { id: "2".into(), text: "y".into(), due: Some(5), daily: false, done: true, done_at: None },
            Task { id: "3".into(), text: "z".into(), due: None, daily: false, done: false, done_at: None },
        ], ..Day::default() };
        assert_eq!(d.lyric_at(4_800), Some(1), "a quarter second early");
        assert_eq!(d.lyric_at(1_000), Some(0));
        assert_eq!(d.tasks_today(), (1, 3));
        assert_eq!(d.next_task().map(|t| t.id.as_str()), Some("1"));
    }
}
