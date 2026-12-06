// The Settings window (pebble-settings) inside the app: what it shows (`View`, rebuilt after every change) and what its
// controls do (`Act`). Slow answers (the model list, Find values, a city) come back from threads as Msg::Prefs.
use crate::agents::{Msg, post};
use crate::App;
use pebble_core::warn;
use pebble_settings::{Act, Agent, Kind, Models, Pick, Tab, View, Window};
use serde_json::{Value, json};
use std::path::PathBuf;

/// The open window and what it shows besides the settings themselves.
#[derive(Default)]
pub struct Prefs {
    pub win: Option<Window>,
    pub error: Option<String>,
    pub models: Option<Models>,
    pub pick: Option<Pick>,
    /// shortcut setting names another app holds
    pub taken: Vec<String>,
    /// the port the hub listens on (a new `server.port` waits for a restart)
    pub port: i64,
    pub welcome: Option<Window>,
    pub gallery: Option<Window>,
    /// the island as last seen (open, tucked): the welcome tour's demo ticks what you did
    pub island: (bool, bool),
    pub diag: Option<Vec<(String, Option<bool>, String)>>,
    pub diag_running: bool,
    /// Report a problem: Pip's free AI is writing the title
    pub reporting: bool,
}

/// What a thread found.
pub enum Ev {
    Models(String, Result<Vec<(String, String)>, String>),
    Found(String, String, Result<Vec<pebble_connectors::Found>, String>),
    City(Option<(String, f64, f64)>, String),
    Diag(Vec<(String, Option<bool>, String)>),
    /// Report a problem: the GitHub link, with the AI's title and spelling when it answered
    Report(String),
}

pub(crate) fn documents() -> PathBuf {
    // shortcut: %USERPROFILE%\Documents; a folder moved elsewhere (OneDrive) needs SHGetKnownFolderPath
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default().join("Documents")
}

fn shell_id(s: pebble_agents::terminals::Shell) -> &'static str {
    match s { pebble_agents::terminals::Shell::Powershell => "powershell", pebble_agents::terminals::Shell::Pwsh => "pwsh", pebble_agents::terminals::Shell::Bash => "bash" }
}

impl App {
    fn data_dir(&self) -> PathBuf { self.store.file.parent().map(PathBuf::from).unwrap_or_default() }

    pub(crate) fn settings_view(&self) -> View {
        let s = &self.store.settings;
        let install = self.agents.install();
        let on = [s.agents.claude.enabled, s.agents.codex.enabled, s.agents.gemini.enabled, s.agents.cursor.enabled, s.agents.opencode.enabled, s.agents.aider.enabled, s.agents.dsh.enabled];
        let agents = pebble_agents::adapters(&install).into_iter().zip(on).map(|(a, enabled)| {
            let available = (a.available)();
            let connected = if a.id == pebble_agents::Id::Dsh { enabled && available } else { (a.installed)() };
            Agent { id: format!("{:?}", a.id).to_lowercase(), name: a.name.into(), connected, available }
        }).collect();
        let docs = documents();
        let terminals = pebble_agents::terminals::shells(&docs).into_iter()
            .map(|sh| (shell_id(sh).to_string(), pebble_agents::terminals::installed(&pebble_agents::terminals::profile_file(sh, &docs)))).collect();
        let chip_widgets = self.connectors.widgets().into_iter().filter(|w| w.kind == pebble_connectors::Kind::Chip)
            .map(|w| (format!("widget:{}/{}", w.connector, w.id), if w.title.is_empty() { format!("{} ({})", w.connector, w.id) } else { w.title.clone() })).collect();
        let chat_keys = pebble_ai::PROVIDERS.iter().filter(|p| p.key).map(|p| (p.id.to_string(), self.talk.ai.has_key(p.id))).collect();
        let voice_engine = match self.talk.voices.state() {
            pebble_ai::voices::EngineState::Missing => "missing".to_string(),
            pebble_ai::voices::EngineState::Downloading => "downloading".into(),
            pebble_ai::voices::EngineState::Ready => "ready".into(),
            pebble_ai::voices::EngineState::Failed => format!("failed: {}", self.talk.voices.failed()),
        };
        let p = crate::pip::progress(&self.data_dir());
        let dir = self.data_dir();
        View {
            settings: s.clone(),
            theme: self.store.theme.clone(),
            themes: self.store.themes().into_iter().map(|(id, t)| (id, t.name)).collect(),
            version: format!("{} (beta)", crate::VERSION),
            error: self.prefs.error.clone(),
            agents,
            terminals,
            connectors: self.connectors.views(),
            chip_widgets,
            chat_keys,
            chat_models: self.prefs.models.clone(),
            voice_engine,
            pick: self.prefs.pick.clone(),
            displays: crate::screens::choices(),
            chat_ext: (crate::chatapps::extension_folder().display().to_string(), crate::chatapps::PORT),
            scenes: crate::scenes::SCENES.iter().map(|(id, label)| (id.to_string(), label.to_string())).collect(),
            scene: self.scene.clone(),
            update: crate::updates::view(),
            diag: self.prefs.diag.clone(),
            diag_running: self.prefs.diag_running,
            reporting: self.prefs.reporting,
            shortcuts_taken: self.prefs.taken.clone(),
            pip: pebble_settings::PipView { done: p.done, wearable: p.wearable.iter().map(|s| s.to_string()).collect(), custom: p.custom },
            pebble_found: pebble_core::import::pebble_dir().is_dir(),
            imported: pebble_core::import::imported(&dir),
            port_now: self.prefs.port,
        }
    }

    /// Opens Settings (or brings it to the front) on a section.
    pub(crate) fn settings_open(&mut self, tab: Option<Tab>) {
        if let Some(w) = self.prefs.win.as_ref().filter(|w| w.alive()) { return w.show(tab) }
        match Window::open(self.settings_view(), tab.unwrap_or_default(), |a| post(Msg::Prefs(Ev::from_act(a)))) {
            Ok(w) => self.prefs.win = Some(w),
            Err(e) => warn!("settings", "could not open: {e}"),
        }
    }

    /// After any change: the window shows what is saved now.
    pub(crate) fn settings_push(&mut self) {
        let p = &mut self.prefs;
        for w in [&mut p.win, &mut p.welcome, &mut p.gallery] { if w.as_ref().is_some_and(|w| !w.alive()) { *w = None; } }
        if p.win.is_none() && p.welcome.is_none() && p.gallery.is_none() { return }
        let v = self.settings_view();
        for w in [&self.prefs.win, &self.prefs.welcome, &self.prefs.gallery].into_iter().flatten() { w.set_view(v.clone()); }
    }

    /// The island opened, closed, tucked away or came back: the welcome tour's demo ticks it.
    pub(crate) fn tour_watch(&mut self) {
        let now = (self.island.open, self.island.tucked);
        let was = std::mem::replace(&mut self.prefs.island, now);
        let Some(w) = self.prefs.welcome.as_ref() else { return };
        let did = match (was, now) {
            ((false, false), (true, false)) => "open",
            ((true, false), (false, false)) => "close",
            ((_, false), (_, true)) => "tuck",
            ((_, true), (_, false)) => "back",
            _ => return,
        };
        w.island_did(did);
    }

    pub(crate) fn save(&mut self, patch: &Value) {
        let before = self.store.settings.clone();
        match self.store.update(patch) {
            Ok(()) => {
                self.prefs.error = None;
                let s = &self.store.settings;
                if s.general.start_with_windows != before.general.start_with_windows && let Err(e) = pebble_win::startup::set(s.general.start_with_windows) {
                    self.prefs.error = Some(e);
                }
                if s.general.icon != before.general.icon { crate::tray::set_icon(self.win.hwnd, &s.general.icon); }
                if s.chat.provider != before.chat.provider { self.prefs.models = None; }
                self.reload();
            }
            Err(e) => self.prefs.error = Some(e),
        }
    }

    pub(crate) fn settings_msg(&mut self, ev: PrefsMsg) {
        match ev {
            PrefsMsg::Act(a) => self.settings_act(a),
            PrefsMsg::Ev(Ev::Models(provider, r)) => {
                self.prefs.models = Some(match r {
                    Ok(list) => Models { provider, loading: false, error: None, list },
                    Err(e) => Models { provider, loading: false, error: Some(e), list: vec![] },
                });
            }
            PrefsMsg::Ev(Ev::Found(id, key, r)) => {
                if self.prefs.pick.as_ref().is_some_and(|p| p.id == id && p.key == key) {
                    self.prefs.pick = Some(match r { Ok(items) => Pick { id, key, loading: false, error: None, items }, Err(e) => Pick { id, key, loading: false, error: Some(e), items: vec![] } });
                }
            }
            PrefsMsg::Ev(Ev::City(found, asked)) => match found {
                Some((city, lat, lng)) => self.save(&json!({ "prayer": { "city": city, "lat": lat, "lng": lng } })),
                None => self.prefs.error = Some(format!("\"{asked}\" was not found. Try the city's name in English.")),
            },
            PrefsMsg::Ev(Ev::Diag(lines)) => { self.prefs.diag = Some(lines); self.prefs.diag_running = false; }
            PrefsMsg::Ev(Ev::Report(link)) => { self.prefs.reporting = false; open_url(&link); }
        }
        self.settings_push();
    }

    fn settings_act(&mut self, a: Act) {
        let dir = self.data_dir();
        match a {
            Act::Set(patch) => self.save(&patch),
            Act::ThemeEdit(tokens) => {
                // your own colours: the theme in use, as "custom", with this change
                let mut theme = serde_json::to_value(&self.store.theme).unwrap_or_default();
                theme["name"] = json!("Custom");
                if let (Some(t), Some(new)) = (theme["tokens"].as_object_mut(), tokens.as_object()) { for (k, v) in new { t.insert(k.clone(), v.clone()); } }
                match pebble_core::store::write_json_atomic(&self.store.themes_dir.join("custom.json"), &theme) {
                    Ok(()) => self.save(&json!({ "theme": "custom" })),
                    Err(e) => self.prefs.error = Some(e.to_string()),
                }
            }
            Act::Agent(id) => {
                let on = serde_json::to_value(&self.store.settings.agents).ok().and_then(|v| v[&id]["enabled"].as_bool()).unwrap_or(false);
                self.save(&json!({ "agents": { id: { "enabled": !on } } }));
            }
            Act::Terminal(id) => {
                let docs = documents();
                if let Some(sh) = pebble_agents::terminals::shells(&docs).into_iter().find(|s| shell_id(*s) == id) {
                    let file = pebble_agents::terminals::profile_file(sh, &docs);
                    let exe = std::env::current_exe().unwrap_or_default();
                    let min = self.store.settings.terminals.min_seconds.clamp(1, 3600) as u32;
                    let r = if pebble_agents::terminals::installed(&file) { pebble_agents::terminals::remove(&file) } else { pebble_agents::terminals::install(sh, &exe, min, &file) };
                    self.prefs.error = r.err();
                }
            }
            Act::Connector(id) => {
                let on = self.connectors.views().iter().any(|v| v.id == id && v.enabled);
                self.connectors.set_enabled(&id, !on);
            }
            Act::ConnectorSet(id, key, value) => {
                self.prefs.error = self.connectors.set_field(&id, &key, value).err();
                if self.prefs.pick.as_ref().is_some_and(|p| p.id == id && p.key == key) { self.prefs.pick = None; }
            }
            Act::ConnectorPick(id, key) => {
                // the address is in the field the picked one names
                let url = self.connectors.views().into_iter().find(|v| v.id == id)
                    .and_then(|v| { let from = v.fields.iter().find(|f| f.key == key)?.pick.clone()?; v.fields.into_iter().find(|f| f.key == from) })
                    .and_then(|f| f.value.as_str().map(String::from)).unwrap_or_default();
                if url.trim().is_empty() {
                    self.prefs.pick = Some(Pick { id, key, loading: false, error: Some("Fill in its address first.".into()), items: vec![] });
                } else {
                    self.prefs.pick = Some(Pick { id: id.clone(), key: key.clone(), loading: true, error: None, items: vec![] });
                    let _ = std::thread::Builder::new().name("find-values".into()).spawn(move || {
                        let r = pebble_connectors::Host::find_values(&url);
                        post(Msg::Prefs(PrefsMsg::Ev(Ev::Found(id, key, r))));
                    });
                }
            }
            Act::ConnectorPickClose => self.prefs.pick = None,
            Act::CopyWebhook(_) => crate::clipboard::set(&self.connectors.webhook_address()),
            Act::CopyChatKey => crate::clipboard::set(&self.chat_key()),
            Act::Scene(s) => self.play_scene(s),
            Act::ChatKey(provider, key) => {
                self.prefs.error = self.talk.ai.set_key(&provider, &key).err();
                if self.store.settings.chat.provider == provider { self.prefs.models = None; }
            }
            Act::ChatModels => {
                let (ai, chat) = (self.talk.ai.clone(), self.store.settings.chat.clone());
                self.prefs.models = Some(Models { provider: chat.provider.clone(), loading: true, error: None, list: vec![] });
                let _ = std::thread::Builder::new().name("models".into()).spawn(move || {
                    let r = ai.models(&chat).map(|l| l.into_iter().map(|m| (m.id, m.name)).collect()).map_err(|e| e.to_string());
                    post(Msg::Prefs(PrefsMsg::Ev(Ev::Models(chat.provider, r))));
                });
            }
            Act::PrayerFind(city) => {
                let lang = self.store.settings.general.language.clone();
                let _ = std::thread::Builder::new().name("city".into()).spawn(move || {
                    let found = pebble_prayer::find_city(&city, &lang);
                    post(Msg::Prefs(PrefsMsg::Ev(Ev::City(found, city))));
                });
            }
            Act::Open(what) => {
                let path = match what {
                    "themes" => self.store.themes_dir.clone(),
                    "outfits" => { let d = dir.join("outfits"); let _ = std::fs::create_dir_all(&d); d }
                    "settings" => self.store.file.clone(),
                    "log" => dir.join("logs").join("pebble.log"),
                    "connectors" => self.connectors.file(),
                    "extension" => crate::chatapps::extension_folder(),
                    _ => dir.clone(),
                };
                if let Err(e) = pebble_shell::open::open(&path) { self.prefs.error = Some(e.to_string()); }
            }
            Act::Welcome => self.welcome_open(),
            Act::WelcomeDone => {
                self.save(&json!({ "general": { "welcomed": true } }));
                if let Some(w) = self.prefs.welcome.take() { w.close(); }
            }
            Act::Gallery => self.gallery_open(),
            Act::ClearHistory => self.agents.clear_history(),
            Act::Import => match pebble_core::import::import(&pebble_core::import::pebble_dir(), &dir) {
                Ok(r) => {
                    pebble_core::info!("import", "from Pebble: {r:?}");
                    self.prefs.error = (!r.skipped.is_empty()).then(|| format!("Imported. Left as they were (Pebble Native had its own): {}", r.skipped.join(", ")));
                    self.reload();
                }
                Err(e) => self.prefs.error = Some(e),
            },
            Act::Restart => self.restart(),
            Act::CheckUpdate => crate::updates::check_now(),
            Act::DiagRun => {
                self.prefs.diag_running = true;
                let inputs = self.diag_inputs();
                let _ = std::thread::Builder::new().name("diagnostics".into()).spawn(move || {
                    let lines = pebble_diag::diag::checks(&inputs).into_iter().map(|l| (l.name, l.ok, l.detail)).collect();
                    post(Msg::Prefs(PrefsMsg::Ev(Ev::Diag(lines))));
                });
            }
            Act::DiagCopy => if let Some(d) = &self.prefs.diag {
                let lines: Vec<_> = d.iter().map(|(n, ok, detail)| pebble_diag::diag::Line { name: n.clone(), ok: *ok, detail: detail.clone() }).collect();
                crate::clipboard::set(&pebble_diag::diag::report_text(&lines));
            },
            Act::Report(kind, text, with_diag, with_log) => {
                use pebble_diag::report::{Kind, hide_home, parse_tidy, recent_log, url, TIDY_PROMPT};
                if self.prefs.reporting { return }
                let kind = match kind.as_str() { "crash" => Kind::Crash, "slow" => Kind::Slow, "other" => Kind::Other, _ => Kind::Broken };
                let diag = with_diag.then(|| self.prefs.diag.as_ref().map(|d| d.iter().map(|(n, ok, detail)| pebble_diag::diag::Line { name: n.clone(), ok: *ok, detail: detail.clone() }).collect::<Vec<_>>()))
                    .flatten().map(|l| pebble_diag::diag::report_text(&l));
                let log = with_log.then(|| recent_log(&dir.join("logs").join("pebble.log"), 60));
                let sandbox = self.talk.ai.folder().to_path_buf();
                self.prefs.reporting = true;
                // Pip's free AI writes the title and fixes the spelling, for at most 20 s; without an answer the report goes as written
                let _ = std::thread::Builder::new().name("report".into()).spawn(move || {
                    let text = hide_home(&text); // the AI never sees the user folder
                    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    let (tx, rx) = std::sync::mpsc::channel();
                    let (ask_text, ask_stop) = (text.clone(), stop.clone());
                    // shortcut: a server that never answers keeps this thread until it closes (the report has gone on without it)
                    let _ = std::thread::Builder::new().name("report-ai".into()).spawn(move || {
                        let mut out = String::new();
                        let messages = [pebble_ai::Message::user(&ask_text)];
                        let r = pebble_ai::providers::ask(&pebble_ai::providers::Ask { provider: "free", model: "openai", key: None, system: TIDY_PROMPT, messages: &messages, sandbox: &sandbox, stop: &ask_stop }, &mut |t| out += t);
                        let _ = tx.send(r.map(|_| out));
                    });
                    let answer = match rx.recv_timeout(std::time::Duration::from_secs(20)) {
                        Ok(Ok(a)) => a,
                        Ok(Err(e)) => { warn!("report", "the free AI: {e}"); String::new() }
                        Err(_) => { stop.store(true, std::sync::atomic::Ordering::Relaxed); warn!("report", "the free AI took too long"); String::new() }
                    };
                    let (title, text) = parse_tidy(&answer, &text);
                    post(Msg::Prefs(PrefsMsg::Ev(Ev::Report(url(kind, title.as_deref(), &text, diag.as_deref(), log.as_deref(), crate::VERSION)))));
                });
            }
            Act::InstallUpdate => unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(self.win.hwnd), windows::Win32::UI::WindowsAndMessaging::WM_COMMAND,
                    windows::Win32::Foundation::WPARAM(crate::tray::UPDATE), windows::Win32::Foundation::LPARAM(0));
            },
            Act::Quit => self.quit(),
        }
    }

    /// A new Pebble Native that waits for this one to end, then this one says goodbye.
    pub(crate) fn restart(&mut self) {
        let exe = std::env::current_exe().unwrap_or_default();
        match std::process::Command::new(exe).args(["--after", &std::process::id().to_string()]).spawn() {
            Ok(_) => self.quit(),
            Err(e) => self.prefs.error = Some(e.to_string()),
        }
    }
}

/// A web page in the default browser (GitHub's problem form).
pub fn open_url(url: &str) {
    let wide: Vec<u16> = url.encode_utf16().chain([0]).collect();
    unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(None, windows::core::w!("open"), windows::core::PCWSTR(wide.as_ptr()), None, None,
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL);
    }
}

impl App {
    /// What Diagnostics checks, as plain data (it runs on a worker thread).
    fn diag_inputs(&self) -> pebble_diag::diag::Inputs {
        let v = self.settings_view();
        pebble_diag::diag::Inputs {
            version: crate::VERSION.to_string(),
            hub_port: self.prefs.port as u16,
            phone_drop: None, // shortcut: the network profile and firewall rule are read when the drop starts (Files page), not here
            agents: v.agents.iter().map(|a| pebble_diag::diag::Agent { name: a.name.clone(), available: a.available, hooks_installed: a.connected, connected: a.connected }).collect(),
            connectors: self.connectors.views().into_iter().filter(|c| c.enabled).map(|c| pebble_diag::diag::Connector {
                name: c.name, enabled: true, running: c.status == pebble_connectors::Status::On, problem: c.error }).collect(),
            chat_provider: self.store.settings.chat.provider.clone(),
            // the free AI and the CLI providers need no key
            chat_key_present: !pebble_ai::provider(&self.store.settings.chat.provider).key || v.chat_keys.iter().any(|(p, on)| *p == self.store.settings.chat.provider && *on),
            extension_heard_secs_ago: self.chat_heard(),
            aumid: crate::agents::app_id().into(),
        }
    }
}

/// From the window (an Act) or a thread (Ev), to the UI thread.
pub enum PrefsMsg { Act(Act), Ev(Ev) }

impl Ev {
    #[allow(clippy::wrong_self_convention)]
    fn from_act(a: Act) -> PrefsMsg { PrefsMsg::Act(a) }
}

impl App {
    /// The welcome tour: on the first start, `--welcome`, and Settings' "Show the welcome tour again".
    pub(crate) fn welcome_open(&mut self) {
        if let Some(w) = self.prefs.welcome.as_ref().filter(|w| w.alive()) { return w.show(None) }
        self.prefs.island = (self.island.open, self.island.tucked);
        match Window::open_as(Kind::Welcome, self.settings_view(), Tab::General, |a| post(Msg::Prefs(Ev::from_act(a)))) {
            Ok(w) => self.prefs.welcome = Some(w),
            Err(e) => warn!("welcome", "could not open: {e}"),
        }
    }
    /// The first start of a new version: What's new opens (not on the very first start: the welcome tour does).
    pub(crate) fn whats_new_after_update(&mut self) {
        let file = self.data_dir().join("last-version.txt");
        let last = std::fs::read_to_string(&file).unwrap_or_default();
        if last.trim() == crate::VERSION { return }
        if let Err(e) = std::fs::write(&file, crate::VERSION) { warn!("settings", "last-version.txt: {e}"); }
        if !last.is_empty() { self.settings_open(Some(Tab::WhatsNew)); }
    }

    /// Every mood and outfit, large.
    pub(crate) fn gallery_open(&mut self) {
        if let Some(w) = self.prefs.gallery.as_ref().filter(|w| w.alive()) { return w.show(None) }
        match Window::open_as(Kind::Gallery, self.settings_view(), Tab::General, |a| post(Msg::Prefs(Ev::from_act(a)))) {
            Ok(w) => self.prefs.gallery = Some(w),
            Err(e) => warn!("gallery", "could not open: {e}"),
        }
    }
}
