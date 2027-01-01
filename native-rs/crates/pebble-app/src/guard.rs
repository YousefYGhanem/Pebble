// The focus guard's calm screen (Electron's guard page): while a focus round runs and a listed app or site comes to
// the front, the screen dims and a circle breathes (4 s in, 4 s out) with Pip in the middle, blinking. After one
// breath: Go back (that window is minimised) or Open {site} anyway (left alone for the snooze minutes). Esc goes back.
use crate::{APP, App};
use pebble_core::t as say;
use pebble_core::theme::Theme;
use pebble_island::pip::{self, Mood, PipLook};
use pebble_core::theme::Color;
use pebble_ui::gfx::{Font, Gfx};
use pebble_ui::layered::Layered;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

const CLASS: windows::core::PCWSTR = w!("PebbleNativeGuard");
const T_FRAME: usize = 1;
const BREATH: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Choice { Back, Anyway }

pub struct Calm {
    win: Layered,
    site: String,
    /// how Pip is drawn (`pip.style`)
    pearl: bool,
    /// the window that was in front: minimised on Go back
    target: HWND,
    t0: Instant,
    scale: f32,
    theme: Theme,
    reduced: bool,
    mouse: (f32, f32),
    /// where the two buttons were drawn (app px): Go back, Open anyway
    buttons: [(f32, f32, f32, f32); 2],
}

pub fn register() {
    unsafe {
        let Ok(instance) = windows::Win32::System::LibraryLoader::GetModuleHandleW(None) else { return };
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default()
        });
    }
}

impl Calm {
    pub fn open(gfx: &Gfx, site: String, target: HWND, theme: Theme, reduced: bool, pearl: bool) -> Result<Calm> {
        let (pos, w, h, scale) = unsafe {
            let mon = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(mon, &mut mi);
            let (mut dx, mut dy) = (96, 96);
            let _ = windows::Win32::UI::HiDpi::GetDpiForMonitor(mon, windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let r = mi.rcMonitor;
            (POINT { x: r.left, y: r.top }, (r.right - r.left) as u32, (r.bottom - r.top) as u32, dx as f32 / 96.0)
        };
        let win = Layered::new(gfx, CLASS, windows::core::PCWSTR(windows::core::HSTRING::from(say("nat.guardWindow", &[("app", "Pebble Native")])).as_ptr()), pos, w, h)?;
        let mut c = Calm { win, site, target, t0: Instant::now(), scale, theme, reduced, pearl, mouse: (-1.0, -1.0), buttons: [(0.0, 0.0, 0.0, 0.0); 2] };
        c.frame(gfx);
        unsafe {
            let _ = SetForegroundWindow(c.win.hwnd); // for Esc
            SetTimer(Some(c.win.hwnd), T_FRAME, 33, None);
        }
        Ok(c)
    }

    fn t(&self) -> f32 { self.t0.elapsed().as_secs_f32() }
    fn ready(&self) -> bool { self.reduced || self.t() >= BREATH }

    pub fn frame(&mut self, gfx: &Gfx) {
        let (t, ready, reduced) = (self.t(), self.ready(), self.reduced);
        let (w, h) = (self.win.surface.width as f32 / self.scale, self.win.surface.height as f32 / self.scale);
        let tok = &self.theme.tokens;
        let (accent, body, visor, text) = (tok.color(&tok.accent), tok.color(&tok.pip_body), tok.color(&tok.pip_visor), tok.color(&tok.text));
        let font = |px: f32| Font::new("Segoe UI Variable Text", px);
        let hint = if ready { say("guard.still", &[("site", &self.site)]) } else { say(if t % BREATH < 4.0 { "guard.in" } else { "guard.out" }, &[]) };
        let anyway = say("guard.anyway", &[("site", &self.site)]);
        let mouse = self.mouse;
        let mut buttons = self.buttons;
        let r = self.win.surface.draw(gfx, self.scale, |c| -> Result<()> {
            let fade = if reduced { 1.0 } else { (t / 0.6).min(1.0) };
            let full = c.gfx.rrect(0.0, 0.0, w, h, 0.0, 0.0)?;
            c.fill(&full, Color::rgb(8, 8, 12).alpha(0.86 * fade));
            let (cx, cy) = (w / 2.0, h / 2.0 - 70.0);
            // the breathing circle: 0.72 → 1 → 0.72 over 8 s
            let k = if reduced { 1.0 } else { 0.72 + 0.28 * (0.5 - 0.5 * (t / BREATH * std::f32::consts::TAU).cos()) };
            for (i, a) in [0.10, 0.16, 0.24].iter().enumerate() {
                c.circle(cx, cy, 110.0 * k * (1.0 - i as f32 * 0.22), accent.alpha(*a * fade));
            }
            let s = t % 3.4;
            let open = if s < 0.14 { (1.0 - 2.0 * (s / 0.14)).abs() } else { 1.0 };
            pip::draw(c, &PipLook { x: cx, y: cy + 4.0, size: 40.0, mood: Mood::Idle, color: text, body, visor, open, wink: false, look_x: 0.0, look_y: 0.0, t, squash: 0.0, outfit: None, custom: None,
                pearl: self.pearl.then(|| pebble_island::pearl::Pearl::of(pebble_island::pearl::resting_glow(accent), true, false)) })?;
            let title = c.gfx.text(&say("guard.title", &[]), &font(26.0).semibold(), w)?;
            c.text(&title, cx - title.width / 2.0, cy + 132.0, text.alpha(fade));
            let ht = c.gfx.text(&hint, &font(16.0), w)?;
            c.text(&ht, cx - ht.width / 2.0, cy + 176.0, Color::rgb(166, 166, 180).alpha(fade));
            if ready {
                let (bt, at) = (c.gfx.text(&say("guard.back", &[]), &font(16.0).semibold(), 400.0)?, c.gfx.text(&anyway, &font(16.0), 600.0)?);
                let (bw, aw, bh) = (bt.width + 44.0, at.width + 44.0, 42.0);
                let bx = cx - (bw + 12.0 + aw) / 2.0;
                let by = cy + 214.0;
                buttons = [(bx, by, bw, bh), (bx + bw + 12.0, by, aw, bh)];
                for (i, (x, y, bw, bh)) in buttons.iter().enumerate() {
                    let hover = mouse.0 >= *x && mouse.0 <= x + bw && mouse.1 >= *y && mouse.1 <= y + bh;
                    let fill = if i == 0 { Color::rgb(243, 243, 246) } else { Color::rgb(255, 255, 255).alpha(if hover { 0.2 } else { 0.12 }) };
                    c.fill(&c.gfx.rrect(*x, *y, *bw, *bh, bh / 2.0, bh / 2.0)?, fill);
                    let (tl, col) = if i == 0 { (&bt, Color::rgb(13, 13, 18)) } else { (&at, Color::rgb(243, 243, 246)) };
                    c.text(tl, x + (bw - tl.width) / 2.0, y + (bh - tl.height) / 2.0, col);
                }
            }
            Ok(())
        });
        self.buttons = buttons;
        if let Err(e) = r { pebble_core::warn!("guard", "a frame failed: {e}"); }
        self.win.present();
    }

    fn hit(&self, x: f32, y: f32) -> Option<Choice> {
        if !self.ready() { return None }
        let inside = |(bx, by, bw, bh): (f32, f32, f32, f32)| x >= bx && x <= bx + bw && y >= by && y <= by + bh;
        if inside(self.buttons[0]) { Some(Choice::Back) } else if inside(self.buttons[1]) { Some(Choice::Anyway) } else { None }
    }

    pub fn close(self) -> HWND {
        unsafe { let _ = DestroyWindow(self.win.hwnd); }
        self.target
    }
}

impl App {
    /// Each second while a round runs: a listed app or site in front brings up the calm screen.
    pub fn guard_look(&mut self) {
        let g = self.store.settings.focus_guard.clone();
        if self.calm.is_some() || !pebble_extras::guard::active(&g, self.today_focusing()) { return }
        let fg = unsafe { GetForegroundWindow() };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)); }
        if pid == 0 || pid == std::process::id() { return }
        let process = pebble_win::process::name_of(pid).unwrap_or_default();
        let mut buf = [0u16; 512];
        let n = unsafe { GetWindowTextW(fg, &mut buf) };
        let title = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        let Some(site) = self.today_guard().decide(&g, &process, &title, true, pebble_core::time::now_ms()) else { return };
        let reduced = self.island.reduced();
        match Calm::open(&self.gfx, site, fg, self.store.theme.clone(), reduced, self.store.settings.pip.style == "pearl") {
            Ok(c) => self.calm = Some(c),
            Err(e) => { pebble_core::warn!("guard", "no calm screen: {e}"); self.today_guard().go_back(); }
        }
    }

    fn guard_choose(&mut self, choice: Choice) {
        let Some(c) = self.calm.take() else { return };
        let target = c.close();
        let g = self.store.settings.focus_guard.clone();
        unsafe {
            match choice {
                Choice::Back => { self.today_guard().go_back(); let _ = ShowWindow(target, SW_MINIMIZE); }
                Choice::Anyway => { self.today_guard().open_anyway(&g, pebble_core::time::now_ms()); let _ = SetForegroundWindow(target); }
            }
        }
    }
}

extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = APP.with(|cell| {
        let Ok(mut slot) = cell.try_borrow_mut() else { return false };
        let Some(app) = slot.as_mut() else { return false };
        if app.calm.as_ref().is_none_or(|c| c.win.hwnd != hwnd) { return false }
        let scale = app.calm.as_ref().map_or(1.0, |c| c.scale);
        let point = || ((lp.0 & 0xffff) as i16 as f32 / scale, ((lp.0 >> 16) & 0xffff) as i16 as f32 / scale);
        match msg {
            WM_TIMER if wp.0 == T_FRAME => { let gfx = &app.gfx; if let Some(c) = app.calm.as_mut() { c.frame(gfx); } }
            WM_MOUSEMOVE => if let Some(c) = app.calm.as_mut() { c.mouse = point(); },
            WM_LBUTTONUP => {
                let (x, y) = point();
                if let Some(choice) = app.calm.as_ref().and_then(|c| c.hit(x, y)) { app.guard_choose(choice); }
            }
            WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => app.guard_choose(Choice::Back),
            WM_KEYDOWN if wp.0 == 0x0D && app.calm.as_ref().is_some_and(Calm::ready) => app.guard_choose(Choice::Back),
            _ => return false,
        }
        true
    });
    if handled { LRESULT(0) } else { unsafe { DefWindowProcW(hwnd, msg, wp, lp) } }
}
