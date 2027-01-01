// The Settings window: an ordinary window (title bar, resizable, in the taskbar), drawn with Direct2D into a bitmap on
// each paint. Sections on the left with the search box; the chosen section on the right, scrolled with the wheel.
// Keyboard: Tab and Shift+Tab move between controls, Enter or Space uses one, Ctrl+F searches, Esc closes or cancels.
use crate::search::search;
use crate::tabs;
use crate::tour;
use crate::ui::{Hit, On, State, Ui};
use crate::{Act, Tab, View, set, t};
use pebble_island::ui::Pal;
use pebble_ui::a11y::{A11y, Item, Role};
use pebble_ui::gfx::{Canvas, Gfx, Surface};
use pebble_ui::layout::Frame;
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

const CLASS: windows::core::PCWSTR = w!("PebbleNativeSettings");
const NAV: f32 = 214.0;
const T_TICK: usize = 1;
/// a screen reader pressed a control: wparam = its id
const WM_PRESSED: u32 = WM_APP + 41;
const SEARCH: &str = "search";
const WM_MOUSELEAVE: u32 = 0x02A3;

struct Inner {
    hwnd: HWND,
    gfx: Rc<Gfx>,
    surface: Option<Surface>,
    scale: f32,
    view: View,
    tab: Tab,
    st: State,
    hits: Vec<Hit>,
    focus: Option<u64>,
    /// the keyboard was used since the last click: focus rings show (like CSS :focus-visible)
    keys: bool,
    /// the button is held on the field being edited: moving extends the selection
    selecting: bool,
    mouse: Option<(f32, f32)>,
    scroll: f32,
    content_h: f32,
    /// a search result to scroll to after the next paint, and the row lit since then
    go: Option<String>,
    found: Option<(String, Instant)>,
    /// Clear history waits 5 s; the same button undoes it meanwhile
    clearing: Option<Instant>,
    /// the provider whose models were asked for
    models_asked: Option<String>,
    t0: Instant,
    on_act: Box<dyn Fn(Act)>,
    a11y: Option<A11y>,
    tree: Vec<(String, Option<bool>, Option<String>)>,
    kind: Kind,
    /// the welcome tour: its step, what you tried on the real island, the demo paused
    step: usize,
    tried: Vec<String>,
    paused: bool,
    /// since the window opened (Pip and the demo move with it)
    born: Instant,
    /// pictures (`--shots`): nothing moves
    still: bool,
}

/// What the window shows: Settings, the welcome tour or every look of Pip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind { Settings, Welcome, Gallery }

impl Kind {
    fn size(self) -> (f32, f32) { match self { Kind::Settings => (960.0, 720.0), Kind::Welcome => (580.0, 620.0), Kind::Gallery => (900.0, 720.0) } }
    fn title(self, pip: &str) -> String {
        match self { Kind::Settings => crate::tv("title.settings", &[("app", "Pebble Native")]), Kind::Welcome => crate::tv("title.welcome", &[("app", "Pebble Native")]), Kind::Gallery => crate::tv("nat.galleryTitle", &[("pip", pip)]) }
    }
}

/// The open Settings window. Dropping this does not close it; `alive` says whether it is still open.
pub struct Window(Rc<RefCell<Inner>>);

fn register() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(instance) = windows::Win32::System::LibraryLoader::GetModuleHandleW(None) else { return };
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc), hInstance: instance.into(), lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            style: CS_DBLCLKS,
            // the exe's icon (resource 1)
            hIcon: LoadIconW(Some(instance.into()), windows::core::PCWSTR(1 as _)).unwrap_or_default(),
            ..Default::default()
        });
    });
}

impl Window {
    pub fn open(view: View, tab: Tab, on_act: impl Fn(Act) + 'static) -> Result<Window> { Self::open_as(Kind::Settings, view, tab, on_act) }

    /// The welcome tour or the gallery (or Settings).
    pub fn open_as(kind: Kind, view: View, tab: Tab, on_act: impl Fn(Act) + 'static) -> Result<Window> {
        register();
        let inner = Inner::new(kind, view, tab, Box::new(on_act))?;
        let rc = Rc::new(RefCell::new(inner));
        unsafe {
            let instance = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?;
            let dpi = windows::Win32::UI::HiDpi::GetDpiForSystem().max(96) as f32 / 96.0;
            let (aw, ah) = kind.size();
            // the welcome tour keeps its size
            let style = if kind == Kind::Welcome { WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX } else { WS_OVERLAPPEDWINDOW };
            let mut r = RECT { left: 0, top: 0, right: (aw * dpi) as i32, bottom: (ah * dpi) as i32 };
            let _ = AdjustWindowRectEx(&mut r, style, false, WINDOW_EX_STYLE::default());
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let title = kind.title(&rc.borrow().view.settings.pip.name);
            let name: Vec<u16> = title.encode_utf16().chain([0]).collect();
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE::default(), CLASS, windows::core::PCWSTR(name.as_ptr()), style,
                (sw - w) / 2, (sh - h) / 2, w, h.min(sh - 80), None, None, Some(instance.into()), None)?;
            {
                let mut i = rc.borrow_mut();
                i.hwnd = hwnd;
                i.scale = windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
                i.title_bar();
                let root = Item::new(1, Role::Window, &title, Frame { x: 0.0, y: 0.0, w: aw, h: ah });
                let target = hwnd.0 as isize;
                i.a11y = Some(A11y::new(hwnd, &root, i.scale, move |id| { let _ = PostMessageW(Some(HWND(target as _)), WM_PRESSED, WPARAM(id as usize), LPARAM(0)); }));
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::into_raw(rc.clone()) as isize);
            // Pip and the demo move: a faster tick
            SetTimer(Some(hwnd), T_TICK, if kind == Kind::Settings { 530 } else { 15 }, None); // 15: every 15.6 ms system tick (40 fired every third, ~21 fps)
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
        Ok(Window(rc))
    }

    /// Busy (the colour dialog's modal loop runs inside this window's click, with its state borrowed) counts as alive.
    pub fn alive(&self) -> bool { self.0.try_borrow().map_or(true, |i| unsafe { IsWindow(Some(i.hwnd)).as_bool() }) }

    /// What is saved now (after each change); shows it.
    pub fn set_view(&self, view: View) {
        let Ok(mut i) = self.0.try_borrow_mut() else { return };
        i.view = view;
        unsafe { let _ = SetWindowTextW(i.hwnd, &windows::core::HSTRING::from(i.kind.title(&i.view.settings.pip.name))); } // the language may be another
        i.title_bar();
        i.redraw();
    }

    /// Brings the window to the front on a section (Fix in Settings, the tray, `--settings=…`).
    pub fn show(&self, tab: Option<Tab>) {
        let Ok(mut i) = self.0.try_borrow_mut() else { return };
        if let Some(t) = tab { i.goto(t); }
        unsafe {
            if IsIconic(i.hwnd).as_bool() { let _ = ShowWindow(i.hwnd, SW_RESTORE); }
            let _ = SetForegroundWindow(i.hwnd);
        }
        i.redraw();
    }

    pub fn close(&self) { if let Ok(h) = self.0.try_borrow().map(|i| i.hwnd) { unsafe { let _ = DestroyWindow(h); } } }

    /// The welcome tour's demo: you did this on the real island ("open", "close", "tuck", "back"); it gets a tick.
    pub fn island_did(&self, what: &str) {
        let Ok(mut i) = self.0.try_borrow_mut() else { return };
        if i.kind == Kind::Welcome && !i.tried.iter().any(|t| t == what) { i.tried.push(what.to_string()); i.redraw(); }
    }
}

/// The welcome tour at a step, or the gallery, as a PNG (`--shots`).
pub fn shot_tour(view: View, kind: Kind, step: usize, w: f32, h: f32, scale: f32, file: &std::path::Path) -> Result<()> {
    let mut i = Inner::new(kind, view, Tab::General, Box::new(|_| {}))?;
    (i.scale, i.step, i.still) = (scale, step, true);
    if step == 3 { i.tried = vec!["open".into(), "close".into()]; }
    let mut s = Surface::new(&i.gfx, (w * scale) as u32, (h * scale) as u32)?;
    let gfx = i.gfx.clone();
    i.draw(&gfx, &mut s, scale, w, h)?;
    s.save_png(file).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))
}

/// A section as a PNG (`--shots`), w × h app px at `scale`. `search`: what is typed in the search box.
pub fn shot(view: View, tab: Tab, w: f32, h: f32, scale: f32, search: &str, open: &[&str], file: &std::path::Path) -> Result<()> {
    let mut i = Inner::new(Kind::Settings, view, tab, Box::new(|_| {}))?;
    (i.scale, i.models_asked) = (scale, Some(String::new()));
    i.st.local.extend(open.iter().map(|s| s.to_string()));
    if !search.is_empty() {
        let mut f = pebble_ui::field::Field::new(pebble_ui::Font::new("Segoe UI", 13.0), "", 0.0, 0.0, 0.0, 0.0);
        f.edit = pebble_ui::edit::Edit::new(search);
        i.st.fields.insert(SEARCH.into(), f);
        i.st.seen.insert(SEARCH.into(), String::new());
    }
    let mut s = Surface::new(&i.gfx, (w * scale) as u32, (h * scale) as u32)?;
    let gfx = i.gfx.clone();
    i.draw(&gfx, &mut s, scale, w, h)?;
    s.save_png(file).map_err(|e| windows::core::Error::new(E_FAIL, e.to_string()))
}

impl Inner {
    fn new(kind: Kind, view: View, tab: Tab, on_act: Box<dyn Fn(Act)>) -> Result<Inner> {
        Ok(Inner {
            hwnd: HWND::default(), gfx: Rc::new(Gfx::new()?), surface: None, scale: 1.0, view, tab, st: State::default(), hits: vec![], focus: None, keys: false, selecting: false,
            mouse: None, scroll: 0.0, content_h: 0.0, go: None, found: None, clearing: None, models_asked: None, t0: Instant::now(),
            on_act, a11y: None, tree: vec![], kind, step: 0, tried: vec![], paused: false, born: Instant::now(), still: false,
        })
    }

    fn pal(&self) -> Pal { Pal::new(&self.view.theme) }
    fn redraw(&self) { unsafe { let _ = InvalidateRect(Some(self.hwnd), None, false); } }
    fn query(&self) -> String { self.st.fields.get(SEARCH).map(|f| f.edit.text.clone()).unwrap_or_default() }
    fn searching(&self) -> bool { self.query().trim().chars().count() >= 2 }

    /// A dark title bar with a dark theme.
    fn title_bar(&self) {
        let bg = self.pal().bg;
        let dark = windows::core::BOOL::from(0.299 * bg.r + 0.587 * bg.g + 0.114 * bg.b < 0.5);
        unsafe {
            let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(self.hwnd, windows::Win32::Graphics::Dwm::DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as _, size_of::<windows::core::BOOL>() as u32);
        }
    }

    fn goto(&mut self, tab: Tab) {
        self.leave_field();
        self.tab = tab;
        self.scroll = 0.0;
        self.st.select = None;
        if let Some(f) = self.st.fields.get_mut(SEARCH) { f.edit = pebble_ui::edit::Edit::default(); }
    }

    fn act(&mut self, a: Act) {
        self.st.select = None;
        (self.on_act)(a);
    }

    /// The field loses the keyboard: what was typed saves (a secret empties).
    fn leave_field(&mut self) {
        let Some(id) = self.st.editing.take() else { return };
        self.commit(&id);
    }
    fn commit(&mut self, id: &str) {
        let Some(text) = self.st.fields.get(id).map(|f| f.edit.text.clone()) else { return };
        let act = self.st.commits.get(id).and_then(|c| c(&text));
        if (self.st.local.contains(&format!("secret:{id}")) || id == "prayer.city")
            && let Some(f) = self.st.fields.get_mut(id) { f.edit = pebble_ui::edit::Edit::default(); }
        if let Some(a) = act {
            // a value that didn't change isn't saved again
            if let Act::Set(_) = &a && self.st.seen.get(id).is_some_and(|s| *s == text) { return }
            self.act(a);
        } else {
            // emptied or not a value: the box shows the saved value again (as Esc does), not a blank kept as if saved
            self.st.seen.remove(id);
        }
    }

    // ---------- drawing ----------

    /// The window onto s; once more when a card's height changed, as its pane is drawn before its rows.
    fn draw(&mut self, gfx: &Gfx, s: &mut Surface, scale: f32, w: f32, h: f32) -> Result<()> {
        self.st.again = false;
        s.draw(gfx, scale, |c| self.paint(c, w, h))?;
        if std::mem::take(&mut self.st.again) { s.draw(gfx, scale, |c| self.paint(c, w, h))?; }
        Ok(())
    }

    /// The whole window, turned round for a language written from right to left (the controls and the mouse with it).
    fn paint(&mut self, c: &mut Canvas, w: f32, h: f32) -> Result<()> {
        if !pebble_core::i18n::rtl() { return self.paint_ltr(c, w, h) }
        let mouse = self.mouse;
        self.mouse = mouse.map(|(x, y)| (w - x, y));
        c.turn(0.0, w);
        let r = self.paint_ltr(c, w, h);
        c.turn(0.0, w);
        self.mouse = mouse;
        for h in &mut self.hits { h.frame.x = w - h.frame.x - h.frame.w; }
        r
    }

    fn paint_ltr(&mut self, c: &mut Canvas, w: f32, h: f32) -> Result<()> {
        if self.kind != Kind::Settings { return self.paint_tour(c, w, h) }
        let pal = self.pal();
        let caret_on = (self.t0.elapsed().as_millis() / 530).is_multiple_of(2);
        let p = c.gfx.rrect(0.0, 0.0, w, h, 0.0, 0.0)?;
        c.fill(&p, pal.bg);
        let p = c.gfx.rrect(0.0, 0.0, NAV, h, 0.0, 0.0)?;
        c.fill(&p, pal.bg.mix(pal.text, 0.04));
        let p = c.gfx.rrect(NAV - 1.0, 0.0, 1.0, h, 0.0, 0.0)?;
        c.fill(&p, pal.stroke);
        self.hits.clear();
        self.st.commits.clear();
        self.st.sliders.clear();
        self.st.colors.clear();
        let searching = self.searching();
        let query = self.query();
        let (tab, version) = (self.tab, self.view.version.clone());

        // the section list
        {
            let mut ui = Ui::new(c, &pal, &mut self.hits, &mut self.st, 12.0, NAV - 24.0, 18.0);
            ui.mouse = self.mouse;
            ui.focus = self.focus.filter(|_| self.keys);
            ui.caret_on = caret_on;
            let bh = ui.text("Pebble Native", &pal.font(1.15).semibold(), ui.x + 10.0, ui.y, 200.0, pal.text)?;
            ui.text(&version, &pal.font(0.85), ui.x + 10.0, ui.y + bh + 1.0, 200.0, pal.muted)?;
            ui.y += bh + 26.0;
            let f = Frame { x: ui.x, y: ui.y, w: ui.w, h: 30.0 };
            ui.search(f, SEARCH, &t("search.placeholder"), &query)?;
            ui.st.seen.insert(SEARCH.into(), query.clone()); // what you type is the value
            ui.y += 42.0;
            for t_ in Tab::ALL {
                let active = t_ == tab && !searching;
                let f = Frame { x: ui.x, y: ui.y, w: ui.w, h: 32.0 };
                if active { pal.card(ui.c, f, 10.0, Some(pal.s1))?; } else if ui.hovered(f) { ui.rect(f.x, f.y, f.w, f.h, 10.0, pal.s1)?; }
                pebble_island::icons::draw(ui.c, t_.icon(), f.x + 10.0, f.y + 8.5, 15.0, if active { pal.accent_text } else { pal.muted })?;
                let label = t(&format!("tab.{}", t_.key()));
                let font = if active { pal.font(0.97).semibold() } else { pal.font(0.97) };
                ui.text(&label, &font, f.x + 35.0, f.y + 7.0, f.w - 39.0, if active { pal.text } else { pal.muted })?;
                ui.hit(f, On::Tab(t_), &label, Role::Tab)?;
                if let Some(h) = ui.hits.last_mut() { h.toggled = Some(active); }
                ui.y += 34.0;
            }
        }

        // the section
        let mx = NAV + 32.0;
        let mw = (w - NAV - 64.0).clamp(300.0, 720.0);
        let clip = c.gfx.rrect(NAV, 0.0, w - NAV, h, 0.0, 0.0)?;
        let found = self.found.as_ref().map(|(l, at)| (l.clone(), (1.0 - at.elapsed().as_secs_f32() / 1.8).max(0.0)));
        let (scroll, view) = (self.scroll, &self.view);
        let (hits, st) = (&mut self.hits, &mut self.st);
        let (rows, end) = c.layer(&clip, 1.0, |c| -> Result<(Vec<(String, f32, f32)>, f32)> {
            let mut ui = Ui::new(c, &pal, hits, st, mx, mw, 28.0 - scroll);
            ui.mouse = self.mouse;
            ui.focus = self.focus.filter(|_| self.keys);
            ui.caret_on = caret_on;
            ui.found = found.filter(|f| f.1 > 0.0);
            if searching {
                ui.h1(&crate::tv("search.results", &[("q", query.trim())]), None)?;
                let results = search(&query, view);
                ui.card()?;
                if results.is_empty() { ui.row(&t("search.none"), None, None, 0.0, 0.0)?; }
                for r in results {
                    let sub = format!("{}{}", t(&format!("tab.{}", r.tab.key())), r.hint.as_deref().map(|h| format!(" · {h}")).unwrap_or_default());
                    let y0 = ui.y;
                    ui.row(&r.label, Some(&sub), None, 12.0, 20.0)?;
                    let f = Frame { x: ui.x, y: y0, w: ui.w, h: ui.y - y0 };
                    ui.text(if pebble_core::i18n::rtl() { "‹" } else { "›" }, &pal.font(1.2), ui.x + ui.w - 26.0, y0 + (f.h - 20.0) / 2.0, 20.0, pal.muted)?;
                    ui.hit(f, On::Go(r.tab, r.label.clone()), &r.label, Role::Link)?;
                }
                ui.end()?;
            } else {
                tabs::draw(&mut ui, view, tab)?;
            }
            let end = ui.y + scroll + 40.0;
            ui.draw_overlay(h - 8.0)?;
            Ok((std::mem::take(&mut ui.rows), end))
        })??;
        self.content_h = end;

        // a search result: its row in the middle of the view, lit for a moment
        if let Some(label) = self.go.take()
            && let Some((l, y, rh)) = rows.iter().find(|(l, _, _)| l.contains(&label)) {
                self.scroll = (self.scroll + y + rh / 2.0 - h / 2.0).clamp(0.0, (self.content_h - h).max(0.0));
                self.found = Some((l.clone(), Instant::now()));
                self.redraw();
            }
        let max = (self.content_h - h).max(0.0);
        if self.scroll > max { self.scroll = max; self.redraw(); }
        Ok(())
    }

    /// The welcome tour or the gallery: one column, no sections.
    fn paint_tour(&mut self, c: &mut Canvas, w: f32, h: f32) -> Result<()> {
        let pal = self.pal();
        let p = c.gfx.rrect(0.0, 0.0, w, h, 0.0, 0.0)?;
        c.fill(&p, pal.bg);
        self.hits.clear();
        self.st.commits.clear();
        let secs = if self.still { 0.0 } else { self.born.elapsed().as_secs_f32() };
        let (kind, scroll) = (self.kind, self.scroll);
        let mut ui = Ui::new(c, &pal, &mut self.hits, &mut self.st, 32.0, w - 64.0, 28.0 - scroll);
        ui.mouse = self.mouse;
        ui.focus = self.focus.filter(|_| self.keys);
        ui.caret_on = (self.t0.elapsed().as_millis() / 530).is_multiple_of(2);
        match kind {
            Kind::Welcome => tour::welcome(&mut ui, &self.view, self.step, &self.tried, secs, self.paused, self.still, w, h)?,
            _ => tour::gallery(&mut ui, &self.view, secs, self.still, w)?,
        }
        let end = ui.y + scroll + 24.0;
        ui.draw_overlay(h - 8.0)?;
        self.content_h = if kind == Kind::Welcome { 0.0 } else { end };
        Ok(())
    }

    fn on_paint(&mut self) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(self.hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(self.hwnd, &mut rc);
            let (pw, ph) = ((rc.right - rc.left).max(1) as u32, (rc.bottom - rc.top).max(1) as u32);
            if self.surface.as_ref().is_none_or(|s| (s.width, s.height) != (pw, ph)) { self.surface = Surface::new(&self.gfx, pw, ph).ok(); }
            let scale = self.scale;
            if let Some(mut s) = self.surface.take() {
                let gfx = self.gfx.clone();
                let r = self.draw(&gfx, &mut s, scale, pw as f32 / scale, ph as f32 / scale);
                if let Err(e) = r { pebble_core::warn!("settings", "paint: {e}"); }
                let _ = BitBlt(hdc, 0, 0, pw as i32, ph as i32, Some(s.dc), 0, 0, SRCCOPY);
                self.surface = Some(s);
            }
            let _ = EndPaint(self.hwnd, &ps);
        }
        self.update_a11y();
        self.chat_models();
    }

    /// Pip's chat section: the model list comes from the provider (again when you switch provider).
    fn chat_models(&mut self) {
        if self.tab != Tab::Chat || self.searching() { return }
        let p = self.view.settings.chat.provider.clone();
        let have = self.view.chat_models.as_ref().is_some_and(|m| m.provider == p);
        if !have && self.models_asked.as_deref() != Some(&p) {
            self.models_asked = Some(p);
            (self.on_act)(Act::ChatModels);
        }
    }

    fn update_a11y(&mut self) {
        // a new tour step: its heading takes focus, so a screen reader reads the step from the top
        if self.kind == Kind::Welcome && self.focus.is_none() {
            self.focus = self.hits.iter().find(|h| h.role == Role::Heading).map(Hit::id);
        }
        let tree: Vec<_> = self.hits.iter().map(|h| (h.label.clone(), h.toggled, h.value.clone())).collect();
        if tree == self.tree { return }
        self.tree = tree;
        // two hits with the same action and label (say two identical diagnostics lines) share an id, and AccessKit
        // panics on a duplicate child: a repeat gets its own id (it never takes focus, as focus finds the first)
        let mut seen = std::collections::HashSet::new();
        let items = self.hits.iter().map(|h| {
            let mut id = h.id();
            while !seen.insert(id) { id = id.rotate_left(7) ^ 0x9e37_79b9_7f4a_7c15 | 1; }
            let mut it = Item::button(id, &h.label, h.frame);
            it.role = h.role;
            it.toggled = h.toggled;
            it.value = h.value.clone();
            it
        }).collect();
        let root = Item::new(1, Role::Window, &self.kind.title(&self.view.settings.pip.name), Frame { x: 0.0, y: 0.0, w: 2000.0, h: 2000.0 }).with(items);
        let focus = self.focus.unwrap_or(1);
        let scale = self.scale;
        if let Some(a) = &mut self.a11y { a.update(&root, focus, scale); }
    }

    // ---------- input ----------

    fn hit_at(&self, x: f32, y: f32) -> Option<Hit> { self.hits.iter().rev().find(|h| h.contains(x, y)).cloned() }

    fn press(&mut self, h: &Hit, at: Option<(f32, f32)>) {
        if h.disabled { return }
        if !matches!(h.on, On::Field(_)) { self.leave_field(); }
        if !matches!(h.on, On::Select(_)) && !matches!(&h.on, On::Act(_)) { self.st.select = None; }
        if !matches!(h.on, On::Record(_)) { self.st.recording = None; }
        // "Click again to remove" holds only until you click something else
        if h.on != On::Local("removing".into()) { self.st.local.remove("removing"); }
        self.focus = Some(h.id());
        match h.on.clone() {
            On::Act(a) => self.act(a),
            On::Tab(t) => self.goto(t),
            On::Go(t, label) => { self.goto(t); self.go = Some(label); }
            On::Field(id) => {
                let again = self.st.editing.as_deref() == Some(&id);
                if !again { self.leave_field(); }
                self.st.editing = Some(id.clone());
                // Shift+click extends the selection in the field already being edited
                let shift = again && unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
                if let (Some(f), Some((x, y))) = (self.st.fields.get_mut(&id), at) { f.click_at(&self.gfx, x, y, shift); self.selecting = true; }
                self.t0 = Instant::now();
            }
            On::Select(id) => { self.st.select = if self.st.select.as_deref() == Some(&id) { None } else { Some(id) }; self.st.list_scroll = None; }
            On::Record(name) => self.st.recording = if self.st.recording.as_deref() == Some(&name) { None } else { Some(name) },
            On::Slider(id) => {
                let v = at.and_then(|(x, _)| self.slider_value(&id, x, h.frame));
                if let Some(v) = v { self.st.dragging = Some((id, v)); unsafe { SetCapture(self.hwnd); } }
            }
            On::Color(id) => self.pick_color(&id),
            On::Local(k) => self.local(&k),
        }
        self.redraw();
    }

    fn local(&mut self, k: &str) {
        if k.is_empty() { return }
        if let Some(id) = k.strip_prefix("submit:") { let id = id.to_string(); self.st.editing = None; return self.commit(&id) }
        match k {
            "welcome:next" => { self.leave_field(); self.step = (self.step + 1).min(tour::STEPS - 1); self.focus = None; return }
            "welcome:back" => { self.leave_field(); self.step = self.step.saturating_sub(1); self.focus = None; return }
            "welcome:pause" => { self.paused = !self.paused; return }
            "welcome:skip" => { self.st.editing = None; return self.act(Act::WelcomeDone) }
            // Start: the name you typed is Pip's
            "welcome:done" => { self.st.editing = None; self.commit("pip.name"); return self.act(Act::WelcomeDone) }
            _ => {}
        }
        if k == "clear" {
            if self.clearing.take().is_none() { self.clearing = Some(Instant::now()); self.st.local.insert("clearing".into()); } else { self.st.local.remove("clearing"); }
            return;
        }
        if let Some(kind) = k.strip_prefix("report:kind:") { self.st.local.retain(|x| !x.starts_with("report:kind:")); self.st.local.insert(format!("report:kind:{kind}")); return }
        if k == "report:open" {
            let kind = ["crash", "slow", "broken", "other"].into_iter().find(|x| self.st.local.contains(&format!("report:kind:{x}"))).unwrap_or("broken");
            let text = self.st.fields.get("report.what").map(|f| f.edit.text.clone()).unwrap_or_default();
            let (d, l) = (self.st.local.contains("report:diag"), self.st.local.contains("report:log"));
            return self.act(Act::Report(kind.into(), text, d, l));
        }
        // one release's notes at a time
        if k.starts_with("release:") { self.st.local.retain(|x| !x.starts_with("release:")); self.st.local.insert(k.to_string()); return }
        if !self.st.local.remove(k) { self.st.local.insert(k.to_string()); }
    }

    fn slider_value(&self, id: &str, x: f32, f: Frame) -> Option<f32> {
        let s = self.st.sliders.get(id)?;
        let k = ((x - f.x) / f.w).clamp(0.0, 1.0);
        let k = if pebble_core::i18n::rtl() { 1.0 - k } else { k };
        Some(((s.min + k * (s.max - s.min)) / s.step).round() * s.step)
    }

    fn pick_color(&mut self, id: &str) {
        use windows::Win32::UI::Controls::Dialogs::*;
        let Some((now, _)) = self.st.colors.get(id) else { return };
        let to = |c: f32| (c * 255.0).round() as u32;
        let mut custom = [COLORREF(0); 16];
        let mut cc = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32, hwndOwner: self.hwnd, rgbResult: COLORREF(to(now.r) | to(now.g) << 8 | to(now.b) << 16),
            lpCustColors: custom.as_mut_ptr(), Flags: CC_FULLOPEN | CC_RGBINIT, ..Default::default()
        };
        if !unsafe { ChooseColorW(&mut cc) }.as_bool() { return }
        let c = cc.rgbResult.0;
        let hex = format!("#{:02x}{:02x}{:02x}", c & 0xff, (c >> 8) & 0xff, (c >> 16) & 0xff);
        if let Some((_, commit)) = self.st.colors.get(id) { let a = commit(hex); self.act(a); }
    }

    /// Tab and Shift+Tab: the next control (a field takes the keyboard).
    fn move_focus(&mut self, back: bool) {
        let usable: Vec<&Hit> = self.hits.iter().filter(|h| !h.disabled && h.on != On::Local(String::new())).collect();
        if usable.is_empty() { return }
        let at = self.focus.and_then(|f| usable.iter().position(|h| h.id() == f));
        let n = usable.len();
        let next = match (at, back) { (None, false) => 0, (None, true) => n - 1, (Some(i), false) => (i + 1) % n, (Some(i), true) => (i + n - 1) % n };
        let h = usable[next].clone();
        self.leave_field();
        self.focus = Some(h.id());
        if let On::Field(id) = &h.on { self.st.editing = Some(id.clone()); }
        // in view
        let (cw, ch) = self.client();
        let in_page = if pebble_core::i18n::rtl() { h.frame.x + h.frame.w < cw - NAV } else { h.frame.x > NAV };
        if in_page && (h.frame.y < 8.0 || h.frame.y + h.frame.h > ch - 8.0) {
            self.scroll = (self.scroll + h.frame.y - ch / 3.0).clamp(0.0, (self.content_h - ch).max(0.0));
        }
        self.redraw();
    }

    fn client(&self) -> (f32, f32) {
        let mut rc = RECT::default();
        unsafe { let _ = GetClientRect(self.hwnd, &mut rc); }
        ((rc.right - rc.left) as f32 / self.scale, (rc.bottom - rc.top) as f32 / self.scale)
    }

    fn scroll_by(&mut self, dy: f32) {
        let (_, ch) = self.client();
        self.scroll = (self.scroll + dy).clamp(0.0, (self.content_h - ch).max(0.0));
        self.st.select = None;
        self.redraw();
    }

    /// While recording a shortcut: the keys pressed, saved as Electron writes them ("Control+Alt+P").
    fn record(&mut self, vk: u16) {
        let Some(name) = self.st.recording.clone() else { return };
        let path = format!("general.{name}");
        if vk == VK_ESCAPE.0 { self.st.recording = None; return self.redraw() }
        if vk == VK_BACK.0 || vk == VK_DELETE.0 { self.st.recording = None; return self.act(set(&path, json!(""))) }
        let Some(keys) = accelerator(vk, |k| unsafe { GetKeyState(k.0 as i32) } < 0) else { return };
        self.st.recording = None;
        self.act(set(&path, json!(keys)));
    }

    fn key(&mut self, vk: u16, msg: u32, wp: WPARAM, lp: LPARAM) -> bool {
        if self.st.recording.is_some() { self.record(vk); return true }
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        if ctrl && vk == b'F' as u16 {
            self.leave_field();
            self.st.editing = Some(SEARCH.into());
            self.focus = self.hits.iter().find(|h| h.on == On::Field(SEARCH.into())).map(Hit::id);
            if let Some(f) = self.st.fields.get_mut(SEARCH) { f.edit.anchor = 0; f.edit.caret = f.edit.text.len(); }
            self.redraw();
            return true;
        }
        if vk == VK_TAB.0 { self.move_focus(shift); return true }
        if let Some(id) = self.st.editing.clone() {
            if vk == VK_ESCAPE.0 {
                if id == SEARCH { if let Some(f) = self.st.fields.get_mut(SEARCH) { f.edit = pebble_ui::edit::Edit::default(); } }
                else { self.st.seen.remove(&id); } // the saved value comes back
                self.st.editing = None;
                self.redraw();
                return true;
            }
            let (gfx, scale, hwnd) = (self.gfx.clone(), self.scale, self.hwnd);
            let Some(f) = self.st.fields.get_mut(&id) else { return false };
            match f.message(&gfx, hwnd, msg, wp, lp, scale) {
                pebble_ui::field::Outcome::Submit(_) => {
                    if id == SEARCH { if let Some(first) = self.hits.iter().find(|h| matches!(h.on, On::Go(..))).cloned() { self.press(&first, None); } }
                    else { self.commit(&id); }
                    self.redraw();
                    return true;
                }
                pebble_ui::field::Outcome::Ignored => {}
                _ => { if id == SEARCH { self.scroll = 0.0; } self.redraw(); return true }
            }
            return false;
        }
        match VIRTUAL_KEY(vk) {
            VK_RETURN | VK_SPACE => {
                let h = self.focus.and_then(|f| self.hits.iter().find(|h| h.id() == f).cloned());
                if let Some(h) = h { self.press(&h, None); return true }
            }
            VK_ESCAPE => {
                if self.st.select.take().is_none() && let Some(f) = self.st.fields.get_mut(SEARCH) { f.edit = pebble_ui::edit::Edit::default(); }
                self.redraw();
                return true;
            }
            VK_LEFT | VK_RIGHT => {
                // a focused slider steps
                let h = self.focus.and_then(|f| self.hits.iter().find(|h| h.id() == f).cloned());
                if let Some(Hit { on: On::Slider(id), value, .. }) = h
                    && let (Some(s), Some(v)) = (self.st.sliders.get(&id), value.and_then(|v| v.parse::<f32>().ok())) {
                        let v = (v + if (vk == VK_RIGHT.0) != pebble_core::i18n::rtl() { s.step } else { -s.step }).clamp(s.min, s.max);
                        let a = (s.commit)(v);
                        self.act(a);
                        return true;
                    }
            }
            VK_UP | VK_DOWN if self.st.select.is_some() => {
                // the open list: the next or previous choice, scrolling a row at its edge
                let items: Vec<u64> = self.hits.iter().filter(|h| h.role == Role::ListItem).map(Hit::id).collect();
                let at = self.focus.and_then(|f| items.iter().position(|&i| i == f));
                let down = vk == VK_DOWN.0;
                match at {
                    None => self.focus = if down { items.first() } else { items.last() }.copied(),
                    Some(i) if down && i + 1 < items.len() => self.focus = Some(items[i + 1]),
                    Some(i) if !down && i > 0 => self.focus = Some(items[i - 1]),
                    _ => self.st.list_scroll = self.st.list_scroll.map(|s| s + if down { 30.0 } else { -30.0 }),
                }
                self.redraw();
                return true;
            }
            VK_NEXT => { let (_, h) = self.client(); self.scroll_by(h * 0.8); return true }
            VK_PRIOR => { let (_, h) = self.client(); self.scroll_by(-h * 0.8); return true }
            VK_HOME => { self.scroll_by(-1e6); return true }
            VK_END => { self.scroll_by(1e6); return true }
            _ => {}
        }
        false
    }

    fn tick(&mut self) {
        if let Some(at) = self.clearing && at.elapsed().as_secs() >= 5 {
            self.clearing = None;
            self.st.local.remove("clearing");
            self.act(Act::ClearHistory);
        }
        // the tour and gallery move all the time, but not while paused or minimised (nothing to see: no frames)
        if self.kind != Kind::Settings && !self.still {
            if self.paused || unsafe { IsIconic(self.hwnd) }.as_bool() { return }
            return self.redraw();
        }
        if self.st.editing.is_some() || self.found.as_ref().is_some_and(|f| f.1.elapsed().as_secs_f32() < 2.0) || self.clearing.is_some() { self.redraw(); }
    }
}

/// The keys of a shortcut as Electron writes them, or None (a modifier alone, or no modifier with an ordinary key).
fn accelerator(vk: u16, down: impl Fn(VIRTUAL_KEY) -> bool) -> Option<String> {
    let key = match vk {
        0x41..=0x5A | 0x30..=0x39 => (vk as u8 as char).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0x20 => "Space".into(), 0x26 => "Up".into(), 0x28 => "Down".into(), 0x25 => "Left".into(), 0x27 => "Right".into(),
        0xC0 => "`".into(), 0xBD => "-".into(), 0xBB => "=".into(), 0xBC => ",".into(), 0xBE => ".".into(), 0xBF => "/".into(),
        _ => return None,
    };
    let mods: Vec<&str> = [(VK_CONTROL, "Control"), (VK_MENU, "Alt"), (VK_SHIFT, "Shift"), (VK_LWIN, "Super")].into_iter()
        .filter(|(k, _)| down(*k) || (*k == VK_LWIN && down(VK_RWIN))).map(|(_, n)| n).collect();
    if mods.is_empty() && !key.starts_with('F') { return None } // a shortcut needs a modifier (an F-key may stand alone)
    Some(mods.into_iter().chain([key.as_str()]).collect::<Vec<_>>().join("+"))
}

extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const RefCell<Inner>;
    if ptr.is_null() { return unsafe { DefWindowProcW(hwnd, msg, wp, lp) } }
    if msg == WM_NCDESTROY {
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0); drop(Rc::from_raw(ptr)); }
        return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
    }
    let cell = unsafe { &*ptr };
    let Ok(mut i) = cell.try_borrow_mut() else { return unsafe { DefWindowProcW(hwnd, msg, wp, lp) } };
    let at = |lp: LPARAM, s: f32| ((lp.0 & 0xffff) as i16 as f32 / s, ((lp.0 >> 16) & 0xffff) as i16 as f32 / s);
    match msg {
        WM_PAINT => { i.on_paint(); LRESULT(0) }
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => { i.redraw(); LRESULT(0) }
        WM_TIMER => { i.tick(); LRESULT(0) }
        WM_DPICHANGED => {
            i.scale = (wp.0 & 0xffff) as f32 / 96.0;
            let r = unsafe { &*(lp.0 as *const RECT) };
            unsafe { let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE); }
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let m = unsafe { &mut *(lp.0 as *mut MINMAXINFO) };
            let min_w = if i.kind == Kind::Settings { 640.0 } else { 420.0 };
            m.ptMinTrackSize = POINT { x: (min_w * i.scale) as i32, y: (420.0 * i.scale) as i32 };
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let p = at(lp, i.scale);
            i.mouse = Some(p);
            if let Some((id, _)) = i.st.dragging.clone() {
                let f = i.hits.iter().find(|h| h.on == On::Slider(id.clone())).map(|h| h.frame);
                if let Some(v) = f.and_then(|f| i.slider_value(&id, p.0, f)) { i.st.dragging = Some((id, v)); }
            }
            if i.selecting && (wp.0 & 1) != 0 && let Some(id) = i.st.editing.clone() {
                let gfx = i.gfx.clone();
                if let Some(f) = i.st.fields.get_mut(&id) { f.click_at(&gfx, p.0, p.1, true); }
                i.t0 = Instant::now();
            }
            unsafe { let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 }); }
            i.redraw();
            LRESULT(0)
        }
        WM_MOUSELEAVE => { i.mouse = None; i.redraw(); LRESULT(0) }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            i.keys = false;
            i.selecting = false;
            unsafe { let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(hwnd)); }
            let (x, y) = at(lp, i.scale);
            match i.hit_at(x, y) {
                Some(h) => {
                    i.press(&h, Some((x, y)));
                    if i.selecting { unsafe { SetCapture(hwnd); } }
                    if msg == WM_LBUTTONDBLCLK && let Some(f) = i.st.editing.clone().and_then(|id| i.st.fields.get_mut(&id)) {
                        f.edit.select_word();
                        i.selecting = false;
                        i.redraw();
                    }
                }
                None => { i.leave_field(); i.st.select = None; i.st.recording = None; i.focus = None; i.redraw(); }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if std::mem::take(&mut i.selecting) { unsafe { let _ = ReleaseCapture(); } }
            if let Some((id, v)) = i.st.dragging.take() {
                unsafe { let _ = ReleaseCapture(); }
                if let Some(a) = i.st.sliders.get(&id).map(|s| (s.commit)(v)) { i.act(a); }
                i.redraw();
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let d = (wp.0 >> 16) as i16 as f32 / 120.0;
            // an open list of choices scrolls itself (drawing clamps it); the page scrolls otherwise
            if i.st.select.is_some() { i.st.list_scroll = Some(i.st.list_scroll.unwrap_or(0.0) - d * 60.0); i.redraw(); } else { i.scroll_by(-d * 56.0); }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            i.keys = true;
            i.t0 = Instant::now(); // the caret stays lit while you type
            if i.key(wp.0 as u16, msg, wp, lp) { LRESULT(0) } else { drop(i); unsafe { DefWindowProcW(hwnd, msg, wp, lp) } }
        }
        WM_CHAR | WM_IME_STARTCOMPOSITION | WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION => {
            if i.st.recording.is_some() { return LRESULT(0) }
            if let Some(id) = i.st.editing.clone() {
                i.t0 = Instant::now();
                let (scale, gfx) = (i.scale, i.gfx.clone());
                let out = match i.st.fields.get_mut(&id) { Some(f) => f.message(&gfx, hwnd, msg, wp, lp, scale), None => pebble_ui::field::Outcome::Ignored };
                if out != pebble_ui::field::Outcome::Ignored { if id == SEARCH { i.scroll = 0.0; } i.redraw(); return LRESULT(0) }
            }
            drop(i);
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        WM_KILLFOCUS => { i.st.recording = None; i.redraw(); LRESULT(0) }
        WM_PRESSED => {
            let h = i.hits.iter().find(|h| h.id() == wp.0 as u64).cloned();
            if let Some(h) = h { i.press(&h, None); }
            LRESULT(0)
        }
        WM_CLOSE => { i.leave_field(); drop(i); unsafe { let _ = DestroyWindow(hwnd); } LRESULT(0) }
        _ => { drop(i); unsafe { DefWindowProcW(hwnd, msg, wp, lp) } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_written_like_electron() {
        let ctrl_alt = |k: VIRTUAL_KEY| k == VK_CONTROL || k == VK_MENU;
        assert_eq!(accelerator(b'P' as u16, ctrl_alt).as_deref(), Some("Control+Alt+P"));
        assert_eq!(accelerator(0x20, ctrl_alt).as_deref(), Some("Control+Alt+Space"));
        assert_eq!(accelerator(b'P' as u16, |_| false), None); // needs a modifier
        assert_eq!(accelerator(0x71, |_| false).as_deref(), Some("F2"));
        assert_eq!(accelerator(VK_CONTROL.0, ctrl_alt), None);
    }
}
