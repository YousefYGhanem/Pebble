// Pebble Native (beta): Pebble rebuilt in native Rust. One process: the island window, the tray, and (from M1)
// the agent hub, hooks, CLI and MCP server.
//
//   PebbleNative.exe                 start (or tell the running one to open its island)
//   PebbleNative.exe --quit          quit the running one
//   PebbleNative.exe --settings[=tab] open Settings (on a section: general, island, look, pip, …)
//   PebbleNative.exe --welcome       the welcome tour (it also opens by itself on the first start)
//   PebbleNative.exe --after <pid>   start once that process has ended (Restart)
//   PebbleNative.exe --shots <dir> [language]   every view as a PNG, at 2x, for each built-in theme (in another
//                                                 language: the default theme only)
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
mod msstore;
mod pc;
mod pip;
mod frames;
mod scenes;
mod screens;
mod phone;
mod settings;
mod updates;
mod talk;
mod voice;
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
const T_BLINK: usize = 2;
/// a turn's timer shows seconds: a frame each second
const T_TICK: usize = 3;
/// toasts and checks that wait a moment (agents.rs)
const T_LATER: usize = 4;
/// the day's reminders, timers and checks: once a second
const T_DAY: usize = 5;
/// peeks, game mode and the rest level, every 400 ms
const T_PC: usize = 6;
/// voice typing: have you stopped talking? (talk.rs)
const T_VOICE: usize = 7;
/// the box gets the keyboard back after what you said was sent
const T_VOICE_END: usize = 8;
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
/// a second launch plays a test scene (wparam: its index + 1, 0 = off)
const WM_SCENE: u32 = WM_APP + 10;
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
    /// something changed since the island was last drawn
    dirty: bool,
    /// when `kept` was drawn without Pip and the wave (None: it holds something else)
    still: Option<f32>,
    /// the island as last drawn, without the light that runs round it
    kept: Vec<u8>,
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
    /// test mode: the scene playing (the real sessions and day wait)
    scene: Option<String>,
    /// the settings and theme last applied: a reload that finds them the same (our own save, seen again by the
    /// file watcher) does nothing; shortcuts are registered again only when General changed
    applied: (pebble_core::settings::Settings, pebble_core::theme::Theme),
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

impl App {
    fn now(&self) -> f32 { self.t0.elapsed().as_secs_f32() }

    fn present(&mut self) {
        let (island, scale, gfx) = (&mut self.island, self.scale, &self.gfx);
        let rows = island.reach().map_or(u32::MAX, |y| (y * scale).ceil() as u32);
        if let Err(e) = self.win.surface.reach(rows) { warn!("island", "the rows to draw: {e}"); }
        let apart = island.apart(island.now());
        if let Err(e) = self.win.surface.draw(gfx, scale, |c| if apart { island.render_still(c) } else { island.render(c) }) { warn!("island", "a frame failed: {e}"); }
        self.dirty = false;
        self.still = apart.then(|| self.island.now());
        if apart {
            self.win.surface.keep(self.win.surface.rows(), &mut self.kept);
            return self.present_apart()
        }
        if self.island.lapping() {
            self.win.surface.keep(((self.island.bottom() + 2.0) * scale).ceil() as u32, &mut self.kept);
            return self.present_lap()
        }
        if self.win.present() { log_first_frame(); }
    }

    /// Only Pip or the sound wave moved: they go on top of the island as last drawn without them.
    fn present_apart(&mut self) {
        let (island, scale, gfx) = (&mut self.island, self.scale, &self.gfx);
        self.win.surface.restore(&self.kept);
        let done = match island.draw_moving_onto(gfx, &mut self.win.surface, scale) {
            Ok(false) => self.win.surface.overlay(gfx, scale, &self.kept, |c| island.draw_moving(c)),
            r => r.map(|_| ()),
        };
        if let Err(e) = done { warn!("island", "a frame failed: {e}"); }
        self.island.draw_lap(&mut self.win.surface, self.scale); // (none unless someone works)
        if self.win.present() { log_first_frame(); }
    }

    /// The light that runs round the edge moved, nothing else: it goes on top of the island as last drawn.
    fn present_lap(&mut self) {
        self.win.surface.restore(&self.kept);
        self.island.draw_lap(&mut self.win.surface, self.scale);
        if self.win.present() { log_first_frame(); }
    }

    /// What the island asked for since the last look.
    fn effects(&mut self) {
        for e in self.island.take_effects() {
            match e {
                Effect::TakeKeyboard => self.take_keyboard(),
                Effect::Release => self.release_keyboard(),
                Effect::Gone if self.scene.is_some() => self.island.hello(),
                Effect::Gone => unsafe { let _ = PostMessageW(Some(self.win.hwnd), WM_GONE, WPARAM(0), LPARAM(0)); },
                Effect::Do(d) => self.day_do(d),
                Effect::Chirp(k) => if self.store.settings.features.sound { pebble_win::sound::play_chirp(k, 1.0); },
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
        // all let go first, so two can swap their keys
        for id in [hotkeys::TOGGLE, hotkeys::TUCK, hotkeys::ALLOW, hotkeys::DENY, hotkeys::MIC, hotkeys::BUDDY, hotkeys::VOICE, hotkeys::QUICK, hotkeys::STRIP] { hotkeys::bind(self.win.hwnd, id, ""); }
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
        self.dirty = true;
        if !self.anim {
            self.anim = true;
            self.last = self.now();
            frames::start(self.win.hwnd);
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
        let now = (self.store.settings.clone(), self.store.theme.clone());
        if now == self.applied { return self.settings_push() }
        let shortcuts = now.0.general != self.applied.0.general;
        let chat = now.0.chat != self.applied.0.chat;
        let lyrics = |s: &pebble_core::settings::Settings| s.music.enabled && s.music.lyrics;
        let lyrics = lyrics(&now.0) && !lyrics(&self.applied.0);
        self.applied = now;
        self.island.set_theme(self.store.settings.clone(), self.store.theme.clone());
        self.place();
        updates::set_on(self.store.settings.general.updates);
        self.agents.apply(&self.store.settings);
        self.chat.follow_desktop(&self.store.settings.chat_apps.desktop);
        if shortcuts { self.bind_shortcuts(); }
        if shortcuts || chat { self.push_chat(); } // (the language is in general too)
        if lyrics { self.lyrics_now(); }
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
        self.scene = None; // (the goodbye scene comes back, quitting does not)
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
    // and no Run value left pointing at an exe that is about to be deleted
    // (the Store version's startup task goes with its package)
    if !store::is_store() && let Err(e) = pebble_win::startup::set(false) { eprintln!("start with Windows: {e}"); }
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
    if msg == frames::WM_FRAME { frames::taken(); }
    // the tray menu runs its own message loop: it opens after the app is let go, or what arrives meanwhile
    // (clipboard copies, hotkeys, settings reloads) would find the app busy and be dropped
    let mut menu = None;
    let handled = APP.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else { return false };
        let Some(app) = slot.as_mut() else { return false };
        let now = app.now();
        match msg {
            frames::WM_FRAME => {
                let dt = (now - app.last).min(0.05);
                app.last = now;
                app.island.day.level = day::level();
                let (moved, apart) = (app.island.animating(now), app.island.apart(now));
                app.island.step(dt, now, pebble_core::time::now_ms());
                app.effects();
                let lapping = app.island.lapping();
                // the words of a song light up as they are sung: those ten times a second
                let still = app.still.is_some_and(|at| !app.island.words() || now - at < 0.1);
                if !app.dirty && apart && still && app.island.apart(now) { app.present_apart(); }
                else if app.dirty || moved || app.still.is_some() || app.island.animating(now) || !lapping { app.present(); } // (still: what is kept has no Pip)
                else { app.present_lap(); }
                frames::slow(!app.island.moving(now) && !lapping);
                // hidden (full-screen game) or nothing moving: no frames until something kicks them again
                if !(app.island.animating(now) || lapping) || !unsafe { IsWindowVisible(app.win.hwnd) }.as_bool() {
                    app.anim = false;
                    frames::stop();
                    app.a11y.update(&app.island.a11y(), app.island.a11y_focus(), app.scale); // where things came to rest
                }
            }
            WM_TIMER if wp.0 == T_TICK => {
                app.island.step(0.0, now, pebble_core::time::now_ms());
                app.present();
                // a finished task's bigger line goes back by itself: that is a move, then the timer has nothing to tell
                if app.island.animating(now) { app.kick(); }
                if !app.island.ticking() { unsafe { let _ = KillTimer(Some(app.win.hwnd), T_TICK); } }
            }
            WM_TIMER if wp.0 == T_LATER => { app.run_later(); app.changed(); }
            WM_TIMER if wp.0 == T_DAY => app.day_tick(),
            WM_TIMER if wp.0 == T_PC => app.pc_tick(),
            WM_TIMER if wp.0 == T_VOICE => app.voice_tick(),
            WM_TIMER if wp.0 == T_VOICE_END => app.voice_end(),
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
            WM_SCENE => app.play_scene(wp.0.checked_sub(1).and_then(|i| scenes::SCENES.get(i)).map(|(id, _)| id.to_string())),
            WM_OPEN_SETTINGS => app.settings_open(wp.0.checked_sub(1).and_then(|i| pebble_settings::Tab::ALL.get(i).copied())),
            WM_CLOSE => app.quit(),
            agents::WM_MSG => app.drain(),
            WM_HOTKEY => match wp.0 as i32 {
                hotkeys::TOGGLE => { app.toggle(); if app.island.open { app.island.focus_first(); app.take_keyboard(); } }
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
                    if wp.0 as i32 == hotkeys::VOICE { app.chat_do(pebble_island::day::Do::ChatDictate); }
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
            m if m == tray::taskbar_created() => app.tray_again(),
            WM_SETTINGCHANGE if wp.0 == SPI_SETHIGHCONTRAST.0 as usize => app.retheme(),
            // the taskbar moved, resized or hides itself now: the island goes back to the top of the work area
            WM_SETTINGCHANGE if wp.0 == SPI_SETWORKAREA.0 as usize => { app.place(); app.kick(); }
            WM_SETTINGCHANGE => {
                app.island.refresh_system_motion();
                // light or dark mode changed ("auto" theme follows it); other changes don't touch the theme
                let what = if lp.0 == 0 { String::new() } else { unsafe { windows::core::PCWSTR(lp.0 as *const u16).to_string() }.unwrap_or_default() };
                if what == "ImmersiveColorSet" { app.retheme() } else { app.kick() }
            }
            WM_POWERBROADCAST if wp.0 == PBT_APMRESUMEAUTOMATIC as usize => app.resumed(),
            // Windows is shutting down or signing out: the process may end without the message loop finishing
            WM_ENDSESSION if wp.0 != 0 => { app.island.flush_note(); app.changed(); app.today.save(); app.agents.close(); }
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
                WM_CONTEXTMENU | WM_RBUTTONUP => menu = Some((updates::ready(), app.island.tucked, app.store.settings.features.toasts, app.store.settings.features.sound)),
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
                if msg == WM_KEYDOWN { app.voice_key(wp.0 as u16, (lp.0 >> 16) as u8); }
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
    if let Some((update, tucked, toasts, sound)) = menu { tray::menu(hwnd, update.as_deref(), tucked, toasts, sound); }
    if handled { LRESULT(0) } else { unsafe { DefWindowProcW(hwnd, msg, wp, lp) } }
}

/// Every view as a PNG at 2x, for each built-in theme: `<dir>/<theme>-<view>.png`. The scenes are made up and fixed
/// (the clock in the header shows this PC's local time of a fixed moment).
fn shots(dir: &std::path::Path, language: &str) -> Result<()> {
    pebble_core::i18n::set_language(language);
    use pebble_state::Session;
    let _ = std::fs::create_dir_all(dir);
    let gfx = Gfx::new()?;
    let mut settings = pebble_core::settings::Settings::default();
    settings.general.language = language.into();
    settings.general.tips_seen = ["ask", "tuck", "drop"].map(String::from).into(); // no first-day tips over the pages
    let themes = pebble_core::theme::BUILT_IN.iter().filter(|(id, _)| language == "en" || *id == "default");
    settings.pip.outfit = "none".into(); // the same shots whatever the date (no seasonal hat on the website all year)
    let w = view::window_width(&settings);
    let now = 1_796_385_600_000; // 2026-12-04 12:00 UTC
    let (running, permission, question, usage, day) = (scenes::running(now), scenes::permission(now), scenes::question(now), scenes::usage(now), scenes::day(now));
    use pebble_island::day::{self as d, PageId};
    let pages = [("home", PageId::Home), ("widgets", PageId::Widgets), ("music", PageId::Music), ("files", PageId::Files), ("clipboard", PageId::Clipboard), ("notes", PageId::Notes), ("focus", PageId::Focus)];
    let views: [(&str, Vec<Session>, bool, &str); 9] = [
        ("resting", vec![], false, ""),
        ("peek", vec![], false, "peek"),
        ("done", vec![Session { status: pebble_state::Status::Done, detail: "Finished".into(), at: now - 2_000, ..running.clone() }], false, ""),
        ("medium", vec![running.clone()], false, ""),
        ("ask", vec![permission.clone(), running.clone()], false, ""),
        ("open", vec![running.clone()], true, ""),
        ("open-permission", vec![permission], true, ""),
        ("open-question", vec![question], true, ""),
        ("open-usage", vec![running], true, "usage"),
    ];
    let mut surface = pebble_ui::Surface::new(&gfx, (w * 2.0) as u32, (view::WINDOW_HEIGHT * 2.0) as u32)?;
    for (id, _) in themes.clone() {
        for (name, sessions, open, tab) in &views {
            let mut island = Island::new(settings.clone(), pebble_core::theme::built_in(id).unwrap(), w);
            island.set_state(sessions.clone(), usage.clone(), vec![], now);
            island.open = *open;
            if *open { island.open_page(PageId::Agents); } // the open views show the agent's page (Home is the default now)
            if *tab == "usage" { island.page.toggle_usage(); }
            if *tab == "peek" { island.set_day(d::Day { media: None, focus: None, ..day.clone() }); }
            island.step(0.0, 10.0, now);
            if *tab == "peek" { island.settle(); island.mouse_move(Some((w / 2.0, 12.0))); }
            // the content's height is measured while drawing: settle, draw, settle again
            for _ in 0..2 { island.settle(); surface.draw(&gfx, 2.0, |c| island.render(c))?; island.draw_lap(&mut surface, 2.0); }
            island.settle();
            surface.draw(&gfx, 2.0, |c| island.render(c))?; island.draw_lap(&mut surface, 2.0);
            surface.save_png(&dir.join(format!("{id}-{name}.png"))).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        }
        for (name, page) in pages {
            let mut island = Island::new(settings.clone(), pebble_core::theme::built_in(id).unwrap(), w);
            island.set_state(vec![], usage.clone(), vec![], now);
            island.set_day(day.clone());
            island.open_page(page);
            island.step(0.0, 10.0, now);
            for _ in 0..2 { island.settle(); surface.draw(&gfx, 2.0, |c| island.render(c))?; island.draw_lap(&mut surface, 2.0); }
            island.settle();
            surface.draw(&gfx, 2.0, |c| island.render(c))?; island.draw_lap(&mut surface, 2.0);
            surface.save_png(&dir.join(format!("{id}-page-{name}.png"))).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        }
        // the bars half way and full, a day pointed at, a button that asks "Sure?"
        for (name, scene, after, press) in [("usage-fills", "page-usage", 0.25, ""), ("usage", "page-usage", 2.0, ""), ("week-rises", "page-week", 0.15, ""), ("week", "page-week", 2.0, ""), ("week-day", "page-week", 2.0, "day"), ("actions", "page-actions", 2.0, ""), ("actions-sure", "page-actions", 2.0, "sure")] {
            use pebble_island::ui::Action;
            let mut island = Island::new(settings.clone(), pebble_core::theme::built_in(id).unwrap(), w);
            scenes::play(&mut island, scene, now);
            island.step(0.0, 10.0, now);
            for _ in 0..2 { island.settle(); surface.draw(&gfx, 2.0, |c| island.render(c))?; island.draw_lap(&mut surface, 2.0); }
            island.step(0.0, 10.0 + after, now);
            island.settle();
            let at = island.hits.iter().find(|h| match press { "day" => h.action == Action::View(d::View::WeekDay(2)), "sure" => matches!(h.action, Action::Do(d::Do::WidgetAct { .. })), _ => false }).map(|h| (h.frame.x + h.frame.w / 2.0, h.frame.y + h.frame.h / 2.0));
            if let Some((x, y)) = at { island.mouse_move(Some((x, y))); if press == "sure" { island.click(&gfx, x, y, false, false); island.step(0.0, 11.0 + after, now); island.settle(); } }
            surface.draw(&gfx, 2.0, |c| island.render(c))?; island.draw_lap(&mut surface, 2.0);
            surface.save_png(&dir.join(format!("{id}-page-{name}.png"))).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        }
        // Pip's page: empty, a conversation (Markdown, a window seen, reading aloud), an instant answer, no key
        use pebble_island::chat::{Chat, Did, Instant as Quick, Message};
        let talk = Chat {
            name: "Pip".into(), provider: "Free AI".into(), ready: true, speaking: Some(2),
            look: Some(("main.rs - pebble - Visual Studio Code".into(), "Code.exe".into())),
            messages: vec![
                Message { id: 1, user: true, text: "Why does this test fail?".into(), look: Some("main.rs - pebble - Visual Studio Code".into()), acts: vec![] },
                Message { id: 2, user: false, text: "## The cause
The test expects **3 rounds**, but `ROUNDS` is 4:
1. the counter starts at *zero*
2. the last round is a long break
   - so it counts once more
```
assert_eq!(round, ROUNDS - 1);
```
Change the test, not the timer.".into(), look: None, acts: vec![] },
            ],
            ..Default::default()
        };
        let chats = [
            ("chat", Chat { messages: vec![], look: None, ..talk.clone() }),
            ("chat-talk", talk.clone()),
            ("chat-thinks", Chat { look: None, speaking: None, busy: true, messages: vec![Message { id: 1, user: true, text: "What should I do before my 10 o’clock review?".into(), look: None, acts: vec![] }], ..talk.clone() }),
            ("chat-acts", Chat { look: None, speaking: None, messages: vec![
                Message { id: 1, user: true, text: "Pasta timer for 10 minutes, remind me to call Sam at six, and stop the tea timer".into(), look: None, acts: vec![] },
                Message { id: 2, user: false, text: "The timer runs and the reminder is set.".into(), look: None, acts: vec![
                    Did { id: 1, text: "Timer: pasta, 10:00".into(), done: true, undo: true, ..Did::default() },
                    Did { id: 2, text: "Reminder: Call Sam, 18:00".into(), note: "undone".into(), ..Did::default() },
                    Did { id: 3, text: "Stop the timer: tea".into(), waiting: true, ..Did::default() }] }], busy: true, ..talk.clone() }),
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
            for _ in 0..2 { island.settle(); surface.draw(&gfx, 2.0, |c| island.render(c))?; island.draw_lap(&mut surface, 2.0); }
            island.step(0.0, 11.0, now); // the words have landed
            island.settle();
            surface.draw(&gfx, 2.0, |c| island.render(c))?; island.draw_lap(&mut surface, 2.0);
            surface.save_png(&dir.join(format!("{id}-page-{name}.png"))).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        }
        let lines = [
            ("line-music", d::Day { focus: None, ..day.clone() }),
            ("line-focus", d::Day { media: None, ..day.clone() }),
            ("line-activity", d::Day { media: None, focus: None, widgets: scenes::activities(), ..day.clone() }),
            ("line-strip", d::Day { strip: true, ..day.clone() }),
            ("line-split", d::Day { focus: None, ..day.clone() }),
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
        surface.draw(&gfx, 2.0, |c| island.render(c))?; island.draw_lap(&mut surface, 2.0);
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
        surface.draw(&gfx, 2.0, |c| island.render(c))?; island.draw_lap(&mut surface, 2.0);
        surface.save_png(&dir.join(format!("{id}-resting-pip.png"))).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        for (name, dd) in lines {
            let mut island = Island::new(settings.clone(), pebble_core::theme::built_in(id).unwrap(), w);
            island.set_state(if name == "line-split" { vec![scenes::running(now)] } else { vec![] }, usage.clone(), vec![], now);
            island.set_day(dd);
            island.step(0.0, 10.0, now);
            island.settle();
            surface.draw(&gfx, 2.0, |c| island.render(c))?; island.draw_lap(&mut surface, 2.0);
            surface.save_png(&dir.join(format!("{id}-{name}.png"))).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        }
    }
    // Settings' sections, the welcome tour and the gallery (default theme, 1x)
    let view = pebble_settings::View { version: format!("{VERSION} (beta)"), settings, ..Default::default() };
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

/// An unpaired quote mark in PATH (some installers leave one) hides every folder after it from cmd, and so `claude`.
fn mended_path(p: &str) -> Option<String> { (p.matches('"').count() % 2 == 1).then(|| p.replace('"', "")) }

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // our own copy only: what Pebble starts inherits it. SAFETY: no other thread runs yet
    if let Some(p) = std::env::var("PATH").ok().and_then(|p| mended_path(&p)) { unsafe { std::env::set_var("PATH", p); } }
    if matches!(args.first().map(String::as_str), Some("notify" | "ask" | "cli" | "--version")) { attach_console(); }
    // hooks, the CLI and the MCP server: the same exe, run by agents and scripts
    if let Some(code) = pebble_hub::cli::run(&args) {
        msstore::clean_if_removed(uninstall_hooks);
        std::process::exit(code)
    }
    match args.first().map(String::as_str) {
        Some("--version") => { println!("{VERSION}"); return Ok(()) }
        Some("--shots") => return shots(std::path::Path::new(args.get(1).map_or("shots", String::as_str)), args.get(2).map_or("en", String::as_str)),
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
    // --scene=name plays a test scene, --scene=off ends it
    let scene_arg = args.iter().find_map(|a| a.strip_prefix("--scene=")).map(|s| scenes::SCENES.iter().position(|(id, _)| *id == s).map_or(0, |i| i + 1));
    let Some(_lock) = instance::claim() else {
        if let Some(h) = instance::running() {
            match &settings_arg {
                _ if welcome_arg => instance::tell_with(h, WM_OPEN_SETTINGS, WELCOME),
                _ if scene_arg.is_some() => instance::tell_with(h, WM_SCENE, scene_arg.unwrap_or(0)),
                Some(_) => instance::tell_with(h, WM_OPEN_SETTINGS, settings_tab.and_then(|t| pebble_settings::Tab::ALL.iter().position(|x| *x == t)).map_or(0, |i| i + 1)),
                None => instance::tell(h, WM_SHOW),
            }
        }
        return Ok(());
    };
    if instance::other_version_runs() {
        pebble_core::i18n::set_language(pebble_core::i18n::language_for(&pebble_core::i18n::windows_languages()));
        unsafe { MessageBoxW(None, &windows::core::HSTRING::from(pebble_core::t("nat.otherRuns", &[])), w!("Pebble Native"), MB_OK | MB_ICONINFORMATION); }
        return Ok(());
    }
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
        // (the Store version has its package's id already)
        if store::is_store() { pebble_win::package::come_back_after_update(); }
        else { let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(&windows::core::HSTRING::from(agents::app_id())); }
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
    instance::mark(hwnd);
    let hwnd_bits = hwnd.0 as usize; // HWND isn't Send; the watcher only posts to it
    // the tray waits on Explorer (about 240 ms measured): it comes up beside the first frame, not before it
    let tray_icon = store.settings.general.icon.clone();
    let _ = std::thread::Builder::new().name("tray".into()).spawn(move || {
        let hwnd = HWND(hwnd_bits as *mut _);
        tray::taskbar_created();
        tray::add(hwnd, &tray_icon, &tray::tip(0, 0, false));
        if instance::electron_pebble_runs() {
            tray::notice(hwnd, &pebble_core::t("nat.both", &[]), &pebble_core::t("nat.bothBody", &[]));
        }
    });
    updates::start(hwnd, WM_UPDATE, installed(), store.settings.general.updates, VERSION);
    // only the installed copy: a build from the source tree would point your terminals at itself
    if installed() || store::is_store() {
        let min = store.settings.terminals.min_seconds.clamp(1, 3600) as u32;
        let _ = std::thread::Builder::new().name("terminals".into()).spawn(move || {
            use pebble_agents::terminals as tm;
            let (docs, exe) = (settings::documents(), msstore::hook_exe());
            for sh in tm::shells(&docs) {
                match tm::refresh(sh, &exe, min, &tm::profile_file(sh, &docs)) {
                    Ok(true) => info!("terminals", "{sh:?}: written again for this copy"),
                    Ok(false) => {}
                    Err(e) => warn!("terminals", "{sh:?}: {e}"),
                }
            }
        });
    }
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
        let applied = (store.settings.clone(), store.theme.clone());
        let mut app = App { gfx, win, island, store, a11y, scale, t0: Instant::now(), last: 0.0, anim: false, dirty: true, still: None, kept: vec![], seed, agents, prev_fg: None, tracking: false, today, calm: None, talk: talk::Talk::new(&dir), pc: pc::Pc::new(), connectors: connectors::start(&dir), pip: pip::Pip::start(&dir), prefs: settings::Prefs::default(), phone: phone::Phone::default(), chat, scene: None, applied };
        app.prefs.port = app.agents.install().port as i64;
        // Start with Windows follows what is saved (the installer or another copy may have changed the Run key)
        // (only when the value is this exe's or missing: a copy with another data folder never rewrites another's)
        if store::is_store() {
            // you may have switched it in Windows' own settings: that is what counts there
            let on = pebble_win::startup::is_on();
            if on != app.store.settings.general.start_with_windows && let Err(e) = app.store.update(&serde_json::json!({ "general": { "startWithWindows": on } })) { warn!("startup", "{e}"); }
        } else if pebble_win::startup::is_on() != app.store.settings.general.start_with_windows && pebble_win::startup::ours_or_none() && let Err(e) = pebble_win::startup::set(app.store.settings.general.start_with_windows) {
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
        if let Some(i) = scene_arg { app.play_scene(i.checked_sub(1).and_then(|i| scenes::SCENES.get(i)).map(|(id, _)| id.to_string())); }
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

#[cfg(test)]
mod path_tests {
    #[test]
    fn only_an_unpaired_quote_is_taken_out() {
        assert_eq!(super::mended_path(r#"C:\a;C:\b";C:\c"#).as_deref(), Some(r"C:\a;C:\b;C:\c"));
        assert_eq!(super::mended_path(r#"C:\a;"C:\b;x";C:\c"#), None);
        assert_eq!(super::mended_path(r"C:\a"), None);
    }
}
