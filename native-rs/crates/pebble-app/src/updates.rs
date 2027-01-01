// Updates from GitHub pre-releases (app/main/updater.ts): a minute after start and every 6 hours while
// `general.updates` is on, or now (Check now). The new version downloads in the background, is verified (ed25519) and
// installs on "Restart to update" or the next quit. A copy run from the source tree is "off": nothing to update.
use pebble_core::{info, warn};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Clone, Debug, PartialEq)]
pub enum Up {
    Off,
    Idle,
    Checking,
    Latest,
    Downloading { version: String, percent: u32 },
    Ready { version: String, installer: PathBuf },
    Error(String),
}

static STATE: Mutex<Up> = Mutex::new(Up::Idle);
/// Check now (or the switch turned on): wakes the thread
static WAKE: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());
static ON: AtomicBool = AtomicBool::new(false);
const EVERY: Duration = Duration::from_secs(6 * 3600);

pub fn state() -> Up { STATE.lock().unwrap().clone() }
/// The version waiting for a restart.
pub fn ready() -> Option<String> { match state() { Up::Ready { version, .. } => Some(version), _ => None } }
/// The installer of the ready version (taken: it runs once).
pub fn take_installer() -> Option<PathBuf> {
    let mut s = STATE.lock().unwrap();
    match &*s { Up::Ready { installer, .. } => { let i = installer.clone(); *s = Up::Idle; Some(i) } _ => None }
}

/// Settings' line: (state key for `update.*`, version, percent, error).
pub fn view() -> (String, String, u32, String) {
    match state() {
        Up::Off if pebble_core::store::is_store() => ("store".into(), String::new(), 0, String::new()),
        Up::Off => ("off".into(), String::new(), 0, String::new()),
        Up::Idle => ("idle".into(), String::new(), 0, String::new()),
        Up::Checking => ("checking".into(), String::new(), 0, String::new()),
        Up::Latest => ("latest".into(), String::new(), 0, String::new()),
        Up::Downloading { version, percent } => ("downloading".into(), version, percent, String::new()),
        Up::Ready { version, .. } => ("ready".into(), version, 0, String::new()),
        Up::Error(e) => ("error".into(), String::new(), 0, e),
    }
}

/// The regular checks follow the switch.
pub fn set_on(on: bool) {
    if !ON.swap(on, Ordering::SeqCst) && on { wake() }
}

pub fn check_now() { if !matches!(state(), Up::Off | Up::Checking | Up::Downloading { .. } | Up::Ready { .. }) { force() } }

fn wake() { let (m, c) = &WAKE; *m.lock().unwrap() = true; c.notify_one(); }
static FORCE: AtomicBool = AtomicBool::new(false);
fn force() { FORCE.store(true, Ordering::SeqCst); wake(); }

/// Starts the updater thread; `hwnd` gets `msg` whenever the state changes (wparam 1: an update just became ready).
pub fn start(hwnd: HWND, msg: u32, installed: bool, on: bool, version: &'static str) {
    if !installed { *STATE.lock().unwrap() = Up::Off; return }
    ON.store(on, Ordering::SeqCst);
    let bits = hwnd.0 as usize;
    let tell = move |ready: bool| unsafe { let _ = PostMessageW(Some(HWND(bits as *mut _)), msg, WPARAM(ready as usize), LPARAM(0)); };
    let _ = std::thread::Builder::new().name("updates".into()).spawn(move || {
        let mut wait = Duration::from_secs(60); // let the app settle first
        loop {
            let (m, c) = &WAKE;
            { let g = m.lock().unwrap(); let (mut g, _) = c.wait_timeout_while(g, wait, |w| !*w).unwrap(); *g = false; }
            let forced = FORCE.swap(false, Ordering::SeqCst);
            if !(forced || ON.load(Ordering::SeqCst)) { wait = EVERY; continue }
            if check(version, &tell) { return }
            wait = EVERY;
        }
    });
}

/// One look; true when an update is ready (the thread's work is done).
fn check(version: &str, tell: &impl Fn(bool)) -> bool {
    let set = |u: Up| { *STATE.lock().unwrap() = u; tell(false) };
    set(Up::Checking);
    match pebble_update::latest(version) {
        Ok(Some(r)) => {
            set(Up::Downloading { version: r.version.clone(), percent: 0 });
            let mut last = 0;
            let got = pebble_update::download(&r, &std::env::temp_dir().join("PebbleNative-update"), |done, total| {
                let p = total.filter(|t| *t > 0).map_or(0, |t| (done * 100 / t) as u32);
                if p != last { last = p; set(Up::Downloading { version: r.version.clone(), percent: p }); }
            });
            match got {
                Ok(installer) => {
                    info!("update", "{} downloaded and verified", r.version);
                    *STATE.lock().unwrap() = Up::Ready { version: r.version, installer };
                    tell(true);
                    return true;
                }
                Err(e) => { warn!("update", "{} not installed: {e}", r.version); set(Up::Error(short(&e.to_string()))); }
            }
        }
        Ok(None) => set(Up::Latest),
        Err(e) => { warn!("update", "could not check: {e}"); set(Up::Error(short(&e.to_string()))); }
    }
    false
}

fn short(e: &str) -> String { e.lines().next().unwrap_or("").chars().take(200).collect() }
