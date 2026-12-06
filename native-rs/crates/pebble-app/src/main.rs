// Pebble Native (experimental): Pebble rebuilt in native Rust. One process: the island window, the tray, and (from M1)
// the agent hub, hooks, CLI and MCP server.
//
//   PebbleNative.exe                 start (or tell the running one to open its island)
//   PebbleNative.exe --quit          quit the running one
//   PebbleNative.exe --settings[=tab] open Settings (on a section: general, island, look, pip, …)
//   PebbleNative.exe --welcome       the welcome tour (it also opens by itself on the first start)
//   PebbleNative.exe --after <pid>   start once that process has ended (Restart)
//   PebbleNative.exe --shots <dir>   every view as a PNG, at 2x, for each built-in theme
//   PebbleNative.exe --field-test    a window with one text field (typing, emoji, IMEs)
//   PebbleNative.exe --version
//   PebbleNative.exe --uninstall-hooks   take Pebble Native out of every agent and shell (the uninstaller runs it)
//   PebbleNative.exe --user-path add|remove <dir>   the install folder on the user's PATH (so `pebble` works)
#![windows_subsystem = "windows"]
mod agents;
mod chatapps;
mod clipboard;
mod connectors;
mod day;
mod devtools;
mod guard;
mod hotkeys;
mod icon;
mod instance;
mod pc;
mod pip;
mod screens;
mod phone;
mod settings;
mod updates;
mod talk;
mod tray;

use pebble_core::store::{self, Store};
use pebble_core::{info, warn};
use agents::Agents;
use pebble_island::island::{self as view, Effect, Island};
use pebble_ui::field::Outcome;
use pebble_ui::a11y::A11y;
use pebble_ui::gfx::Gfx;
use pebble_ui::layered::Layered;
use std::cell::RefCell;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const T_ANIM: usize = 1;
const T_BLINK: usize = 2;
/// a turn's timer shows seconds: a frame each second
const T_TICK: usize = 3;
/// toasts and checks that wait a moment (agents.rs)
const T_LATER: usize = 4;
/// the day's reminders, timers and checks: once a second
const T_DAY: usize = 5;
/// peeks, game mode and the rest level, every 400 ms
const T_PC: usize = 6;
/// the goodbye finished: the window goes
const WM_GONE: u32 = WM_APP + 7;
/// a second launch asks the running one to open its island
const WM_SHOW: u32 = WM_APP + 2;
/// settings.json or a theme changed on disk
const WM_SETTINGS: u32 = WM_APP + 3;
/// a second launch asks for Settings (wparam: the section's index + 1, 0 = where it was)
const WM_OPEN_SETTINGS: u32 = WM_APP + 9;
/// WM_OPEN_SETTINGS with this wparam: the welcome tour (a section is its index + 1)
const WELCOME: usize = 100;
/// a screen reader pressed an item (wparam: its id)
const WM_A11Y: u32 = WM_APP + 4;
/// an update is downloaded and verified (the updater thread)
const WM_UPDATE: u32 = WM_APP + 5;
/// An installed copy (the installer puts it in %LOCALAPPDATA%\Programs\Pebble Native) updates itself; a build run
/// from the source tree doesn't.
pub fn installed() -> bool {
    let exe = std::env::current_exe().unwrap_or_default();
    std::env::var_os("LOCALAPPDATA").is_some_and(|l| exe.starts_with(std::path::Path::new(&l).join("Programs").join("Pebble Native")))
}

struct App {
    gfx: Gfx,
    win: Layered,
    island: Island,
    store: Store,
    a11y: A11y,
    /// screen px per app px
    scale: f32,
    t0: Instant,
    last: f32,
    anim: bool,
    seed: u32,
    agents: Agents,
    /// the app that had the keyboard before a field in the island took it
    prev_fg: Option<HWND>,
    tracking: bool,
    today: day::Today,
    talk: talk::Talk,
    /// the focus guard's calm screen, while it is up
    calm: Option<guard::Calm>,
    pc: pc::Pc,
    connectors: std::sync::Arc<pebble_connectors::Host>,
    pip: pip::Pip,
    prefs: settings::Prefs,
    phone: phone::Phone,
    chat: pebble_chatapps::Bridge,
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

impl App {
    fn now(&self) -> f32 { self.t0.elapsed().as_secs_f32() }

    fn present(&mut self) {
        let (island, scale, gfx) = (&mut self.island, self.scale, &self.gfx);
        if let Err(e) = self.win.surface.draw(gfx, scale, |c| island.render(c)) { warn!("island", "a frame failed: {e}"); }
        if self.win.present() { log_first_frame(); }
    }

    /// What the island asked for since the last look.
    fn effects(&mut self) {
        for e in self.island.take_effects() {
            match e {
                Effect::TakeKeyboard => self.take_keyboard(),
                Effect::Release => self.release_keyboard(),
                Effect::Gone => unsafe { let _ = PostMessageW(Some(self.win.hwnd), WM_GONE, WPARAM(0), LPARAM(0)); },
                Effect::Do(d) => self.day_do(d),
                e => self.agent_effect(e),
            }
        }
    }

    /// After anything that changes the island: its effects, motion, the screen reader's view, the seconds timer.
    fn changed(&mut self) {
        self.effects();
        self.day_watch();
        self.tour_watch();
        self.phone_watch();
        self.tray_tip();
        self.kick();
        self.a11y.update(&self.island.a11y(), self.island.a11y_focus(), self.scale);
        unsafe {
            if self.island.ticking() { SetTimer(Some(self.win.hwnd), T_TICK, 1000, None); } else { let _ = KillTimer(Some(self.win.hwnd), T_TICK); }
        }
    }

    /// A field in the island was clicked: the island takes the keyboard from the app in front, until Esc or closing.
    fn take_keyboard(&mut self) {
        unsafe {
            let fg = GetForegroundWindow();
            if fg == self.win.hwnd { return }
            if !fg.is_invalid() { self.prev_fg = Some(fg); }
            let _ = SetForegroundWindow(self.win.hwnd);
        }
    }

    fn release_keyboard(&mut self) {
        let Some(prev) = self.prev_fg.take() else { return };
        unsafe { if GetForegroundWindow() == self.win.hwnd && IsWindow(Some(prev)).as_bool() { let _ = SetForegroundWindow(prev); } }
    }

    fn bind_shortcuts(&mut self) {
        let g = &self.store.settings.general;
        let mut taken = vec![];
        for (name, (id, keys)) in ["toggleShortcut", "tuckShortcut", "allowShortcut", "denyShortcut", "micShortcut", "buddyShortcut", "voiceShortcut", "quickShortcut", "stripShortcut"].iter().zip( [(hotkeys::TOGGLE, &g.toggle_shortcut), (hotkeys::TUCK, &g.tuck_shortcut), (hotkeys::ALLOW, &g.allow_shortcut), (hotkeys::DENY, &g.deny_shortcut), (hotkeys::MIC, &g.mic_shortcut), (hotkeys::BUDDY, &g.buddy_shortcut), (hotkeys::VOICE, &g.voice_shortcut), (hotkeys::QUICK, &g.quick_shortcut), (hotkeys::STRIP, &g.strip_shortcut)]) {
            if !hotkeys::bind(self.win.hwnd, id, keys) {
                warn!("shortcuts", "{keys} is taken by another app (or not a shortcut Windows can register)");
                if !keys.is_empty() { taken.push(name.to_string()); }
            }
        }
        self.prefs.taken = taken;
    }

    /// Frames at 60 Hz while something moves; none otherwise.
    fn kick(&mut self) {
        if !self.anim {
            self.anim = true;
            self.last = self.now();
            unsafe { SetTimer(Some(self.win.hwnd), T_ANIM, 16, None); }
        }
    }

    fn toggle(&mut self) {
        self.island.toggle();
        self.changed();
    }

    fn random(&mut self) -> u32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed
    }

    /// The next blink in 2–6 s; one in six is a wink (App.svelte).
    fn schedule_blink(&mut self) {
        let ms = 2000 + self.random() % 4000;
        unsafe { SetTimer(Some(self.win.hwnd), T_BLINK, ms, None); }
    }

    fn reload(&mut self) {
        self.store.load();
        high_contrast(&mut self.store);
        self.island.set_theme(self.store.settings.clone(), self.store.theme.clone());
        self.place();
        updates::set_on(self.store.settings.general.updates);
        self.agents.apply(&self.store.settings);
        self.chat.follow_desktop(&self.store.settings.chat_apps.desktop);
        self.bind_shortcuts();
        self.connectors_context();
        self.push_day();
        self.settings_push();
        self.changed();
    }

    /// Windows' high contrast was switched: the theme follows (only while the setting is "auto").
    fn retheme(&mut self) {
        self.store.load();
        high_contrast(&mut self.store);
        self.island.set_theme(self.store.settings.clone(), self.store.theme.clone());
        self.settings_push();
        self.changed();
    }

    /// Woke from sleep: the screens may have changed, the day's checks (prayer times, reminders) run now, the PC's
    /// readings are taken again and plan usage is asked for again (Electron's powerMonitor 'resume' only re-planned prayer).
    fn resumed(&mut self) {
        info!("app", "woke from sleep");
        self.place();
        self.day_tick();
        self.pc_tick();
        agents::post(agents::Msg::Poll(agents::Poll::Claude));
        agents::post(agents::Msg::Poll(agents::Poll::Codex));
        self.changed();
    }

    /// The island window on its screen, at its position, as wide as its sizes need (after a change or a new screen).
    fn place(&mut self) {
        let (pos, scale, w, h) = screens::placement(&self.store.settings, view::window_width(&self.store.settings), view::WINDOW_HEIGHT);
        if (pos.x, pos.y, w, h, scale) == (self.win.pos.x, self.win.pos.y, self.win.surface.width, self.win.surface.height, self.scale) { return }
        self.scale = scale;
        if let Err(e) = self.win.resize(&self.gfx, pos, w, h) { warn!("island", "could not resize: {e}"); }
        self.present();
    }

    fn quit(&mut self) {
        for w in [self.prefs.win.take(), self.prefs.welcome.take(), self.prefs.gallery.take()].into_iter().flatten() { w.close(); }
        self.phone_stop();
        self.chat.stop_listening();
        pebble_diag::crash::clean_exit(&store::data_dir());
        self.island.bye();
        self.changed();
    }

    /// The mouse position in app px.
    fn point(&self, lp: LPARAM) -> (f32, f32) {
        ((lp.0 & 0xffff) as i16 as f32 / self.scale, ((lp.0 >> 16) & 0xffff) as i16 as f32 / self.scale)
    }
}

/// Theme "auto" with Windows' high contrast on is the built-in high-contrast theme.
fn high_contrast(store: &mut Store) {
    // "auto" follows Windows' light or dark app mode
    let dark = pebble_win::sysinfo::apps_dark();
    if store.prefers_dark != dark { store.prefers_dark = dark; store.load(); }
    if store.settings.theme == "auto" && pebble_win::sysinfo::high_contrast() && let Some(t) = pebble_core::theme::built_in("high-contrast") { store.theme = t; }
}

/// `PebbleNative.exe notify` and `ask` print where they were started from: this exe has no console of its own, so it
/// joins its parent's, for any of the three standard handles the parent did not redirect.
fn attach_console() {
    use windows::Win32::Foundation::GENERIC_WRITE;
    use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};
    unsafe {
        if AttachConsole(ATTACH_PARENT_PROCESS).is_err() { return } // no console to join (an agent's pipes, Explorer)
        for std in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            if GetStdHandle(std).is_ok_and(|h| !h.is_invalid() && !h.0.is_null()) { continue } // redirected: leave it
            if let Ok(h) = CreateFileW(w!("CONOUT$"), GENERIC_WRITE.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None) { let _ = SetStdHandle(std, h); }
        }
    }
}

/// Uninstalling: Pebble Native out of every agent's config and of the shells' start-up files.
fn uninstall_hooks() {
    for e in pebble_agents::remove_all() { eprintln!("{e}"); }
    let docs = settings::documents();
    for sh in pebble_agents::terminals::shells(&docs) {
        if let Err(e) = pebble_agents::terminals::remove(&pebble_agents::terminals::profile_file(sh, &docs)) { eprintln!("{sh:?}: {e}"); }
    }
}

/// How long from the process starting to its first frame on screen (the budget is 150 ms).
fn log_first_frame() {
    unsafe {
        let (mut created, mut a, mut b, mut c) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        if GetProcessTimes(GetCurrentProcess(), &mut created, &mut a, &mut b, &mut c).is_ok() {
            let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
            let ms = t(GetSystemTimeAsFileTime()).saturating_sub(t(created)) as f64 / 10_000.0;
            info!("app", "first frame after {ms:.1} ms");
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize), // clicks never take focus from your app
        WM_GONE => { unsafe { let _ = DestroyWindow(hwnd); } return LRESULT(0) }
        WM_DESTROY => { tray::remove(hwnd); unsafe { PostQuitMessage(0) }; return LRESULT(0) }
        _ => {}
    }
    let handled = APP.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else { return false };
        let Some(app) = slot.as_mut() else { return false };
        let now = app.now();
        match msg {
            WM_TIMER if wp.0 == T_ANIM => {
                let dt = (now - app.last).min(0.05);
                app.last = now;
                app.island.day.level = day::level();
                app.island.step(dt, now, pebble_core::time::now_ms());
                app.effects();
                app.present();
                if !app.island.animating(now) {
                    app.anim = false;
                    unsafe { let _ = KillTimer(Some(hwnd), T_ANIM); }
                    app.a11y.update(&app.island.a11y(), app.island.a11y_focus(), app.scale); // where things came to rest
                }
            }
            WM_TIMER if wp.0 == T_TICK => { app.island.step(0.0, now, pebble_core::time::now_ms()); app.present(); }
            WM_TIMER if wp.0 == T_LATER => { app.run_later(); app.changed(); }
            WM_TIMER if wp.0 == T_DAY => app.day_tick(),
            WM_TIMER if wp.0 == T_PC => app.pc_tick(),
            pebble_shell::clipwatch::WM_CLIPBOARDUPDATE => { app.clip_changed(); app.changed(); }
            day::WM_DROP => { app.dropped(wp.0); app.changed(); }
            WM_TIMER if wp.0 == T_BLINK => {
                app.island.blink_at = now;
                app.island.wink = app.random() % 6 == 0;
                app.kick();
                app.schedule_blink();
            }
            WM_SHOW => app.toggle(),
            WM_OPEN_SETTINGS if wp.0 == WELCOME => app.welcome_open(),
            WM_OPEN_SETTINGS => app.settings_open(wp.0.checked_sub(1).and_then(|i| pebble_settings::Tab::ALL.get(i).copied())),
            WM_CLOSE => app.quit(),
            agents::WM_MSG => app.drain(),
            WM_HOTKEY => match wp.0 as i32 {
                hotkeys::TOGGLE => { app.toggle(); if app.island.open { app.take_keyboard(); } }
                hotkeys::TUCK => { app.island.tuck(); app.changed(); }
                hotkeys::ALLOW => app.answer_by_key(true),
                hotkeys::DENY => app.answer_by_key(false),
                hotkeys::MIC => { app.mic_by_key(); app.changed(); }
                hotkeys::BUDDY => app.buddy(),
                hotkeys::STRIP => { app.strip_by_key(); app.changed(); }
                // Pip's page with the box ready to type (and Windows voice typing in it)
                hotkeys::QUICK | hotkeys::VOICE => {
                    app.island.open_page(pebble_island::day::PageId::Chat);
                    app.island.chat_focus();
                    app.take_keyboard();
                    if wp.0 as i32 == hotkeys::VOICE { std::thread::sleep(std::time::Duration::from_millis(150)); app.chat_do(pebble_island::day::Do::ChatDictate); }
                    app.changed();
                }
                _ => {}
            },
            WM_A11Y => { app.island.press(wp.0 as u64); app.changed(); }
            WM_MOUSEMOVE => {
                if !app.tracking {
                    let mut tme = windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT {
                        cbSize: size_of::<windows::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT>() as u32,
                        dwFlags: windows::Win32::UI::Input::KeyboardAndMouse::TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0,
                    };
                    app.tracking = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::TrackMouseEvent(&mut tme) }.is_ok();
                }
                let p = app.point(lp);
                app.island.mouse_move(Some(p));
                app.kick();
            }
            0x02A3 /* WM_MOUSELEAVE */ => { app.tracking = false; app.island.mouse_move(None); app.kick(); }
            WM_LBUTTONDOWN | WM_RBUTTONUP => {
                let (x, y) = app.point(lp);
                let shift = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) } < 0;
                app.island.click(&app.gfx, x, y, msg == WM_RBUTTONUP, shift);
                // a slider or a shelf file pressed: keep the mouse until it's let go
                if msg == WM_LBUTTONDOWN { unsafe { windows::Win32::UI::Input::KeyboardAndMouse::SetCapture(hwnd); } }
                app.changed();
            }
            WM_LBUTTONUP => {
                let (x, y) = app.point(lp);
                unsafe { let _ = windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture(); }
                app.island.mouse_up(x, y);
                app.changed();
            }
            WM_MOUSEWHEEL => { app.island.wheel(-((wp.0 >> 16) as i16 as f32) / 120.0 * 48.0); app.kick(); }
            // clicked elsewhere: the field lets go of the keyboard
            WM_ACTIVATE if (wp.0 & 0xffff) as u32 == WA_INACTIVE => { app.prev_fg = None; app.island.field_cancel(); app.changed(); }
            WM_SETTINGS => app.reload(),
            WM_SETTINGCHANGE if wp.0 == SPI_SETHIGHCONTRAST.0 as usize => app.retheme(),
            WM_SETTINGCHANGE => { app.island.refresh_system_motion(); app.retheme(); }
            WM_POWERBROADCAST if wp.0 == PBT_APMRESUMEAUTOMATIC as usize => app.resumed(),
            WM_UPDATE => {
                if let (1, Some(v)) = (wp.0, updates::ready()) {
                    tray::notice(hwnd, "Pebble Native", &pebble_core::t("m.tray.update", &[("version", &v)]));
                    app.island.show_peek(pebble_island::island::Peek { icon: "download", title: pebble_core::t("i.peek.updateTitle", &[("version", &v)]), sub: pebble_core::t("i.peek.updateSub", &[]), value: String::new(), ring: 0.0, warn: false });
                    app.push_day();
                }
                app.settings_push();
                app.changed();
            }
            tray::WM_TRAY => match (lp.0 & 0xffff) as u32 {
                WM_LBUTTONUP => app.toggle(),
                WM_CONTEXTMENU | WM_RBUTTONUP => tray::menu(hwnd, updates::ready().as_deref(), app.island.tucked, app.store.settings.features.toasts, app.store.settings.features.sound),
                _ => {}
            },
            WM_COMMAND => match wp.0 & 0xffff {
                tray::OPEN => app.toggle(),
                tray::SETTINGS => app.settings_open(None),
                tray::TUCK => { app.island.tuck(); app.changed(); }
                // saved as Settings does (and the other switches' words stay): features.toasts / features.sound
                tray::TOASTS => { let on = !app.store.settings.features.toasts; app.save(&serde_json::json!({ "features": { "toasts": on } })); }
                tray::SOUNDS => { let on = !app.store.settings.features.sound; app.save(&serde_json::json!({ "features": { "sound": on } })); }
                // as Electron: Settings → Advanced, where Report a problem fills in the issue
                tray::ISSUE => app.settings_open(Some(pebble_settings::Tab::Advanced)),
                tray::QUIT => app.quit(),
                tray::UPDATE => {
                    if let Some(installer) = updates::take_installer() {
                        match pebble_update::install_on_quit(&installer) {
                            Ok(()) => app.quit(),
                            Err(e) => warn!("update", "could not start the installer: {e}"),
                        }
                    }
                }
                _ => {}
            },
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                app.place();
            }
            // the keyboard, while a field in the island has it (typing, emoji, IMEs), else Tab / Enter / Esc
            _ => {
                let (gfx, scale) = (&app.gfx, app.scale);
                match app.island.focused_field().map(|f| f.message(gfx, hwnd, msg, wp, lp, scale)) {
                    Some(Outcome::Submit(_)) => app.island.field_submit(),
                    Some(Outcome::Cancel) => app.island.field_cancel(),
                    Some(Outcome::Redraw) => {}
                    Some(Outcome::Ignored) | None => {
                        let shift = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) } < 0;
                        if msg != WM_KEYDOWN || !app.island.key(wp.0 as u16, shift) { return false }
                    }
                }
                app.changed();
            }
        }
        true
    });
    if handled { LRESULT(0) } else { unsafe { DefWindowProcW(hwnd, msg, wp, lp) } }
}

/// Every view as a PNG at 2x, for each built-in theme: `<dir>/<theme>-<view>.png`. The scenes are made up and fixed
/// (the clock in the header shows this PC's local time of a fixed moment).
fn shots(dir: &std::path::Path) -> Result<()> {
    use pebble_state::{Agent, Ask, Diff, QOption, Question, Session, Status, Step, StepKind, Usage, Window};
    let _ = std::fs::create_dir_all(dir);
    let gfx = Gfx::new()?;
    let settings = pebble_core::settings::Settings::default();
    let w = view::window_width(&settings);
    let now = 1_796_385_600_000; // 2026-12-04 12:00 UTC
    let step = |kind, text: &str| Step { at: now - 20_000, kind, text: text.into(), failed: false };
    let running = Session {
        id: "a1b2c3d4-run".into(), agent: Agent::Claude, project: "pebble".into(), cwd: Some(r"C:\Projects\pebble".into()), status: Status::Running,
        detail: "Editing island.rs".into(), prompt: Some("Make the island spring open faster and keep Pip's blink".into()),
        at: now, started_at: Some(now - 94_000), context: Some(38.0), model: Some("Opus 5.5".into()), window_pid: Some(1),
        steps: vec![step(StepKind::Read, "island.rs"), step(StepKind::Search, "spring response"), step(StepKind::Run, "cargo test -p pebble-island"), step(StepKind::Edit, "island.rs")],
        diff: Some(Diff { file: "src/island.rs".into(), line: 263, removed: vec!["    sp.step(dt, response / speed, 1.0);".into()], added: vec!["    sp.step(dt, response * 0.8 / speed, 1.0);".into(), "    // a touch quicker, as Pebble 0.5.3 feels".into()] }),
        ..Default::default()
    };
    let permission = Session {
        id: "e5f6a7b8-ask".into(), agent: Agent::Codex, project: "site".into(), status: Status::Question, detail: "Run npm run build".into(), at: now,
        ask: Some(Ask::Permission { tool: "Bash".into(), summary: "npm run build".into(), input: serde_json::from_str(r#"{"command":"npm run build"}"#).unwrap(), can_always: true }),
        ..Default::default()
    };
    let question = Session {
        id: "c9d0e1f2-q".into(), agent: Agent::Claude, project: "videos".into(), status: Status::Question, detail: "Asks you".into(), at: now,
        prompt: Some("Cut the launch film".into()),
        ask: Some(Ask::Question { input: Default::default(), questions: vec![Question {
            question: "Which length should the launch film be?".into(), header: Some("Length".into()), multi_select: false,
            options: vec![QOption { label: "30 seconds (Recommended)".into(), description: None }, QOption { label: "60 seconds".into(), description: None }, QOption { label: "90 seconds".into(), description: None }],
        }] }),
        ..Default::default()
    };
    let usage = vec![(Agent::Claude, Usage { five_hour: Some(Window { used: 62.0, resets_at: now + 2 * 3_600_000 }), seven_day: Some(Window { used: 81.0, resets_at: now + 3 * 86_400_000 }), ..Default::default() })];
    // (name, sessions, open, tab)
    use pebble_island::day::{self as d, PageId};
    use pebble_island::widgets as wd;
    let task = |id: &str, text: &str, due: Option<i64>, done: bool| d::Task { id: id.into(), text: text.into(), due, daily: false, done };
    let day = d::Day {
        music_on: true,
        media: Some(d::Media { title: "Blue in Green".into(), artist: "Miles Davis".into(), album: "Kind of Blue".into(), app: "Spotify.exe".into(), playing: true,
            can_previous: true, can_next: true, can_seek: true, position_ms: 94_000, duration_ms: 337_000, at_ms: now }),
        lyrics: vec![(80_000, "(piano)".into()), (92_000, "a quiet line, sung low".into()), (101_000, "the next one waits".into())],
        level: 0.6, volume: Some((0.42, false)), mic_muted: Some(false), power: Some(d::Power::Balanced), cpu: 12, ram: 48, wifi: Some(true), bluetooth: Some(false),
        shelf: vec![d::ShelfFile { path: r"C:\Users\you\Downloads\report.pdf".into(), name: "report.pdf".into(), size: 482_113, icon: None },
            d::ShelfFile { path: r"C:\Users\you\Pictures\Pebble\Snip.png".into(), name: "Snip 2026-12-04 11.58.png".into(), size: 91_204, icon: None }],
        clipboard_on: true,
        clips: vec![d::Clip { id: 1, text: Some("cargo test -p pebble-island".into()), thumb: None, size: String::new(), pinned: true, at: now - 60_000 },
            d::Clip { id: 2, text: Some("sk-a••••••mnop".into()), thumb: None, size: String::new(), pinned: false, at: now - 300_000 },
            d::Clip { id: 3, text: Some("Meet at 4 in the small room".into()), thumb: None, size: String::new(), pinned: false, at: now - 900_000 }],
        notes: vec![d::Note { id: "n1".into(), text: "Release notes 0.2.0\nHome, Music, Files, Clipboard, Notes, Focus".into(), at: now - 120_000 },
            d::Note { id: "n2".into(), text: "Groceries\nmilk, dates, bread".into(), at: now - 86_400_000 }],
        tasks: vec![task("t1", "Send the invoice", Some(now + 3_600_000), false), task("t2", "Water the plants", None, true), task("t3", "Call the bank", None, false)],
        focus: Some(d::Focus { left_s: 1112, total_s: 1500, paused: false, on_break: false, round: 1, rounds: 4 }),
        focus_sound: "rain".into(),
        prayer: Some(("asr".into(), now + 2 * 3_600_000)),
        screen: vec![("Code".into(), 7_380), ("Chrome".into(), 3_100)],
        glasses: 3,
        widgets: vec![
            wd::Widget { connector: "github".into(), id: "reviews".into(), kind: wd::Kind::Card, title: Some("GitHub".into()), text: "2 reviews · 5 unread".into(), icon: Some("agents".into()), tone: wd::Tone::Warn,
                lines: vec!["Fix the island's spring".into(), "Pebble Native M4".into()], link: Some("https://github.com/pulls/review-requested".into()), ..Default::default() },
            wd::Widget { connector: "weather".into(), id: "now".into(), kind: wd::Kind::Card, title: Some("Amman".into()), text: "14° · Partly cloudy".into(), icon: Some("⛅".into()),
                lines: vec!["Rain in the next hour".into()], ..Default::default() },
            wd::Widget { connector: "calendar".into(), id: "next".into(), kind: wd::Kind::Card, title: Some("Calendar".into()), text: "Design review · 15:00".into(), icon: Some("history".into()),
                lines: vec!["in 3 h".into()], ..Default::default() },
            wd::Widget { connector: "countdowns".into(), id: "all".into(), kind: wd::Kind::Card, title: Some("Countdowns".into()), text: "New year · 27 days".into(), icon: Some("🎉".into()), tone: wd::Tone::Ok, ..Default::default() },
            wd::Widget { connector: "weather".into(), id: "chip".into(), kind: wd::Kind::Chip, text: "⛅ 14°".into(), ..Default::default() },
        ],
        trouble: vec![wd::Trouble { name: "DeepSeek balance".into(), problem: "needs your API key".into() }],
        batteries: vec![
            wd::Battery { name: "MX Master 3S".into(), kind: wd::Accessory::Mouse, level: 14, charging: false },
            wd::Battery { name: "Xbox Wireless Controller".into(), kind: wd::Accessory::Controller, level: 62, charging: true },
            wd::Battery { name: "WH-1000XM5".into(), kind: wd::Accessory::Headset, level: 80, charging: false },
        ],
        sensors: wd::Sensors { gpu: Some(87), gpu_temp: Some(71), cpu_temp: None },
        ..Default::default()
    };
    let pages = [("home", PageId::Home), ("widgets", PageId::Widgets), ("music", PageId::Music), ("files", PageId::Files), ("clipboard", PageId::Clipboard), ("notes", PageId::Notes), ("focus", PageId::Focus)];
    let views: [(&str, Vec<Session>, bool, &str); 7] = [
        ("resting", vec![], false, ""),
        ("medium", vec![running.clone()], false, ""),
        ("ask", vec![permission.clone(), running.clone()], false, ""),
        ("open", vec![running.clone()], true, ""),
        ("open-permission", vec![permission], true, ""),
        ("open-question", vec![question], true, ""),
        ("open-usage", vec![running], true, "usage"),
    ];
    let mut surface = pebble_ui::Surface::new(&gfx, (w * 2.0) as u32, (view::WINDOW_HEIGHT * 2.0) as u32)?;
    for (id, _) in pebble_core::theme::BUILT_IN {
        for (name, sessions, open, tab) in &views {
            let mut island = Island::new(settings.clone(), pebble_core::theme::built_in(id).unwrap(), w);
            island.set_state(sessions.clone(), usage.clone(), vec![], now);
            island.open = *open;
            if *tab == "usage" { island.page.toggle_usage(); }
            island.step(0.0, 10.0, now);
            // the content's height is measured while drawing: settle, draw, settle again
            for _ in 0..2 { island.settle(); surface.draw(&gfx, 2.0, |c| island.render(c))?; }
            island.settle();
            surface.draw(&gfx, 2.0, |c| island.render(c))?;
            surface.save_png(&dir.join(format!("{id}-{name}.png"))).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        }
        for (name, page) in pages {
            let mut island = Island::new(settings.clone(), pebble_core::theme::built_in(id).unwrap(), w);
            island.set_state(vec![], usage.clone(), vec![], now);
            island.set_day(day.clone());
            island.open_page(page);
            island.step(0.0, 10.0, now);
            for _ in 0..2 { island.settle(); surface.draw(&gfx, 2.0, |c| island.render(c))?; }
            island.settle();
            surface.draw(&gfx, 2.0, |c| island.render(c))?;
            surface.save_png(&dir.join(format!("{id}-page-{name}.png"))).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        }
        // Pip's page: empty, a conversation (Markdown, a window seen, reading aloud), an instant answer, no key
        use pebble_island::chat::{Chat, Instant as Quick, Message};
        let talk = Chat {
            name: "Pip".into(), provider: "Free AI".into(), ready: true, speaking: Some(2),
            look: Some(("main.rs - pebble - Visual Studio Code".into(), "Code.exe".into())),
            messages: vec![
                Message { id: 1, user: true, text: "Why does this test fail?".into(), look: Some("main.rs - pebble - Visual Studio Code".into()) },
                Message { id: 2, user: false, text: "## The cause
The test expects **3 rounds**, but `ROUNDS` is 4:
1. the counter starts at *zero*
2. the last round is a long break
   - so it counts once more
```
assert_eq!(round, ROUNDS - 1);
```
Change the test, not the timer.".into(), look: None },
            ],
            ..Default::default()
        };
        let chats = [
            ("chat", Chat { messages: vec![], look: None, ..talk.clone() }),
            ("chat-talk", talk.clone()),
            ("chat-instant", Chat { messages: vec![], look: None, instant: Some(Quick::Answer { text: "12".into(), sub: "15% of 80".into(), swatch: None, copied: false }), set_box: Some((1, "15% of 80".into())), ..talk.clone() }),
            ("chat-word", Chat { look: Some(("Essay.docx - Word".into(), "WINWORD.EXE".into())), word: Some(pebble_island::chat::Word { doc: "Essay.docx".into(), fixes: vec![
                pebble_island::chat::WordFix { find: "Teh cat".into(), replace: "The cat".into(), why: "spelling".into(), on: true },
                pebble_island::chat::WordFix { find: "It were happy".into(), replace: "It was happy".into(), why: "grammar".into(), on: false },
            ], ..Default::default() }), ..talk.clone() }),
            ("chat-key", Chat { ready: false, provider: "Anthropic API".into(), messages: vec![], ..talk.clone() }),
        ];
        for (name, chat) in chats {
            let mut island = Island::new(settings.clone(), pebble_core::theme::built_in(id).unwrap(), w);
            island.set_state(vec![], usage.clone(), vec![], now);
            island.set_chat(chat);
            island.open_page(PageId::Chat);
            island.step(0.0, 10.0, now);
            for _ in 0..2 { island.settle(); surface.draw(&gfx, 2.0, |c| island.render(c))?; }
            island.settle();
            surface.draw(&gfx, 2.0, |c| island.render(c))?;
            surface.save_png(&dir.join(format!("{id}-page-{name}.png"))).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        }
        let lines = [
            ("line-music", d::Day { focus: None, ..day.clone() }),
            ("line-focus", d::Day { media: None, ..day.clone() }),
            ("line-activity", d::Day { media: None, focus: None, widgets: vec![wd::Widget { connector: "scores".into(), id: "live".into(), kind: wd::Kind::Activity, title: Some("Arsenal 2–1 Chelsea".into()), text: "67'".into(), icon: Some("⚽".into()), ..Default::default() },
                wd::Widget { connector: "webhook".into(), id: "upload".into(), kind: wd::Kind::Activity, title: Some("Upload".into()), text: "site build".into(), progress: Some(64.0), ..Default::default() }], ..day.clone() }),
            ("line-strip", d::Day { strip: true, ..day.clone() }),
            ("line-reminder", d::Day { reminder: Some(d::Reminder { icon: "water", title: "Drink water".into(), sub: "Time for a glass of water".into(), yes: "Drank".into(), no: "Later".into() }), ..day.clone() }),
        ];
        let mut chipped = settings.clone();
        (chipped.island.chips.left, chipped.island.chips.right) = ("time".into(), "widget:weather/chip".into());
        let mut island = Island::new(chipped, pebble_core::theme::built_in(id).unwrap(), w);
        island.set_state(vec![], usage.clone(), vec![], now);
        island.set_day(d::Day { mic_muted: Some(true), media: None, focus: None, ..day.clone() });
        island.tuck();
        island.tuck();
        island.step(0.0, 10.0, now);
        island.settle();
        surface.draw(&gfx, 2.0, |c| island.render(c))?;
        surface.save_png(&dir.join(format!("{id}-resting-chips.png"))).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        // Pip in a crown and a lavender look, on a hot resting island (embers)
        let mut dressed = settings.clone();
        (dressed.pip.outfit, dressed.pip.look) = ("crown".into(), "lavender".into());
        let mut island = Island::new(dressed, pebble_core::theme::built_in(id).unwrap(), w);
        island.set_pip(100, vec![]);
        island.set_state(vec![], usage.clone(), vec![], now);
        island.set_day(d::Day { cpu: 92, media: None, focus: None, ..day.clone() });
        island.step(0.0, 10.0, now);
        island.settle();
        surface.draw(&gfx, 2.0, |c| island.render(c))?;
        surface.save_png(&dir.join(format!("{id}-resting-pip.png"))).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        for (name, dd) in lines {
            let mut island = Island::new(settings.clone(), pebble_core::theme::built_in(id).unwrap(), w);
            island.set_state(vec![], usage.clone(), vec![], now);
            island.set_day(dd);
            island.step(0.0, 10.0, now);
            island.settle();
            surface.draw(&gfx, 2.0, |c| island.render(c))?;
            surface.save_png(&dir.join(format!("{id}-{name}.png"))).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        }
    }
    // Settings' sections, the welcome tour and the gallery (default theme, 1x)
    let view = pebble_settings::View { version: format!("{VERSION} (beta)"), ..Default::default() };
    for tab in pebble_settings::Tab::ALL { pebble_settings::shot(view.clone(), tab, 960.0, 1400.0, 1.0, "", &[], &dir.join(format!("settings-{}.png", tab.key())))?; }
    for step in 0..pebble_settings::tour::STEPS { pebble_settings::shot_tour(view.clone(), pebble_settings::Kind::Welcome, step, 580.0, 620.0, 1.0, &dir.join(format!("welcome-{step}.png")))?; }
    pebble_settings::shot_tour(view, pebble_settings::Kind::Gallery, 0, 900.0, 1400.0, 1.0, &dir.join("gallery.png"))
}

/// Restart: the new process waits here until the old one has ended (it holds the single-instance lock until then).
fn wait_for(pid: u32) {
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, 15_000);
            let _ = CloseHandle(h);
        }
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.first().map(String::as_str), Some("notify" | "ask" | "cli" | "--version")) { attach_console(); }
    // hooks, the CLI and the MCP server: the same exe, run by agents and scripts
    if let Some(code) = pebble_hub::cli::run(&args) { std::process::exit(code) }
    match args.first().map(String::as_str) {
        Some("--version") => { println!("{VERSION}"); return Ok(()) }
        Some("--shots") => return shots(std::path::Path::new(args.get(1).map_or("shots", String::as_str))),
        Some("--field-test") => return devtools::field_test(),
        Some("--uninstall-hooks") => { uninstall_hooks(); return Ok(()) }
        Some("--user-path") => {
            let (add, dir) = (args.get(1).map(String::as_str) == Some("add"), args.get(2).map_or("", String::as_str));
            if dir.is_empty() { return Ok(()) }
            if let Err(e) = pebble_win::userpath::set(add, dir) { eprintln!("PATH: {e}"); }
            return Ok(())
        }
        Some("--quit") => { if let Some(h) = instance::running() { instance::tell(h, WM_CLOSE) } return Ok(()) }
        Some("--after") => if let Some(pid) = args.get(1).and_then(|p| p.parse::<u32>().ok()) { wait_for(pid) },
        _ => {}
    }
    // --settings or --settings=island: Settings opens (in the running one, or once this one has started)
    let settings_arg = args.iter().find_map(|a| a.strip_prefix("--settings")).map(|t| t.trim_start_matches('=').to_string());
    let settings_tab = settings_arg.as_deref().and_then(pebble_settings::Tab::from_key);
    let welcome_arg = args.iter().any(|a| a == "--welcome");
    let Some(_lock) = instance::claim() else {
        if let Some(h) = instance::running() {
            match &settings_arg {
                _ if welcome_arg => instance::tell_with(h, WM_OPEN_SETTINGS, WELCOME),
                Some(_) => instance::tell_with(h, WM_OPEN_SETTINGS, settings_tab.and_then(|t| pebble_settings::Tab::ALL.iter().position(|x| *x == t)).map_or(0, |i| i + 1)),
                None => instance::tell(h, WM_SHOW),
            }
        }
        return Ok(());
    };
    let dir = store::data_dir();
    pebble_core::log::init(&dir.join("logs"));
    info!("app", "Pebble Native {VERSION} starting");
    pebble_diag::crash::install_panic_hook();
    if pebble_diag::crash::run_marker(&dir) { warn!("app", "the last run didn't end through Quit"); }
    let mut store = Store::open(&dir).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
    high_contrast(&mut store);

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Windows groups the taskbar and toasts by this id; the Start-menu shortcut carries the same one (M1)
        let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(&windows::core::HSTRING::from(agents::app_id()));
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc), hInstance: instance.into(), lpszClassName: instance::CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default()
        });
    }
    guard::register();
    let gfx = Gfx::new()?;
    let (pos, scale, w, h) = screens::placement(&store.settings, view::window_width(&store.settings), view::WINDOW_HEIGHT);
    let win = Layered::new(&gfx, instance::CLASS, w!("Pebble Native"), pos, w, h)?;
    let hwnd = win.hwnd;
    tray::add(hwnd, &store.settings.general.icon, &tray::tip(0, 0, false));
    if instance::electron_pebble_runs() {
        tray::notice(hwnd, "Pebble is running too", "Pebble Native and Pebble both sit at the top of the screen. Quit one of them from its tray icon.");
    }
    let hwnd_bits = hwnd.0 as usize; // HWND isn't Send; the watcher only posts to it
    updates::start(hwnd, WM_UPDATE, installed(), store.settings.general.updates, VERSION);
    store.watch(move || unsafe { let _ = PostMessageW(Some(HWND(hwnd_bits as *mut _)), WM_SETTINGS, WPARAM(0), LPARAM(0)); });

    let island = Island::new(store.settings.clone(), store.theme.clone(), w as f32 / scale);
    let agents = Agents::start(&dir, &store.settings, hwnd);
    let a11y = A11y::new(hwnd, &island.a11y(), scale, move |id| unsafe {
        let _ = PostMessageW(Some(HWND(hwnd_bits as *mut _)), WM_A11Y, WPARAM(id as usize), LPARAM(0));
    });
    let seed = (Instant::now().elapsed().as_nanos() as u32) ^ std::process::id().wrapping_mul(2_654_435_761) | 1;
    APP.with(|cell| {
        let today = day::Today::start(&dir);
        let chat = chatapps::start(&dir, &store.settings.chat_apps.desktop);
        let mut app = App { gfx, win, island, store, a11y, scale, t0: Instant::now(), last: 0.0, anim: false, seed, agents, prev_fg: None, tracking: false, today, calm: None, talk: talk::Talk::new(&dir), pc: pc::Pc::new(), connectors: connectors::start(&dir), pip: pip::Pip::start(&dir), prefs: settings::Prefs::default(), phone: phone::Phone::default(), chat };
        app.prefs.port = app.agents.install().port as i64;
        // Start with Windows follows what is saved (the installer or another copy may have changed the Run key)
        if pebble_win::startup::is_on() != app.store.settings.general.start_with_windows && let Err(e) = pebble_win::startup::set(app.store.settings.general.start_with_windows) {
            warn!("startup", "{e}");
        }
        app.connectors_context();
        app.present();
        app.schedule_blink();
        app.bind_shortcuts();
        app.push_state();
        app.push_day();
        app.push_pip();
        app.push_chat();
        app.kick();
        if settings_arg.is_some() { app.settings_open(settings_tab); }
        if welcome_arg || !app.store.settings.general.welcomed { app.welcome_open(); }
        app.whats_new_after_update();
        *cell.borrow_mut() = Some(app);
    });

    // the clipboard list and snips, files dragged in, and the day's second
    if let Err(e) = pebble_shell::clipwatch::listen(hwnd) { warn!("clipboard", "not watched: {e}"); }
    if let Err(e) = pebble_shell::drop::register(hwnd, day::WM_DROP) { warn!("shelf", "files can't be dropped: {e}"); }
    unsafe { SetTimer(Some(hwnd), T_DAY, 1000, None); SetTimer(Some(hwnd), T_PC, 400, None); }

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    APP.with(|cell| if let Some(mut app) = cell.borrow_mut().take() { app.agents.close(); app.today.save(); });
    info!("app", "quit");
    // Everything is saved. Returning would run Windows' process exit, where releasing a COM/WinRT object kept in a
    // static can hang under the loader lock (seen live: one thread left, the process never ended), so end it here.
    unsafe { let _ = windows::Win32::System::Threading::TerminateProcess(windows::Win32::System::Threading::GetCurrentProcess(), 0); }
    Ok(())
}
