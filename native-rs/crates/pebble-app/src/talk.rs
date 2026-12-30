// Pip's page on the app side (index.ts: chat.*, look, say): the conversation (pebble-ai) streams on its own thread,
// Look captures a window and reads its text, answers are read aloud with a natural (Piper) or Windows voice.
// Workers post `Ev` back through the agents' channel; `push_chat` turns it all into the island's `Chat`.
use crate::App;
use crate::agents::{Msg, post};
use pebble_ai::actions::{Act, Did, Done, State};
use pebble_ai::chat::Chat as Ai;
use pebble_ai::voices::{EngineState, Voices};
use pebble_ai::{Look, Role};
use pebble_core::{info, t, warn};
use pebble_island::chat::{Chat, Instant, Message, Window, Word, WordFix};
use pebble_island::day::{Do, PageId};
use pebble_quick::{Answer, How};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant as Clock};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, KillTimer, SetTimer};

pub enum Ev {
    /// the conversation moved on (a chunk, an answer, an error)
    Changed,
    /// the answer is finished (read it aloud when that is on)
    Answered(String),
    /// a window was captured and read; None: it could not be
    Looked(Option<Look>),
    /// an answer was turned into speech: (message id, the WAV), or it could not be
    Spoken(u64, Result<PathBuf, String>),
    /// today's exchange rates (units per euro)
    Rates(Result<HashMap<String, f64>, String>),
    /// a translation for (its key, the result)
    Translated(String, Result<String, String>),
    /// Fix in Word moved on
    Word(WordEv),
    /// Pip wants to do something (or, false, asks whether he could): the AI's thread waits for the answer
    Act(Act, bool, std::sync::mpsc::Sender<Result<Done, String>>),
}

pub enum WordEv { Read(String), Fixes(Vec<pebble_ai::word::Fix>), Applied { applied: usize, picked: usize }, Failed(String) }

pub struct Talk {
    pub ai: Arc<Ai>,
    pub voices: Arc<Voices>,
    /// choosing a window to look at
    windows: Option<Vec<Window>>,
    /// the answer being read aloud
    speaking: Option<u64>,
    /// words for the box, numbered so the island applies each once
    set_box: Option<(u64, String)>,
    /// the island was hidden while a window is captured
    hid: bool,
    /// the words in the box, and what was on the clipboard as they were typed
    typed: String,
    clip: Option<String>,
    /// today's rates and the day they are for (fetched once a day, on the first currency question)
    rates: Option<(i64, HashMap<String, f64>)>,
    fetching: bool,
    /// the newest translation asked for, and its result once back
    translating: Arc<std::sync::Mutex<String>>,
    /// ends the Translate or Fix in Word question still running (a newer one, or closing the panel)
    translate_stop: Arc<AtomicBool>,
    word_stop: Arc<AtomicBool>,
    translated: Option<(String, Result<String, String>)>,
    /// "Copied" shows until then
    copied: Option<Clock>,
    /// the colour picker's countdown started then
    picking: Option<Clock>,
    /// the window Pip was last shown (Fix in Word reads and changes it)
    look_hwnd: isize,
    word: Option<Word>,
    pub voice: crate::voice::Voice,
}

impl Talk {
    pub fn new(dir: &std::path::Path) -> Talk {
        Talk {
            ai: Arc::new(Ai::new(dir)),
            voices: Arc::new(Voices::new(&dir.join("voices"), || {})),
            windows: None, speaking: None, set_box: None, hid: false, typed: String::new(), clip: None, rates: None, fetching: false,
            translating: Default::default(), translate_stop: Default::default(), word_stop: Default::default(), translated: None, copied: None, picking: None, look_hwnd: 0, word: None, voice: Default::default(),
        }
    }
}

/// What Pip did in the island's words ("Timer: pasta, 10:00").
fn did(d: &Did) -> pebble_island::chat::Did {
    let l = &d.label;
    let name = if l.name.is_empty() { t("i.timer.name", &[]) } else { l.name.clone() };
    let time = l.at.map_or_else(|| pebble_island::chat::clock(l.seconds), |at| crate::day::when(at, pebble_core::time::now_ms()));
    pebble_island::chat::Did {
        id: d.id, text: t(&format!("i.act.{}", l.key), &[("name", &name), ("n", &l.n.to_string()), ("time", &time)]),
        waiting: d.state == State::Waiting, done: d.state == State::Done, undo: d.undo,
        note: if matches!(d.state, State::Waiting | State::Done) { String::new() } else { t(&format!("i.act.state.{}", d.state.key()), &[]) },
    }
}

/// Answers read aloud: no code, no Markdown marks, at most 5000 characters.
pub fn speakable(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find("```") {
        out.push_str(&rest[..i]);
        match rest[i + 3..].find("```") { Some(j) => { out.push_str(" (code) "); rest = &rest[i + 3 + j + 3..]; } None => { rest = ""; } }
    }
    out.push_str(rest);
    out.chars().filter(|c| !"`*_#>|".contains(*c)).take(5000).collect()
}

impl App {
    /// The island's Pip page from the conversation and what the page is doing.
    pub fn push_chat(&mut self) {
        let s = &self.store.settings;
        let st = self.talk.ai.state(&s.chat);
        let chat = Chat {
            name: s.pip.name.clone(),
            provider: pebble_ai::provider(&s.chat.provider).label().to_string(),
            ready: st.ready,
            messages: st.messages.iter().map(|m| Message { id: m.at as u64, user: m.role == Role::User, text: m.text.clone(), look: m.look.as_ref().map(|l| l.title.clone()), acts: m.actions.iter().map(did).collect() }).collect(),
            busy: st.busy,
            error: st.error,
            sign_in: st.sign_in,
            look: st.look.map(|l| (l.title, l.process)),
            windows: self.talk.windows.clone(),
            instant: self.instant(),
            speaking: self.talk.speaking,
            set_box: self.talk.set_box.clone(),
            word: self.talk.word.clone(),
        };
        self.island.set_chat(chat);
    }

    fn put_in_box(&mut self, s: &str) {
        let n = self.talk.set_box.as_ref().map_or(1, |(n, _)| n + 1);
        self.talk.set_box = Some((n, s.to_string()));
    }

    /// The words go to Pip (`/login` opens the sign-in instead).
    pub fn chat_send(&mut self, text: &str) {
        let text = text.trim().to_string();
        if text.is_empty() || self.talk.ai.state(&self.store.settings.chat).busy { return }
        self.put_in_box("");
        if text.eq_ignore_ascii_case("/login") || text.eq_ignore_ascii_case("/log in") { self.chat_do(Do::ChatSignIn); return }
        let (ai, s, name) = (self.talk.ai.clone(), self.store.settings.chat.clone(), self.store.settings.pip.name.clone());
        let _ = std::thread::Builder::new().name("chat".into()).spawn(move || {
            let world = |a: &Act, go: bool| {
                let (tx, rx) = std::sync::mpsc::channel();
                post(Msg::Talk(Ev::Act(a.clone(), go, tx)));
                rx.recv().unwrap_or_else(|_| Err("Pebble is closing".into()))
            };
            let answer = ai.send(&s, &name, &text, &|| post(Msg::Talk(Ev::Changed)), &world);
            post(Msg::Talk(Ev::Changed));
            if let Some(a) = answer { post(Msg::Talk(Ev::Answered(a))); }
        });
        // the box empties and the question shows at once (the worker adds it under its lock first)
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    pub fn chat_do(&mut self, what: Do) {
        match what {
            Do::ChatTyped(text) => self.typed(text),
            Do::ChatEnter(text) => if !self.instant_enter(&text) { self.chat_send(&text) },
            Do::ChatAsk(text) => self.chat_send(&text),
            Do::ChatStop => self.talk.ai.stop(),
            Do::ChatAnswer(id, yes) => self.talk.ai.answer(id, yes),
            Do::ChatUndo(id) => self.pip_undo(id),
            Do::ChatClear => { self.talk.ai.clear(); self.stop_reading(); }
            Do::ChatWindows => {
                let me = std::process::id();
                self.talk.windows = Some(pebble_win::window::list().into_iter().filter(|w| w.pid != me).take(20)
                    .map(|w| Window { hwnd: w.hwnd, title: w.title, process: w.process }).collect());
            }
            Do::ChatLook(0) => { self.talk.windows = None; self.talk.ai.attach(None); }
            Do::ChatLook(hwnd) => {
                self.talk.windows = None;
                let w = pebble_win::window::list().into_iter().find(|w| w.hwnd == hwnd);
                if let Some(w) = w { self.look(w); }
            }
            Do::WordCheck => {
                self.talk.word = Some(Word { busy: true, ..Word::default() });
                self.talk.word_stop.store(true, Ordering::Relaxed);
                let stop = Arc::new(AtomicBool::new(false));
                self.talk.word_stop = stop.clone();
                let (hwnd, ai, s) = (self.talk.look_hwnd, self.talk.ai.clone(), self.store.settings.chat.clone());
                let _ = std::thread::Builder::new().name("word".into()).spawn(move || {
                    // a check that was ended (closed, or checked again) tells nothing: the panel is someone else's now
                    let tell = |e| if !stop.load(Ordering::Relaxed) { post(Msg::Talk(Ev::Word(e))) };
                    match pebble_win::word::read(hwnd) {
                        Err(e) => tell(WordEv::Failed(e)),
                        Ok(d) => {
                            tell(WordEv::Read(d.name));
                            tell(match pebble_ai::word::fixes_for(&ai, &s, &d.text, &stop) { Ok(f) => WordEv::Fixes(f), Err(e) => WordEv::Failed(e.to_string()) });
                        }
                    }
                });
            }
            Do::WordTick(i) => if let Some(f) = self.talk.word.as_mut().and_then(|w| w.fixes.get_mut(i)) { f.on = !f.on },
            Do::WordApply => if let Some(w) = self.talk.word.as_mut().filter(|w| !w.busy) {
                let picked: Vec<(String, String)> = w.fixes.iter().filter(|f| f.on).map(|f| (f.find.clone(), f.replace.clone())).collect();
                if picked.is_empty() { return }
                w.busy = true;
                let (hwnd, doc) = (self.talk.look_hwnd, w.doc.clone());
                let _ = std::thread::Builder::new().name("word".into()).spawn(move || {
                    let e = match pebble_win::word::apply(hwnd, &doc, &picked) { Ok(n) => WordEv::Applied { applied: n, picked: picked.len() }, Err(e) => WordEv::Failed(e) };
                    post(Msg::Talk(Ev::Word(e)));
                });
            },
            Do::WordClose => { self.talk.word_stop.store(true, Ordering::Relaxed); self.talk.word = None }
            Do::ChatDictate => self.dictate(),
            Do::ChatSignIn => {
                // its own sign-in, in a console window you can see (it opens the browser to log in)
                let cmd = if self.store.settings.chat.provider == "codex-cli" { "codex login" } else { "claude auth login" };
                let r = std::process::Command::new("cmd.exe").args(["/c", "start", "Sign in", "cmd.exe", "/k", cmd]).spawn();
                if let Err(e) = r { warn!("chat", "could not start the sign-in: {e}"); }
            }
            Do::ChatSay(id) => {
                if self.talk.speaking == Some(id) { self.stop_reading(); }
                else if let Some(m) = self.talk.ai.state(&self.store.settings.chat).messages.into_iter().find(|m| m.at as u64 == id && m.role == Role::Assistant) { self.say(id, &m.text); }
            }
            _ => {}
        }
        self.push_chat();
    }

    /// Windows voice typing writes where the keyboard is, and a click on the mic leaves it in your other app: Pip's box takes it first.
    fn dictate(&mut self) {
        self.island.chat_focus();
        self.take_keyboard();
        std::thread::sleep(Duration::from_millis(150));
        if let Err(e) = pebble_win::dictate::dictate() { warn!("dictate", "{e}"); return }
        if !self.store.settings.chat.voice_send { return }
        self.talk.voice.start(self.island.chat_words().0, Clock::now());
        unsafe { SetTimer(Some(self.win.hwnd), crate::T_VOICE, 100, None); }
    }

    /// While voice typing is on: what you said goes to Pip (or to its instant answer) once you stop talking.
    pub fn voice_tick(&mut self) {
        if !self.island.open || self.island.page_id != PageId::Chat { self.talk.voice.stop(); }
        let (text, composing) = self.island.chat_words();
        let done = self.talk.voice.quiet(&text, composing, Clock::now()) && !self.talk.ai.state(&self.store.settings.chat).busy;
        if done { self.talk.voice.stop(); }
        if !self.talk.voice.on() { unsafe { let _ = KillTimer(Some(self.win.hwnd), crate::T_VOICE); } }
        if !done { return }
        if !text.trim().is_empty() { self.chat_do(Do::ChatEnter(text)); }
        self.changed();
        // voice typing listens to the box you are in: out for a moment, so it does not go on with what Pip reads aloud
        unsafe { let _ = SetFocus(None); SetTimer(Some(self.win.hwnd), crate::T_VOICE_END, 400, None); }
    }

    pub fn voice_end(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.win.hwnd), crate::T_VOICE_END);
            if GetForegroundWindow() == self.win.hwnd { let _ = SetFocus(Some(self.win.hwnd)); }
        }
    }

    /// You type or edit by hand: you send it yourself.
    pub fn voice_key(&mut self, vk: u16, scan: u8) {
        let down = |k: i32| unsafe { GetKeyState(k) } < 0;
        if self.talk.voice.on() && crate::voice::by_hand(vk, scan, down(0x11) || down(0x5B) || down(0x5C)) { self.talk.voice.stop(); }
    }

    fn stop_reading(&mut self) { self.talk.speaking = None; pebble_win::speech::stop(); }

    /// Shows Pip a window: brought to the front, captured without the island, its text read by Windows OCR.
    pub fn look(&mut self, w: pebble_win::window::Win) {
        let hide = self.island.open;
        if hide { unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(self.win.hwnd, windows::Win32::UI::WindowsAndMessaging::SW_HIDE); } }
        self.talk.hid = hide;
        self.talk.look_hwnd = w.hwnd;
        self.talk.word = None;
        let file = self.talk.ai.folder().join(format!("look-{}.png", pebble_core::time::now_ms()));
        let _ = std::thread::Builder::new().name("look".into()).spawn(move || {
            pebble_win::window::focus(w.hwnd, w.pid);
            std::thread::sleep(std::time::Duration::from_millis(250));
            // shortcut: no shrinking to 1568 px; the providers take big screenshots, only slower
            let look = match pebble_win::capture::window(w.hwnd, &file.to_string_lossy()) {
                Ok(_) => {
                    let text = std::fs::read(&file).ok().and_then(|b| pebble_shell::ocr::ocr_png(&b).ok()).unwrap_or_default();
                    Some(Look { title: w.title, process: w.process, image: file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), text })
                }
                Err(e) => { warn!("look", "could not capture: {e}"); None }
            };
            post(Msg::Talk(Ev::Looked(look)));
        });
    }

    /// The buddy shortcut: the window under the mouse.
    pub fn buddy(&mut self) {
        match pebble_win::window::under_mouse() {
            Some(w) if w.pid != std::process::id() => self.look(w),
            _ => self.toast(&t("m.buddy", &[]), &t("m.buddyHint", &[]), None, None),
        }
    }

    /// Reads an answer aloud in its own language: a natural voice when chosen (downloaded once), else Windows'.
    fn say(&mut self, id: u64, text: &str) {
        self.talk.speaking = Some(id);
        let plain = speakable(text);
        let lang = pebble_quick::speech::speech_language(&plain).to_string();
        let natural = self.store.settings.chat.voice == "natural";
        let voices = self.talk.voices.clone();
        if natural && voices.state() == EngineState::Missing { let v = voices.clone(); let _ = std::thread::Builder::new().name("voices".into()).spawn(move || v.install()); }
        if natural && voices.available() && !voices.has(&lang) { self.toast(&t("m.voiceDownloading", &[]), &t("m.voiceDownloadingBody", &[]), None, Some("extras")); }
        let wav = self.talk.ai.folder().join("say.wav");
        let _ = std::thread::Builder::new().name("say".into()).spawn(move || {
            let natural_ok = natural && voices.available() && match voices.speak(&plain, &lang, &wav) {
                Ok(ok) => ok,
                Err(e) => { warn!("voices", "natural voice: {e}"); false }
            };
            let r = if natural_ok { Ok(()) } else { pebble_win::speech::say(&plain, &lang, &wav.to_string_lossy()) };
            post(Msg::Talk(Ev::Spoken(id, r.map(|_| wav))));
        });
    }

    pub fn talk_msg(&mut self, ev: Ev) {
        match ev {
            Ev::Changed => {}
            Ev::Act(a, go, reply) => return self.pip_act(&a, go, reply),
            Ev::Answered(text) => if self.store.settings.chat.read_aloud {
                let id = self.talk.ai.state(&self.store.settings.chat).messages.last().map_or(0, |m| m.at as u64);
                self.say(id, &text);
            },
            Ev::Looked(look) => {
                if std::mem::take(&mut self.talk.hid) {
                    unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(self.win.hwnd, windows::Win32::UI::WindowsAndMessaging::SW_SHOWNOACTIVATE); }
                }
                match look {
                    Some(l) => { info!("look", "Pip sees a window ({})", l.process); self.talk.ai.attach(Some(l)); self.island.open_page(PageId::Chat); }
                    None => self.toast(&t("m.couldNotLook", &[("name", &self.store.settings.pip.name)]), &t("m.couldNotLookBody", &[]), None, None),
                }
            }
            Ev::Rates(r) => {
                self.talk.fetching = false;
                match r { Ok(r) => self.talk.rates = Some((pebble_core::time::now_ms() / 86_400_000, r)), Err(e) => warn!("rates", "{e}") }
            }
            Ev::Translated(key, r) => if *self.talk.translating.lock().unwrap_or_else(|e| e.into_inner()) == key { self.talk.translated = Some((key, r)); },
            Ev::Word(e) => if let Some(w) = self.talk.word.as_mut() {
                match e {
                    WordEv::Read(doc) => w.doc = doc,
                    WordEv::Fixes(f) => {
                        w.busy = false;
                        // only the six the page shows start ticked: a fix you never saw is never put in
                        w.fixes = f.into_iter().enumerate().map(|(i, f)| WordFix { find: f.find, replace: f.replace, why: f.reason, on: i < 6 }).collect();
                    }
                    WordEv::Applied { applied, picked } => {
                        info!("word", "{applied} of {picked} fixes put in");
                        let missed = picked - applied.min(picked);
                        w.done = Some(t(if missed > 0 { "x.word.doneMissed" } else { "x.word.done" }, &[("n", &applied.to_string()), ("missed", &missed.to_string())]));
                        w.busy = false;
                        w.fixes.clear();
                    }
                    WordEv::Failed(m) => { warn!("word", "{m}"); w.busy = false; w.error = Some(m); }
                }
            },
            Ev::Spoken(id, r) => {
                if self.talk.speaking != Some(id) { return self.push_chat() } // stopped meanwhile
                match r.and_then(|wav| pebble_win::speech::play(&wav.to_string_lossy())) {
                    Ok(()) => {}
                    Err(e) => {
                        warn!("say", "{e}");
                        self.talk.speaking = None;
                        self.toast(&t("m.speechFailed", &[]), &t("m.speechFailedBody", &[]), None, None);
                    }
                }
            }
        }
        self.push_chat();
        self.changed();
    }
}

// ---------- instant answers (Instant.svelte) ----------

const PICK_AFTER: Duration = Duration::from_millis(2100);

fn translate_key(text: &str, to: &str) -> String { format!("{to}|{text}") }

impl App {
    fn quick(&self, q: &str) -> Option<Answer> {
        let s = &self.store.settings;
        let mut c = pebble_quick::Ctx::new(pebble_core::i18n::language(), pebble_core::time::now_ms());
        c.rates = self.talk.rates.as_ref().map(|(_, r)| r.clone());
        c.clip = self.talk.clip.clone();
        c.translate_to = Some(s.quick.translate_to.clone());
        c.tools = s.quick.tools;
        c.copy_to_ai = s.quick.copy_to_ai;
        pebble_quick::answer(q, &c)
    }

    /// The words changed: the clipboard is read, and a currency question or a translation starts its work.
    fn typed(&mut self, text: String) {
        self.talk.typed = text;
        self.talk.copied = None;
        if self.talk.typed.trim().is_empty() { return }
        self.talk.clip = pebble_ui::clipboard::text(self.win.hwnd);
        let today = pebble_core::time::now_ms() / 86_400_000;
        if self.talk.rates.as_ref().is_some_and(|(d, _)| *d != today) { self.talk.rates = None; }
        match self.quick(&self.talk.typed.clone()) {
            Some(Answer::Rates) if !self.talk.fetching => {
                self.talk.fetching = true;
                let _ = std::thread::Builder::new().name("rates".into()).spawn(|| post(Msg::Talk(Ev::Rates(pebble_quick::fetch_rates()))));
            }
            Some(Answer::Translate { text, to }) => {
                // one that was refused is not asked again by itself: Enter does that
                if self.talk.translated.as_ref().is_some_and(|(k, _)| *k == translate_key(&text, &to)) { return }
                self.translate(text, to);
            }
            _ => {}
        }
    }

    fn translate(&mut self, text: String, to: String) {
        let key = translate_key(&text, &to);
        *self.talk.translating.lock().unwrap_or_else(|e| e.into_inner()) = key.clone();
        self.talk.translate_stop.store(true, Ordering::Relaxed);
        let stop = Arc::new(AtomicBool::new(false));
        self.talk.translate_stop = stop.clone();
        let (ai, s, latest) = (self.talk.ai.clone(), self.store.settings.chat.clone(), self.talk.translating.clone());
        let lang = pebble_quick::LANG_NAMES.iter().find(|(c, _)| *c == to).map_or(to.as_str(), |(_, n)| n).to_string();
        let _ = std::thread::Builder::new().name("translate".into()).spawn(move || {
            // once you stop typing for a moment; only the newest is asked
            std::thread::sleep(Duration::from_millis(500));
            if *latest.lock().unwrap_or_else(|e| e.into_inner()) != key { return }
            let back = if key.starts_with("en|") { "" } else { " (into English when it is that language already)" };
            let system = format!("Translate the user's text into {lang}{back}. Reply with the translation only: no quotes, notes or explanations.");
            let r = ai.complete(&s, &system, &text, &stop).map(|t| t.trim().to_string()).map_err(|e| e.to_string());
            post(Msg::Talk(Ev::Translated(key, r)));
        });
    }

    /// What shows above the box for the words typed.
    pub fn instant(&self) -> Option<Instant> {
        let q = &self.talk.typed;
        if q.trim().is_empty() { return None }
        let (name, provider) = (&self.store.settings.pip.name, pebble_ai::provider(&self.store.settings.chat.provider).label());
        let copied = self.talk.copied.is_some_and(|c| c > Clock::now());
        let answer = |text: String, sub: String, swatch| Some(Instant::Answer { text, sub, swatch, copied });
        let clip_n = self.talk.clip.as_deref().map_or(0, |c| c.chars().count()).to_string();
        match self.quick(q)? {
            Answer::Text { text, sub, .. } => answer(text, sub, None),
            Answer::Color { text, sub, color } => answer(text, sub, pebble_core::theme::Color::parse(&color)),
            Answer::Translate { text, to } => match &self.talk.translated {
                Some((k, Ok(t))) if *k == translate_key(&text, &to) => answer(t.clone(), t_("i.quick.into", &[("lang", &to.to_uppercase())]), None),
                Some((k, Err(e))) if *k == translate_key(&text, &to) => Some(Instant::Note(e.clone())),
                _ => Some(Instant::Note(t_("i.quick.translating", &[]))),
            },
            Answer::Rates => Some(Instant::Note(t_("i.quick.rates", &[]))),
            Answer::Hash { algo, text } => answer(pebble_quick::digest(algo, &text), algo.name().to_string(), None),
            Answer::Pick => Some(Instant::Pick(self.talk.picking.map(|at| (3 - (at.elapsed().as_millis() / 700) as i64).clamp(1, 3) as u8))),
            Answer::Clip => Some(Instant::Note(t_("i.quick.clip", &[]))),
            Answer::Ai { how: How::Ask, .. } => None,
            Answer::Ai { how, .. } => Some(Instant::Note(t_(if how == How::Explain { "i.quick.explain" } else { "i.quick.summarize" }, &[("pip", name), ("provider", provider), ("n", &clip_n)]))),
            Answer::Timer { seconds, name } => {
                let name = if name.is_empty() { t_("i.timer.name", &[]) } else { name };
                Some(Instant::Note(t_("i.quick.timer", &[("name", &name), ("time", &pebble_island::chat::clock(seconds as i64))])))
            }
            Answer::Timers => {
                let now = pebble_core::time::now_ms();
                Some(Instant::Timers(self.today.timers.running().iter().map(|x| (crate::day::id64(&x.id), x.name.clone(), (x.ends_at - now) / 1000)).collect()))
            }
        }
    }

    /// Enter on the box: true when the instant answer took it (else the words go to Pip).
    fn instant_enter(&mut self, q: &str) -> bool {
        self.talk.typed = q.to_string();
        let Some(a) = self.quick(q) else { return false };
        let copy = |app: &mut App, text: &str| {
            if let Err(e) = pebble_shell::clipwatch::copy_text(text) { warn!("quick", "not copied: {e}"); return }
            app.talk.copied = Some(Clock::now() + Duration::from_millis(1400));
        };
        match a {
            Answer::Pick => if self.talk.picking.is_none() { self.talk.picking = Some(Clock::now()); },
            Answer::Timer { seconds, name } => {
                self.today.timers.start(seconds as i64, &name, pebble_core::time::now_ms());
                self.put_in_box("timers");
            }
            Answer::Ai { how: How::Ask, text } => self.chat_send(&text),
            Answer::Ai { how, .. } => {
                let clip: String = self.talk.clip.clone().unwrap_or_default().chars().take(6000).collect();
                let lead = t_(if how == How::Explain { "i.quick.explainMsg" } else { "i.quick.summarizeMsg" }, &[]);
                self.chat_send(&format!("{lead}\n\n{clip}"));
            }
            Answer::Text { text, .. } | Answer::Color { text, .. } => copy(self, &text),
            Answer::Hash { algo, text } => copy(self, &pebble_quick::digest(algo, &text)),
            Answer::Translate { text, to } => match &self.talk.translated {
                Some((k, Ok(t))) if *k == translate_key(&text, &to) => { let t = t.clone(); copy(self, &t) }
                Some((k, Err(_))) if *k == translate_key(&text, &to) => { self.talk.translated = None; self.translate(text, to) }
                _ => {}
            },
            Answer::Rates | Answer::Timers => {}
            Answer::Clip => return false,
        }
        true
    }

    /// Each second on Pip's page: the colour picker's countdown, the timers' time left, "Copied" going away.
    pub fn talk_tick(&mut self) {
        if self.island.page_id != PageId::Chat || !self.island.open { return }
        if let Some(at) = self.talk.picking && at.elapsed() >= PICK_AFTER {
            self.talk.picking = None;
            match pebble_win::pick::pick() {
                Ok((r, g, b)) => self.put_in_box(&format!("#{r:02x}{g:02x}{b:02x}")),
                Err(e) => warn!("quick", "pick: {e}"),
            }
        }
        if !self.talk.typed.is_empty() { self.push_chat(); }
    }
}

fn t_(key: &str, vars: &[(&str, &str)]) -> String { t(key, vars) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_aloud_without_code_or_marks() {
        assert_eq!(speakable("**Use** `x`:\n```\nlet x = 1;\n```\n# Done"), "Use x:\n (code) \n Done");
    }
}
