// Pebble Native (experimental): Pebble rebuilt in native Rust. One process: the island window, the tray, and (from M1)
// the agent hub, hooks, CLI and MCP server.
//
//   PebbleNative.exe                 start (or tell the running one to open its island)
//   PebbleNative.exe --quit          quit the running one
//   PebbleNative.exe --shots <dir>   every view as a PNG, at 2x, for each built-in theme
//   PebbleNative.exe --field-test    a window with one text field (typing, emoji, IMEs)
//   PebbleNative.exe --version
#![windows_subsystem = "windows"]
mod devtools;
mod instance;
mod tray;

use pebble_core::store::{self, Store};
use pebble_core::{info, warn};
use pebble_island::view::{self, Island};
use pebble_ui::a11y::A11y;
use pebble_ui::gfx::Gfx;
use pebble_ui::layered::Layered;
use std::cell::RefCell;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const T_ANIM: usize = 1;
const T_BLINK: usize = 2;
/// a second launch asks the running one to open its island
const WM_SHOW: u32 = WM_APP + 2;
/// settings.json or a theme changed on disk
const WM_SETTINGS: u32 = WM_APP + 3;
/// a screen reader pressed an item (wparam: its id)
const WM_A11Y: u32 = WM_APP + 4;
/// an update is downloaded and verified (the updater thread)
const WM_UPDATE: u32 = WM_APP + 5;
/// how often to look for updates
const UPDATE_EVERY: std::time::Duration = std::time::Duration::from_secs(6 * 3600);

/// The downloaded, verified update waiting for a restart: (version, installer).
static UPDATE: std::sync::Mutex<Option<(String, std::path::PathBuf)>> = std::sync::Mutex::new(None);

/// An installed copy (the installer puts it in %LOCALAPPDATA%\Programs\Pebble Native) updates itself; a build run
/// from the source tree doesn't.
fn installed() -> bool {
    let exe = std::env::current_exe().unwrap_or_default();
    std::env::var_os("LOCALAPPDATA").is_some_and(|l| exe.starts_with(std::path::Path::new(&l).join("Programs").join("Pebble Native")))
}

/// Looks for a newer pre-release now and then; downloads and verifies it, then tells the window.
fn watch_updates(hwnd_bits: usize) {
    let _ = std::thread::Builder::new().name("updates".into()).spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(10)); // let the app settle first
        match pebble_update::latest(VERSION) {
            Ok(Some(r)) => match pebble_update::download(&r, &std::env::temp_dir().join("PebbleNative-update"), |_, _| {}) {
                Ok(installer) => {
                    info!("update", "{} downloaded and verified", r.version);
                    *UPDATE.lock().unwrap() = Some((r.version, installer));
                    unsafe { let _ = PostMessageW(Some(HWND(hwnd_bits as *mut _)), WM_UPDATE, WPARAM(0), LPARAM(0)); }
                    return;
                }
                Err(e) => warn!("update", "{} not installed: {e}", r.version),
            },
            Ok(None) => {}
            Err(e) => warn!("update", "could not check: {e}"),
        }
        std::thread::sleep(UPDATE_EVERY);
    });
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
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

impl App {
    fn now(&self) -> f32 { self.t0.elapsed().as_secs_f32() }

    fn present(&mut self) {
        let now = self.now();
        let (island, scale, gfx) = (&self.island, self.scale, &self.gfx);
        let w = self.win.surface.width as f32 / scale;
        if let Err(e) = self.win.surface.draw(gfx, scale, |c| island.render(c, w, now)) { warn!("island", "a frame failed: {e}"); }
        if self.win.present() { log_first_frame(); }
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
        self.kick();
        let w = self.win.surface.width as f32 / self.scale;
        self.a11y.update(&self.island.a11y(w), view::A11Y_ISLAND, self.scale);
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
        self.island.settings = self.store.settings.clone();
        self.island.theme = self.store.theme.clone();
        self.kick();
    }
}

/// Where the island window goes: the top centre of the main screen, and that screen's scale.
fn placement(width_app: f32) -> (POINT, f32, u32, u32) {
    unsafe {
        let mon = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let s = dx as f32 / 96.0;
        let (w, h) = ((width_app * s).round() as u32, (view::WINDOW_HEIGHT * s).round() as u32);
        let r = mi.rcMonitor;
        (POINT { x: r.left + (r.right - r.left - w as i32) / 2, y: r.top }, s, w, h)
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
        WM_CLOSE => { unsafe { let _ = DestroyWindow(hwnd); } return LRESULT(0) }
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
                app.island.step(dt);
                app.present();
                if !app.island.animating(now) { app.anim = false; unsafe { let _ = KillTimer(Some(hwnd), T_ANIM); } }
            }
            WM_TIMER if wp.0 == T_BLINK => {
                app.island.blink_at = now;
                app.island.wink = app.random() % 6 == 0;
                app.kick();
                app.schedule_blink();
            }
            WM_LBUTTONUP | WM_SHOW => app.toggle(),
            WM_A11Y if wp.0 as u64 == view::A11Y_ISLAND => app.toggle(),
            WM_SETTINGS => app.reload(),
            WM_UPDATE => if let Some((v, _)) = UPDATE.lock().unwrap().as_ref() {
                tray::notice(hwnd, "Pebble Native", &pebble_core::t("m.tray.update", &[("version", v)]));
            },
            tray::WM_TRAY => match (lp.0 & 0xffff) as u32 {
                WM_LBUTTONUP => app.toggle(),
                WM_CONTEXTMENU | WM_RBUTTONUP => tray::menu(hwnd, UPDATE.lock().unwrap().as_ref().map(|u| u.0.as_str())),
                _ => {}
            },
            WM_COMMAND => match wp.0 & 0xffff {
                tray::OPEN => app.toggle(),
                tray::ISSUE => unsafe {
                    ShellExecuteW(None, w!("open"), w!("https://github.com/YousefYGhanem/Pebble/issues/new?labels=native"), None, None, SW_SHOWNORMAL);
                },
                tray::QUIT => unsafe { let _ = DestroyWindow(hwnd); },
                tray::UPDATE => {
                    if let Some((_, installer)) = UPDATE.lock().unwrap().take() {
                        match pebble_update::install_on_quit(&installer) {
                            Ok(()) => unsafe { let _ = DestroyWindow(hwnd); },
                            Err(e) => warn!("update", "could not start the installer: {e}"),
                        }
                    }
                }
                _ => {}
            },
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                let (pos, scale, w, h) = placement(view::window_width(&app.island.settings));
                app.scale = scale;
                if let Err(e) = app.win.resize(&app.gfx, pos, w, h) { warn!("island", "could not resize: {e}"); }
                app.present();
            }
            _ => return false,
        }
        true
    });
    if handled { LRESULT(0) } else { unsafe { DefWindowProcW(hwnd, msg, wp, lp) } }
}

/// Every view as a PNG at 2x, for each built-in theme: `<dir>/<theme>-<view>.png`.
fn shots(dir: &std::path::Path) -> Result<()> {
    let _ = std::fs::create_dir_all(dir);
    let gfx = Gfx::new()?;
    let settings = pebble_core::settings::Settings::default();
    let w = view::window_width(&settings);
    let mut surface = pebble_ui::Surface::new(&gfx, (w * 2.0) as u32, 400)?;
    for (id, _) in pebble_core::theme::BUILT_IN {
        let mut island = Island::new(settings.clone(), pebble_core::theme::built_in(id).unwrap());
        for name in ["resting", "open"] {
            if name == "open" { island.toggle(); for _ in 0..240 { island.step(1.0 / 60.0); } }
            surface.draw(&gfx, 2.0, |c| island.render(c, w, 10.0))?;
            surface.save_png(&dir.join(format!("{id}-{name}.png"))).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version") => { println!("{VERSION}"); return Ok(()) }
        Some("--shots") => return shots(std::path::Path::new(args.get(1).map_or("shots", String::as_str))),
        Some("--field-test") => return devtools::field_test(),
        Some("--quit") => { if let Some(h) = instance::running() { instance::tell(h, WM_CLOSE) } return Ok(()) }
        _ => {}
    }
    let Some(_lock) = instance::claim() else {
        if let Some(h) = instance::running() { instance::tell(h, WM_SHOW) }
        return Ok(());
    };
    let dir = store::data_dir();
    pebble_core::log::init(&dir.join("logs"));
    info!("app", "Pebble Native {VERSION} starting");
    let store = Store::open(&dir).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))?;

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Windows groups the taskbar and toasts by this id; the Start-menu shortcut carries the same one (M1)
        let _ = windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(w!("dev.pebble.native"));
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wndproc), hInstance: instance.into(), lpszClassName: instance::CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default()
        });
    }
    let gfx = Gfx::new()?;
    let (pos, scale, w, h) = placement(view::window_width(&store.settings));
    let win = Layered::new(&gfx, instance::CLASS, w!("Pebble Native"), pos, w, h)?;
    let hwnd = win.hwnd;
    tray::add(hwnd, &store.settings.general.icon, "Pebble Native (experimental)");
    if instance::electron_pebble_runs() {
        tray::notice(hwnd, "Pebble is running too", "Pebble Native and Pebble both sit at the top of the screen. Quit one of them from its tray icon.");
    }
    let hwnd_bits = hwnd.0 as usize; // HWND isn't Send; the watcher only posts to it
    if store.settings.general.updates && installed() { watch_updates(hwnd_bits); }
    store.watch(move || unsafe { let _ = PostMessageW(Some(HWND(hwnd_bits as *mut _)), WM_SETTINGS, WPARAM(0), LPARAM(0)); });

    let island = Island::new(store.settings.clone(), store.theme.clone());
    let a11y = A11y::new(hwnd, &island.a11y(w as f32 / scale), scale, move |id| unsafe {
        let _ = PostMessageW(Some(HWND(hwnd_bits as *mut _)), WM_A11Y, WPARAM(id as usize), LPARAM(0));
    });
    let seed = (Instant::now().elapsed().as_nanos() as u32) ^ std::process::id().wrapping_mul(2_654_435_761) | 1;
    APP.with(|cell| {
        let mut app = App { gfx, win, island, store, a11y, scale, t0: Instant::now(), last: 0.0, anim: false, seed };
        app.present();
        app.schedule_blink();
        *cell.borrow_mut() = Some(app);
    });

    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    info!("app", "quit");
    Ok(())
}
