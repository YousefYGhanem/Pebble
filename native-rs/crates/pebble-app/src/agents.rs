// The agents, on the app's side (index.ts): the hub and its events, connecting the agents found on this PC, DeepSeek
// Harness's logs, plan usage and its alerts, toasts, history, and what the island asks for (answers, replies typed
// into the terminal, jump to terminal, background sessions). Hub events come from its threads through a channel; a
// posted WM_MSG wakes the UI thread to read it.
use crate::App;
use pebble_core::settings::Settings;
use pebble_core::store::write_json_atomic;
use pebble_core::{info, t, warn};
use pebble_hub::{Event, Hub, Options, WindowInfo};
use pebble_island::island::{Effect, Peek};
use pebble_island::modes::Mode;
use pebble_state::today::{self, Days, UsageWindow, forecast, usage_alerts};
use pebble_state::{Agent, Ask, HistoryItem, Session, Usage, history};
use std::collections::{HashMap, HashSet};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// something came through the channel
pub const WM_MSG: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 6;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// A toast tag (a click on it) that opens Settings -> Advanced, where Diagnostics is, instead of the island.
pub const OPEN_DIAGNOSTICS: &str = "settings:advanced";
/// `claude agents --json` gets this long (Electron has none; a hung one would leave a process behind)
const CLAUDE_AGENTS_LIMIT: Duration = Duration::from_secs(20);

#[allow(clippy::large_enum_variant)] // a few a second, as the hub's own Event
pub enum Msg { Hub(Event), Expand(Option<String>), Poll(Poll), Day(crate::day::Sys), Talk(crate::talk::Ev), Pc(crate::pc::Ev), Connectors, Outfits, Prefs(crate::settings::PrefsMsg), Phone(crate::phone::Ev), ChatApps(pebble_chatapps::Event) }
#[derive(Clone, Copy)]
pub enum Poll { Claude, Codex }

static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();
static WINDOW: AtomicUsize = AtomicUsize::new(0);
static ANSWER_PERMISSIONS: AtomicBool = AtomicBool::new(true);

/// From any thread: hand msg to the UI thread.
pub fn post(m: Msg) {
    if let Some(tx) = TX.get() { let _ = tx.lock().unwrap_or_else(|p| p.into_inner()).send(m); }
    let h = WINDOW.load(Ordering::Relaxed);
    if h != 0 { unsafe { let _ = PostMessageW(Some(HWND(h as *mut _)), WM_MSG, WPARAM(0), LPARAM(0)); } }
}

/// The installed copy and a build from the source tree are two apps to Windows (their own Start-menu shortcut and
/// toasts), so a dev build never repoints the real shortcut.
/// The Store version has its package's (Id in installer/AppxManifest.xml), and no shortcut of ours.
pub fn app_id() -> &'static str {
    static PACKAGED: std::sync::LazyLock<Option<String>> = std::sync::LazyLock::new(|| pebble_core::store::is_store().then(pebble_win::package::family).flatten().map(|f| format!("{f}!PebbleNative")));
    PACKAGED.as_deref().unwrap_or(if crate::installed() { "dev.pebble.native" } else { "dev.pebble.native.dev" })
}

enum Later { AskToast(String), DoneToasts, Background }

/// The link that makes Pebble's VS Code / Cursor extension show the terminal tab whose shell is one of `chain`; None when
/// the session isn't in one of those editors or the extension isn't installed there (the link would only show an error).
fn editor_link(process: Option<&str>, chain: &[u32], home: &std::path::Path) -> Option<String> {
    let name = process?.trim_end_matches(".exe").trim_end_matches(".EXE").to_lowercase();
    let (scheme, dir) = match name.as_str() { "code" => ("vscode", ".vscode"), "code - insiders" => ("vscode-insiders", ".vscode-insiders"), "cursor" => ("cursor", ".cursor"), _ => return None };
    if chain.is_empty() { return None }
    let installed = std::fs::read_dir(home.join(dir).join("extensions")).ok()?.flatten().any(|e| e.file_name().to_string_lossy().to_lowercase().starts_with("pebble.pebble-"));
    let pids: Vec<String> = chain.iter().map(u32::to_string).collect();
    installed.then(|| format!("{scheme}://pebble.pebble/focus?pids={}", pids.join(",")))
}

pub struct Agents {
    pub hub: Option<Hub>,
    pub history: Vec<HistoryItem>,
    history_file: PathBuf,
    /// what your agents did today and yesterday (today.json)
    pub days: Days,
    days_file: PathBuf,
    rx: Receiver<Msg>,
    install: pebble_agents::Install,
    dsh: Option<pebble_agents::dsh::Follower>,
    alerted: HashMap<String, u32>,
    /// limits at 90% or more: you hear when they start over
    resets: Vec<(Agent, UsageWindow, i64)>,
    /// an agent works (not a script or a web chat); and the PC is held awake for it
    working: bool,
    awake: bool,
    checked_bg: HashSet<String>,
    later: Vec<(Instant, Later)>,
    done_batch: Vec<Session>,
    codex_last: String,
    /// hub sessions working, waiting for you; and the tray tooltip as shown
    counts: (usize, usize),
    tip: String,
}

impl Agents {
    pub fn start(dir: &Path, settings: &Settings, hwnd: HWND) -> Agents {
        let (tx, rx) = mpsc::channel();
        let _ = TX.set(Mutex::new(tx));
        WINDOW.store(hwnd.0 as usize, Ordering::Relaxed);
        let token = pebble_hub::load_token(dir);
        let port = u16::try_from(settings.server.port).unwrap_or(pebble_core::settings::DEFAULT_PORT);
        let options = Options { answer_permissions: Box::new(|| ANSWER_PERMISSIONS.load(Ordering::Relaxed)) };
        let hub = match Hub::start(port, token.clone(), options, |e| post(Msg::Hub(e))) {
            Ok(h) => Some(h),
            Err(e) => { warn!("hub", "could not listen on {port}: {e} (agents can't reach Pebble Native)"); None }
        };
        let history_file = dir.join("history.json");
        let history = std::fs::read_to_string(&history_file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let days_file = dir.join("today.json");
        let days = std::fs::read_to_string(&days_file).ok().and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| { let now = pebble_core::time::now_ms(); Days::new(now, pebble_core::time::utc_offset_minutes(now)) });
        let app_id = app_id();
        let name = if crate::installed() { "Pebble Native" } else { "Pebble Native (dev)" };
        let link_exe = std::env::current_exe().unwrap_or_default();
        if !pebble_core::store::is_store() { let _ = std::thread::Builder::new().name("toasts".into()).spawn(move || {
            if let Err(e) = pebble_win::toast::register(app_id, name, &link_exe) { warn!("toasts", "no Start-menu shortcut: {e}"); }
        }); }
        // plan usage: Codex's every 30 s, Claude's every 5 minutes (the first after 5 s)
        let _ = std::thread::Builder::new().name("usage".into()).spawn(|| {
            std::thread::sleep(Duration::from_secs(5));
            let mut i = 0u64;
            loop {
                if i.is_multiple_of(10) { post(Msg::Poll(Poll::Claude)); }
                post(Msg::Poll(Poll::Codex));
                std::thread::sleep(Duration::from_secs(30));
                i += 1;
            }
        });
        let mut a = Agents {
            hub, history, history_file, days, days_file, rx, install: pebble_agents::Install { port, token, exe: crate::msstore::hook_exe() }, dsh: None,
            alerted: HashMap::new(), resets: vec![], working: false, awake: false, checked_bg: HashSet::new(), later: vec![], done_batch: vec![], codex_last: String::new(), counts: (0, 0), tip: crate::tray::tip(0, 0, false),
        };
        a.apply(settings);
        a
    }

    /// Settings changed (or start-up): connect the agents switched on and found here, let go of the others.
    pub fn apply(&mut self, s: &Settings) {
        ANSWER_PERMISSIONS.store(s.agents.claude.answer_permissions, Ordering::Relaxed);
        let ag = &s.agents;
        let on = [ag.claude.enabled, ag.codex.enabled, ag.gemini.enabled, ag.cursor.enabled, ag.opencode.enabled, ag.aider.enabled];
        let install = self.install.clone();
        if self.hub.is_some() {
            let _ = std::thread::Builder::new().name("connect".into()).spawn(move || {
                // one at a time: two at once would both rewrite the same agent config files
                static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
                let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
                for (a, want) in pebble_agents::adapters(&install).into_iter().zip(on) {
                    let want = want && (a.available)();
                    let has = (a.installed)();
                    let r = if want && !has { Some((a.install)()) } else if !want && has { Some((a.remove)()) } else { None };
                    match r {
                        Some(Ok(())) => info!("agents", "{}: {}", a.name, if want { "connected" } else { "disconnected" }),
                        Some(Err(e)) => warn!("agents", "{}: {e}", a.name),
                        None => {}
                    }
                }
            });
        }
        let dsh = ag.dsh.enabled && pebble_agents::dsh::available() && self.hub.is_some();
        if dsh && self.dsh.is_none() {
            let (h1, h2) = (self.hub.clone().unwrap(), self.hub.clone().unwrap());
            self.dsh = Some(pebble_agents::dsh::follow(move |e| h1.ingest(&e, Agent::Dsh), move |u| h2.set_usage(Agent::Dsh, u)));
        } else if !dsh && let Some(f) = self.dsh.take() { f.stop(); }
    }

    pub fn install(&self) -> pebble_agents::Install { self.install.clone() }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.save_history();
    }

    pub fn close(&mut self) {
        if let Some(f) = self.dsh.take() { f.stop(); }
        if let Some(h) = &self.hub { h.close(); }
    }

    /// today.json gets the change (only when there is one).
    fn set_days(&mut self, d: Days) {
        if d == self.days { return }
        self.days = d;
        if let Ok(v) = serde_json::to_value(&self.days) && let Err(e) = write_json_atomic(&self.days_file, &v) { warn!("today", "not saved: {e}"); }
    }

    fn save_history(&self) {
        if let Ok(v) = serde_json::to_value(&self.history) && let Err(e) = write_json_atomic(&self.history_file, &v) { warn!("history", "not saved: {e}"); }
    }
}

pub(crate) fn agent_name(s: &Session) -> String {
    let base = if s.agent == Agent::Cli { s.project.clone() } else { s.agent.name().to_string() };
    match &s.provider { Some(p) => format!("{base} ({p})"), None => base }
}

/// What cmd prints on stdout; after `limit` the command and everything it started are killed (taskkill /T: cmd.exe is
/// only the shell around `claude`).
fn output_within(mut cmd: std::process::Command, limit: Duration) -> Result<String, String> {
    use std::io::Read;
    use std::process::Stdio;
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    let mut out = child.stdout.take().ok_or("no output pipe")?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || { let mut b = Vec::new(); let _ = out.read_to_end(&mut b); let _ = tx.send(b); });
    match rx.recv_timeout(limit) {
        Ok(b) => { let _ = child.wait(); Ok(String::from_utf8_lossy(&b).into_owned()) }
        Err(_) => {
            let _ = std::process::Command::new("taskkill").args(["/PID", &child.id().to_string(), "/T", "/F"]).creation_flags(CREATE_NO_WINDOW).output();
            let _ = child.kill();
            let _ = child.wait();
            Err(format!("took longer than {} s, stopped", limit.as_secs()))
        }
    }
}

fn one_line(text: &str) -> String { text.split_whitespace().collect::<Vec<_>>().join(" ") }

/// A background session, opened in a new terminal: `claude attach` takes the job id (the id's first 8 characters);
/// cmd /k keeps the window (an error stays readable).
fn attach(id: &str) {
    if !(8..=64).contains(&id.len()) || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') { return }
    let r = std::process::Command::new("cmd.exe").raw_arg(format!("/c start \"Claude\" cmd /k claude attach {}", &id[..8])).creation_flags(CREATE_NO_WINDOW).spawn();
    if let Err(e) = r { warn!("agents", "claude attach: {e}"); }
}

fn window_key(w: UsageWindow) -> &'static str { match w { UsageWindow::FiveHour => "fiveHour", UsageWindow::SevenDay => "sevenDay", UsageWindow::Spend => "spend" } }

/// A limit at 90% or more goes on the list of what to say when it starts over; each window once.
fn wait_for_reset(list: &mut Vec<(Agent, UsageWindow, i64)>, agent: Agent, u: &Usage, now: i64) {
    let limits = [(UsageWindow::FiveHour, u.five_hour.map(|w| (w.used, w.resets_at))), (UsageWindow::SevenDay, u.seven_day.map(|w| (w.used, w.resets_at))), (UsageWindow::Spend, u.spend.map(|w| (w.used, w.resets_at)))];
    for (window, l) in limits {
        let Some((used, at)) = l else { continue };
        if used < 90.0 || at <= now { continue }
        list.retain(|(a, w, _)| (*a, *w) != (agent, window));
        list.push((agent, window, at));
    }
}

impl App {
    /// The island looks at you: not tucked away.
    fn island_seen(&self) -> bool { self.island.mode() != Mode::Tucked }

    pub fn push_state(&mut self) {
        let Some(h) = &self.agents.hub else { return };
        let mut sessions = h.sessions();
        self.agents.working = sessions.iter().any(|s| s.status == pebble_state::Status::Running && !matches!(s.agent, Agent::Cli | Agent::Web));
        if self.scene.is_some() { return }
        self.agents.counts = (sessions.iter().filter(|s| s.status == pebble_state::Status::Running).count(), sessions.iter().filter(|s| s.ask.is_some()).count());
        sessions.extend(self.chat.sessions());
        self.island.set_state(sessions, h.usage(), self.agents.history.clone(), pebble_core::time::now_ms());
    }

    /// Settings → Notifications: while an agent works on a plugged-in PC, it doesn't fall asleep (looked at every 400 ms).
    pub fn apply_awake(&mut self) {
        let want = self.store.settings.features.keep_awake && self.agents.working && pebble_win::peeks::power().0 != Some(false);
        if want == self.agents.awake { return }
        self.agents.awake = want;
        pebble_win::power::keep_awake(want);
        info!("agents", "{}", if want { "the PC stays awake: an agent works" } else { "the PC may sleep again" });
    }

    /// Explorer restarted: the tray icon again, as it was.
    pub fn tray_again(&mut self) { crate::tray::add(self.win.hwnd, &self.store.settings.general.icon, &self.agents.tip) }

    /// The tray's tooltip follows the sessions and the tuck (NIM_MODIFY only when the words change).
    pub fn tray_tip(&mut self) {
        let tip = crate::tray::tip(self.agents.counts.0, self.agents.counts.1, self.island.tucked);
        if tip != self.agents.tip { crate::tray::set_tip(self.win.hwnd, &tip); self.agents.tip = tip; }
    }

    /// A Windows notification; a click opens the island on that session. kind: which Settings → Notifications switch.
    pub fn toast(&self, title: &str, body: &str, session: Option<&str>, kind: Option<&str>) {
        let f = &self.store.settings.features;
        let allowed = match kind { Some("asks") => f.notify.asks, Some("done") => f.notify.done, Some("extras") => f.notify.extras, _ => true };
        if !f.toasts || !allowed { return }
        let body: String = body.chars().take(200).collect();
        let r = pebble_win::toast::show(app_id(), title, &body, session.unwrap_or(""), |tag| post(Msg::Expand((!tag.is_empty()).then_some(tag))));
        if let Err(e) = r { warn!("toasts", "not shown: {e}"); }
    }

    fn later(&mut self, after: Duration, what: Later) {
        self.agents.later.push((Instant::now() + after, what));
        unsafe { windows::Win32::UI::WindowsAndMessaging::SetTimer(Some(self.win.hwnd), crate::T_LATER, 500, None); }
    }

    /// T_LATER: what waited is due.
    pub fn run_later(&mut self) {
        let now = Instant::now();
        let (due, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.agents.later).into_iter().partition(|(at, _)| *at <= now);
        self.agents.later = rest;
        if self.agents.later.is_empty() { unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(Some(self.win.hwnd), crate::T_LATER); } }
        for (_, what) in due {
            match what {
                Later::AskToast(id) => self.ask_toast(&id),
                Later::DoneToasts => self.done_toasts(),
                Later::Background => self.check_background(),
            }
        }
    }

    fn ask_toast(&self, id: &str) {
        let Some(s) = self.agents.hub.as_ref().and_then(|h| h.session(id)) else { return };
        let Some(ask) = &s.ask else { return };
        let body = if matches!(ask, Ask::Plan { .. }) { t("m.planReady", &[]) } else { pebble_island::words::detail_text(&s.detail) };
        self.toast(&t("m.needsYou", &[("agent", &agent_name(&s)), ("project", &s.project)]), &body, Some(id), Some("asks"));
    }

    fn done_toasts(&mut self) {
        let b = std::mem::take(&mut self.agents.done_batch);
        match b.as_slice() {
            [] => {}
            [s] => {
                let body = s.message.as_deref().and_then(|m| m.lines().next()).filter(|l| !l.is_empty()).map_or_else(|| pebble_island::words::detail_text(&s.detail), String::from);
                self.toast(&t("m.isDone", &[("agent", &agent_name(s)), ("project", &s.project)]), &body, Some(&s.id), Some("done"));
            }
            many => {
                let body = many.iter().map(|x| format!("{} · {}", agent_name(x), x.project)).collect::<Vec<_>>().join("\n");
                self.toast(&t("m.manyDone", &[("n", &many.len().to_string())]), &body, Some(&many[0].id), Some("done"));
            }
        }
    }

    /// WM_MSG: everything the channel holds.
    pub fn drain(&mut self) {
        while let Ok(m) = self.agents.rx.try_recv() { self.on_msg(m); }
        self.changed();
    }

    fn on_msg(&mut self, m: Msg) {
        let hub = self.agents.hub.clone();
        match m {
            Msg::Hub(Event::Change) => { self.push_state(); self.background_soon(); }
            Msg::Hub(Event::Question(id)) => {
                self.push_state();
                if self.island_seen() { self.later(Duration::from_secs(20), Later::AskToast(id)); } else { self.ask_toast(&id); }
            }
            Msg::Hub(Event::Finished(s)) => {
                self.agents.history = history::add(&self.agents.history, &s, pebble_core::time::now_ms());
                self.agents.save_history();
                self.push_state();
                self.pip_finished(&s);
                if s.agent != Agent::Cli && s.prompt.is_some() {
                    let now = pebble_core::time::now_ms();
                    let seconds = s.started_at.map_or(0, |at| ((now - at).max(0) / 1000) as u32);
                    let d = today::add_task(&self.agents.days, now, pebble_core::time::utc_offset_minutes(now), today::Task { agent: s.agent, seconds, files: s.files.len() as u32 });
                    self.agents.set_days(d);
                    self.push_day();
                }
                if !self.island_seen() {
                    if self.agents.done_batch.is_empty() { self.later(Duration::from_secs(3), Later::DoneToasts); }
                    self.agents.done_batch.push(s);
                }
            }
            Msg::Hub(Event::Notify { id, title, body }) => self.toast(&title, &body, Some(&id), Some("done")),
            Msg::Hub(Event::Pid(id, pid)) => if let Some(h) = hub {
                // its window, once, for "jump to terminal" (walking the process tree takes a moment: off the UI thread)
                let _ = std::thread::Builder::new().name("window-of".into()).spawn(move || {
                    if h.session(&id).is_none_or(|s| s.window_pid.is_some()) { return }
                    if let Some((wpid, hwnd)) = pebble_win::process::window_of_tree(pid, true) {
                        h.attach_window(&id, WindowInfo { pid: wpid, hwnd: hwnd as i64, process: pebble_win::process::name_of(wpid), chain: pebble_win::process::ancestors(pid) });
                    }
                });
            },
            Msg::Hub(Event::Usage(agent, prev, next)) => {
                let now = pebble_core::time::now_ms();
                let d = today::add_usage(&self.agents.days, now, pebble_core::time::utc_offset_minutes(now), agent, &next);
                self.agents.set_days(d);
                self.push_state();
                self.usage_alert(agent, prev.as_ref(), &next);
                wait_for_reset(&mut self.agents.resets, agent, &next, now);
            }
            Msg::Hub(Event::Cost(agent, session, usd)) => {
                let now = pebble_core::time::now_ms();
                let d = today::add_cost(&self.agents.days, now, pebble_core::time::utc_offset_minutes(now), agent, &session, usd);
                if d != self.agents.days { self.agents.set_days(d); self.push_day(); }
            }
            Msg::Expand(Some(t)) if t == OPEN_DIAGNOSTICS => self.settings_open(Some(pebble_settings::Tab::Advanced)),
            Msg::Expand(id) => self.island.expand(id.as_deref()),
            Msg::Poll(p) => self.poll(p, hub),
            Msg::Day(m) => self.day_msg(m),
            Msg::Talk(e) => self.talk_msg(e),
            Msg::Pc(e) => self.pc_msg(e),
            Msg::Connectors => self.connectors_msg(),
            Msg::Outfits => { self.push_pip(); self.settings_push(); }
            Msg::Phone(e) => self.phone_msg(e),
            Msg::ChatApps(e) => self.chat_msg(e),
            Msg::Prefs(m) => self.settings_msg(m),
        }
    }

    fn poll(&mut self, p: Poll, hub: Option<Hub>) {
        let Some(h) = hub else { return };
        let ag = &self.store.settings.agents;
        match p {
            // shortcut: no resting levels yet (away, games, battery): polls run whenever the app does; M2 brings rest
            Poll::Claude if ag.claude.enabled && ag.claude.plan_usage => {
                let _ = std::thread::Builder::new().name("claude-usage".into()).spawn(move || match pebble_agents::usage::claude_plan() {
                    Some(u) if u.note.as_deref() == Some("expired") => {
                        // an expired sign-in only says so while nothing better is known
                        if !h.usage().iter().any(|(a, u)| *a == Agent::Claude && u.five_hour.is_some()) { h.set_usage(Agent::Claude, u); }
                    }
                    Some(u) => h.set_usage(Agent::Claude, Usage { note: None, ..u }),
                    None => {}
                });
            }
            Poll::Codex if ag.codex.enabled => {
                if let Some(u) = pebble_agents::usage::codex() {
                    let key = serde_json::to_string(&u).unwrap_or_default();
                    if key != self.agents.codex_last { self.agents.codex_last = key; h.set_usage(Agent::Codex, u); }
                }
            }
            _ => {}
        }
    }

    /// 75, 90 and 100% of a CLI's session, week or spend: a toast, a worried Pip and a peek with a ring that full.
    fn usage_alert(&mut self, agent: Agent, prev: Option<&Usage>, next: &Usage) {
        if !self.store.settings.features.usage_alerts { return }
        for a in usage_alerts(prev, next) {
            let window = window_key(a.window);
            // the status line and Anthropic's own reading can differ by a point: one alert per level and window
            let once = format!("{}:{window}:{}", agent.id(), (a.resets_at as f64 / 600_000.0).round() as i64);
            if self.agents.alerted.get(&once).is_some_and(|l| *l >= a.level) { continue }
            self.agents.alerted.insert(once, a.level);
            let now = pebble_core::time::now_ms();
            let when = if a.window == UsageWindow::FiveHour { pebble_core::time::clock_time(a.resets_at) } else { pebble_core::time::day_time(a.resets_at) };
            let limit = match a.window { UsageWindow::FiveHour => next.five_hour, UsageWindow::SevenDay => next.seven_day, UsageWindow::Spend => None };
            let full = forecast(limit, a.window, now).and_then(|f| f.full_at).map(|at| t("m.usageFull", &[("when", &pebble_island::words::soon_or_day(at, now))]));
            let key = if a.level >= 100 { "m.usageReached" } else { match a.window { UsageWindow::FiveHour => "m.usageSession", UsageWindow::SevenDay => "m.usageWeek", UsageWindow::Spend => "m.usageSpend" } };
            let n = a.level.to_string();
            let title = t(key, &[("agent", agent.name()), ("n", &n), ("window", &t(&format!("m.window.{window}"), &[]))]);
            let body = full.into_iter().chain((a.resets_at > 0).then(|| t("m.usageResets", &[("when", &when)]))).collect::<Vec<_>>().join(" · ");
            self.toast(&title, &body, None, None);
            self.island.worry();
            self.island.show_peek(Peek { icon: "focus", title, sub: body, value: format!("{n}%"), ring: a.level as f32 / 100.0, warn: a.level >= 90 });
        }
    }

    /// Each second: a limit that was nearly full has started over. A toast, a peek and a happy Pip.
    pub fn reset_look(&mut self, now: i64) {
        let (due, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.agents.resets).into_iter().partition(|(_, _, at)| *at < now);
        self.agents.resets = rest;
        if due.is_empty() { return }
        self.push_state();
        if self.store.settings.features.usage_alerts {
            for (agent, window, _) in due {
                let key = window_key(window);
                self.toast(&t("m.usageFresh", &[("agent", agent.name()), ("window", &t(&format!("m.window.{key}"), &[]))]), &t("m.usageFreshBody", &[]), None, None);
                self.island.show_peek(Peek { icon: "agents", title: t("i.peek.usageFresh", &[("agent", agent.name())]), sub: t(&format!("i.usage.{key}"), &[]), value: "0%".into(), ring: 0.0, warn: false });
                self.island.cheer("done");
            }
        }
        self.changed();
    }

    /// Claude Code's background sessions (claude --bg) run with no terminal: which they are comes from
    /// `claude agents --json`, asked once per Claude session with no window, after its window hook had its chance.
    fn background_soon(&mut self) {
        let Some(h) = &self.agents.hub else { return };
        let todo = h.sessions().iter().any(|s| s.agent == Agent::Claude && s.window_pid.is_none() && !self.agents.checked_bg.contains(&s.id));
        if todo && !self.agents.later.iter().any(|(_, l)| matches!(l, Later::Background)) { self.later(Duration::from_secs(3), Later::Background); }
    }

    fn check_background(&mut self) {
        let Some(h) = self.agents.hub.clone() else { return };
        for s in h.sessions() { if s.agent == Agent::Claude && s.window_pid.is_none() { self.agents.checked_bg.insert(s.id); } }
        let _ = std::thread::Builder::new().name("claude-agents".into()).spawn(move || {
            let mut cmd = std::process::Command::new("cmd.exe");
            cmd.raw_arg("/c claude agents --json").creation_flags(CREATE_NO_WINDOW);
            match output_within(cmd, CLAUDE_AGENTS_LIMIT) {
                Ok(out) => for id in pebble_agents::background_ids(&out) { h.mark_background(&id); },
                Err(e) => warn!("agents", "claude agents: {e}"),
            }
        });
    }

    /// What the island asked for (answers, replies, jumps); keyboard effects stay with the window.
    pub fn agent_effect(&mut self, e: Effect) {
        if let Effect::Reply(id, text) = &e && pebble_chatapps::is_chat(id) { return self.chat_reply(id, text) }
        let Some(h) = self.agents.hub.clone() else { return };
        match e {
            Effect::Answer(id, a) => if !h.answer(&id, &a) { info!("agents", "that question was already answered elsewhere") },
            Effect::Reply(id, text) => self.reply(&h, &id, text.chars().take(20_000).collect()),
            Effect::Jump(id) => {
                let Some(s) = h.session(&id) else { return };
                if s.background { attach(&id); return }
                if let Some(pid) = s.window_pid {
                    let hwnd = s.window_handle.unwrap_or(0) as isize;
                    let _ = std::thread::Builder::new().name("jump".into()).spawn(move || { pebble_win::window::focus(hwnd, pid); });
                }
                // in VS Code or Cursor, Pebble's extension shows the exact terminal tab
                let home = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
                if let Some(url) = editor_link(s.window_process.as_deref(), s.pid_chain.as_deref().unwrap_or_default(), &home) { crate::settings::open_url(&url); }
            }
            Effect::Dismiss(id) => h.dismiss(&id),
            Effect::Seen(ids) => h.seen(&ids),
            _ => {}
        }
    }

    /// Your reply from the island. Typed into the agent's own terminal when Pebble knows it, so the agent gets it as
    /// your message (a reply through the Stop hook reads as hook output, which Claude rightly doesn't take orders from).
    /// With no terminal, or if typing fails, the hook carries it.
    fn reply(&mut self, h: &Hub, id: &str, text: String) {
        let s = h.session(id);
        let words = one_line(&text);
        if let Some(s) = &s && !words.is_empty() {
            // a background session has no terminal: it opens in one, with your reply copied to paste
            if s.background {
                crate::clipboard::set(text.trim());
                attach(id);
                self.toast(&t("m.replyAttach", &[]), &t("m.replyAttachBody", &[("project", &s.project)]), None, Some("asks"));
                return;
            }
            // the Claude app shows other programs nothing of which session is on screen: your reply is copied and
            // the app comes to the front; you paste it there and send it, as you
            let claude_app = s.window_pid.is_none() || s.window_process.as_deref().is_some_and(|p| p.eq_ignore_ascii_case("claude"));
            if s.agent == Agent::Claude && h.waiting(id) && claude_app {
                crate::clipboard::set(text.trim());
                if let Some(w) = pebble_win::window::list().into_iter().find(|w| w.process.eq_ignore_ascii_case("claude")) { pebble_win::window::focus(w.hwnd, w.pid); }
                self.toast(&t("m.replyCopied", &[]), &t("m.replyCopiedBody", &[("project", &s.project)]), None, Some("asks"));
                return;
            }
            if let Some(pid) = s.window_pid && h.waiting(id) {
                // shortcut: VS Code / Cursor's exact terminal tab needs Pebble's editor extension (later); the window gets it
                let (h, id, hwnd) = (h.clone(), id.to_string(), s.window_handle.unwrap_or(0) as isize);
                let _ = std::thread::Builder::new().name("type".into()).spawn(move || match pebble_win::window::type_text(hwnd, pid, &words) {
                    Ok(()) => { h.reply(&id, &words, true); }
                    Err(e) => { warn!("agents", "reply by typing: {e}"); h.reply(&id, &text, false); }
                });
                return;
            }
        }
        h.reply(id, &text, false);
    }

    /// Ctrl+Alt+Y / N: the newest waiting permission (or plan), from any app.
    pub fn answer_by_key(&mut self, yes: bool) {
        let Some(h) = &self.agents.hub else { return };
        if let Some((id, a)) = pebble_state::reduce::key_answer(&h.sessions(), yes) { h.answer(&id, &a); }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn editor_link_only_with_the_extension() {
        let home = std::env::temp_dir().join(format!("pn-editor-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!(super::editor_link(Some("Code.exe"), &[1, 2], &home), None);
        std::fs::create_dir_all(home.join(".vscode/extensions/pebble.pebble-0.5.3")).unwrap();
        assert_eq!(super::editor_link(Some("Code.exe"), &[12, 34], &home).as_deref(), Some("vscode://pebble.pebble/focus?pids=12,34"));
        assert_eq!(super::editor_link(Some("Code.exe"), &[], &home), None);
        assert_eq!(super::editor_link(Some("Cursor.exe"), &[1], &home), None);
        assert_eq!(super::editor_link(Some("WindowsTerminal.exe"), &[1], &home), None);
        let _ = std::fs::remove_dir_all(&home);
    }

    fn cmd(args: &str) -> std::process::Command {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("cmd.exe");
        c.raw_arg(args).creation_flags(super::CREATE_NO_WINDOW);
        c
    }

    #[test]
    fn a_command_that_ends_gives_its_output() {
        let out = super::output_within(cmd("/c echo [1]"), std::time::Duration::from_secs(10)).unwrap();
        assert_eq!(out.trim(), "[1]");
    }

    #[test]
    fn a_command_that_hangs_is_stopped_at_the_limit() {
        let t = std::time::Instant::now();
        let r = super::output_within(cmd("/c ping -n 30 127.0.0.1"), std::time::Duration::from_secs(1));
        assert!(r.is_err());
        assert!(t.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn a_nearly_full_limit_waits_for_its_reset_once() {
        use pebble_state::{Agent, Usage, Window, today::UsageWindow};
        let u = |used, resets_at| Usage { five_hour: Some(Window { used, resets_at }), seven_day: Some(Window { used: 40.0, resets_at: 9_000 }), ..Default::default() };
        let mut list = vec![];
        super::wait_for_reset(&mut list, Agent::Claude, &u(80.0, 5_000), 1_000);
        super::wait_for_reset(&mut list, Agent::Claude, &u(95.0, 900), 1_000); // that reset has passed
        assert!(list.is_empty());
        super::wait_for_reset(&mut list, Agent::Claude, &u(92.0, 5_000), 1_000);
        super::wait_for_reset(&mut list, Agent::Claude, &u(100.0, 5_100), 1_000);
        assert_eq!(list, [(Agent::Claude, UsageWindow::FiveHour, 5_100)]);
    }

    #[test]
    fn replies_are_one_line() { assert_eq!(super::one_line("  fix it\n\n and   test "), "fix it and test"); }
}
