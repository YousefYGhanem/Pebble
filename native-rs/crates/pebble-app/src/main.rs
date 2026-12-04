// Pebble Native (experimental): Pebble rebuilt in native Rust. One process: the island window, the tray, and (from M1)
// the agent hub, hooks, CLI and MCP server.
//
//   PebbleNative.exe                 start (or tell the running one to open its island)
//   PebbleNative.exe --quit          quit the running one
//   PebbleNative.exe --shots <dir>   every view as a PNG, at 2x, for each built-in theme
//   PebbleNative.exe --version
#![windows_subsystem = "windows"]
mod instance;
mod tray;

use pebble_core::store::{self, Store};
use pebble_core::{info, warn};
use pebble_island::view::{self, Island};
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

struct App {
    gfx: Gfx,
    win: Layered,
    island: Island,
    store: Store,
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
            WM_LBUTTONUP | WM_SHOW => { app.island.toggle(); app.kick(); }
            WM_SETTINGS => app.reload(),
            tray::WM_TRAY => match (lp.0 & 0xffff) as u32 {
                WM_LBUTTONUP => { app.island.toggle(); app.kick(); }
                WM_CONTEXTMENU | WM_RBUTTONUP => tray::menu(hwnd),
                _ => {}
            },
            WM_COMMAND => match wp.0 & 0xffff {
                tray::OPEN => { app.island.toggle(); app.kick(); }
                tray::ISSUE => unsafe {
                    ShellExecuteW(None, w!("open"), w!("https://github.com/YousefYGhanem/Pebble/issues/new?labels=native"), None, None, SW_SHOWNORMAL);
                },
                tray::QUIT => unsafe { let _ = DestroyWindow(hwnd); },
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
    store.watch(move || unsafe { let _ = PostMessageW(Some(HWND(hwnd_bits as *mut _)), WM_SETTINGS, WPARAM(0), LPARAM(0)); });

    let island = Island::new(store.settings.clone(), store.theme.clone());
    let seed = (Instant::now().elapsed().as_nanos() as u32) ^ std::process::id().wrapping_mul(2_654_435_761) | 1;
    APP.with(|cell| {
        let mut app = App { gfx, win, island, store, scale, t0: Instant::now(), last: 0.0, anim: false, seed };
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
