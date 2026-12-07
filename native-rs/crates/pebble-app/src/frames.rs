//! Animation frames at a steady 60 a second (the Electron island's cap), from a high-resolution waitable timer.
//! A 16 ms SetTimer fired on every second 15.6 ms system tick, so motion ran at ~31 fps; DwmFlush pacing was
//! uneven here (gaps 13-33 ms). Measured on this PC: 16.2-17.2 ms gaps.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, Thread};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE, SetWaitableTimer, TIMER_ALL_ACCESS, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
use windows::core::PCWSTR;

/// Posted to the island's window for each frame.
pub const WM_FRAME: u32 = WM_APP + 11;
const GAP: Duration = Duration::from_nanos(16_666_667);

static RUN: AtomicBool = AtomicBool::new(false);
/// Only a blink moves: 30 frames a second.
static SLOW: AtomicBool = AtomicBool::new(false);
/// A frame message is in the queue: never pile them up when a frame takes long.
static QUEUED: AtomicBool = AtomicBool::new(false);
static PUMP: OnceLock<Thread> = OnceLock::new();

/// Frames start (or keep) coming.
pub fn start(hwnd: HWND) {
    RUN.store(true, Ordering::Release);
    SLOW.store(false, Ordering::Relaxed); // something new moves: full rate until the next frame says otherwise
    let bits = hwnd.0 as isize;
    PUMP.get_or_init(|| thread::Builder::new().name("frames".into()).spawn(move || pump(bits)).expect("frame thread").thread().clone()).unpark();
}

/// Half the frame rate while only a blink moves.
pub fn slow(on: bool) { SLOW.store(on, Ordering::Relaxed); }

/// No more frames until the next `start`.
pub fn stop() { RUN.store(false, Ordering::Release); }

/// The window took the frame message: the next one may be posted.
pub fn taken() { QUEUED.store(false, Ordering::Release); }

fn pump(hwnd: isize) {
    // shortcut: no high-resolution timer before Windows 10 1803: plain sleeps there (~31 fps, as before)
    let timer = unsafe { CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0) }.ok();
    let mut next = Instant::now();
    loop {
        if !RUN.load(Ordering::Acquire) {
            while !RUN.load(Ordering::Acquire) { thread::park(); }
            next = Instant::now();
        }
        let now = Instant::now();
        next = (next + if SLOW.load(Ordering::Relaxed) { GAP * 2 } else { GAP }).max(now); // a late frame doesn't make the next ones rush
        let wait = next - now;
        match &timer {
            Some(t) => unsafe {
                let due = -((wait.as_nanos() / 100) as i64); // relative, in 100 ns
                if SetWaitableTimer(*t, &due, 0, None, None, false).is_ok() { WaitForSingleObject(*t, INFINITE); } else { thread::sleep(wait); }
            },
            None => thread::sleep(wait),
        }
        if RUN.load(Ordering::Acquire) && !QUEUED.swap(true, Ordering::AcqRel)
            && unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), WM_FRAME, WPARAM(0), LPARAM(0)) }.is_err() {
            QUEUED.store(false, Ordering::Release);
        }
    }
}
