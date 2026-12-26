// Pip's page (ChatPage.svelte, Instant.svelte): one box for everything. Instant answers show above it as you type;
// anything else is a message to Pip, whose answer streams in. The app owns the conversation, the providers and the
// instant answers (pebble-ai, pebble-quick) and pushes `Chat`; the page sends `Do::Chat*` back.
use crate::agents::text_field;
use crate::day::Do;
use crate::icons;
use crate::md;
use crate::pages::Ctx;
use crate::ui::{Action, FieldId, Style, Ui};
use pebble_core::t;
use pebble_core::theme::Color;
use pebble_ui::a11y::Role;
use pebble_ui::layout::Frame;
use windows::core::Result;

#[derive(Clone, Debug, PartialEq)]
pub struct Message { pub id: u64, pub user: bool, pub text: String, pub look: Option<String>, pub acts: Vec<Did> }

/// Something Pip did, or asks to do, under his answer, in words ("Timer: pasta, 10:00").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Did {
    pub id: u64,
    pub text: String,
    pub waiting: bool,
    pub done: bool,
    pub undo: bool,
    /// what became of it when it is not done ("undone", "not done")
    pub note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window { pub hwnd: isize, pub title: String, pub process: String }

/// What shows above the box for the words typed (the app works it out with pebble-quick).
#[derive(Clone, Debug, PartialEq)]
pub enum Instant {
    /// a muted line: a hint, "Translating…", "Enter: ask Pip"
    Note(String),
    /// an answer Enter copies: the big text, a line under it, a colour swatch, "Copied" for a moment
    Answer { text: String, sub: String, swatch: Option<Color>, copied: bool },
    /// "Pick a colour on screen", or its countdown
    Pick(Option<u8>),
    /// running timers: (id, name, seconds left)
    Timers(Vec<(u64, String, i64)>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chat {
    /// Pip's name and who answers
    pub name: String,
    pub provider: String,
    /// false: the provider needs a key
    pub ready: bool,
    pub messages: Vec<Message>,
    pub busy: bool,
    pub error: Option<String>,
    /// the error is "sign in to claude / codex"
    pub sign_in: bool,
    /// the window Pip will see with the next message: (title, process)
    pub look: Option<(String, String)>,
    /// choosing a window to look at
    pub windows: Option<Vec<Window>>,
    pub instant: Option<Instant>,
    /// the answer being read aloud
    pub speaking: Option<u64>,
    /// words the app puts in the box (an example, "timers", a picked colour, "" once sent), applied once per number
    pub set_box: Option<(u64, String)>,
    /// Fix in Word: the fixes for the document Pip sees
    pub word: Option<Word>,
}

impl Chat {
    /// He was asked and has not begun to answer.
    pub fn thinking(&self) -> bool { self.busy && !self.messages.is_empty() && !self.waiting() && self.messages.last().is_none_or(|m| m.user || m.text.is_empty()) }
    /// Pip asks before he does something: the island stays open for it.
    pub fn waiting(&self) -> bool { self.messages.last().is_some_and(|m| m.acts.iter().any(|d| d.waiting)) }
}

/// Fix in Word, as in ChatPage.svelte: reading, the fixes (each ticked or not), what went in, or what went wrong.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Word {
    /// empty until the document is read
    pub doc: String,
    pub fixes: Vec<WordFix>,
    pub busy: bool,
    pub error: Option<String>,
    /// "3 put in as tracked changes, 1 not found (the text changed)"
    pub done: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WordFix { pub find: String, pub replace: String, pub why: String, pub on: bool }

/// The window Pip sees is Word.
pub fn is_word(process: &str) -> bool { process.to_ascii_lowercase().trim_end_matches(".exe") == "winword" }

fn word(ui: &mut Ui, wd: &Word, name: &str, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    let mut cy = y;
    let head = if wd.doc.is_empty() { t("i.word.reading", &[]) } else { t("i.word.fixesFor", &[("doc", &wd.doc)]) };
    ui.text(&head, &pal.font(0.9), x, cy, w, pal.muted)?;
    cy += 24.0;
    let line = |ui: &mut Ui, s: &str, color, cy: f32| -> Result<f32> {
        let l = ui.layout(s, &pal.font(0.9).wrapped(), w)?;
        ui.c.text(&l, x, cy, color);
        Ok(l.height + 8.0)
    };
    if wd.busy && wd.fixes.is_empty() { cy += line(ui, &t("i.word.readingAria", &[("name", name)]), pal.muted, cy)?; }
    if let Some(e) = &wd.error { cy += line(ui, e, pal.error, cy)?; }
    if let Some(d) = &wd.done { cy += line(ui, &t("i.word.done", &[("done", d)]), pal.text, cy)?; }
    if !wd.busy && wd.fixes.is_empty() && wd.error.is_none() && wd.done.is_none() { cy += line(ui, &t("i.word.nothing", &[]), pal.text, cy)?; }
    // shortcut: the first 6 fixes are shown (the AI gives at most 25); a scrolled list when people ask for it
    for (i, f) in wd.fixes.iter().enumerate().take(6) {
        let label = format!("{} → {}", f.find, f.replace);
        ui.checkbox(x, cy, f.on, &label, Action::Do(Do::WordTick(i)))?;
        ui.text(&f.why, &pal.font(0.78), x + 24.0, cy + 21.0, w - 24.0, pal.muted)?;
        cy += 42.0;
    }
    if wd.fixes.len() > 6 { ui.text(&format!("+{} more, not ticked (apply these, then check again)", wd.fixes.len() - 6), &pal.font(0.8), x + 24.0, cy, w - 24.0, pal.muted)?; cy += 20.0; }
    let bw = ui.button(&t("i.common.close", &[]), None, x, cy + 4.0, 0.0, Style::Ghost, Action::Do(Do::WordClose))?;
    if !wd.fixes.is_empty() && !wd.busy && wd.fixes.iter().any(|f| f.on) {
        ui.button(&t("i.word.apply", &[]), Some("check"), x + bw + 8.0, cy, 0.0, Style::Likely, Action::Do(Do::WordApply))?;
    }
    Ok(cy + 44.0 - y)
}

/// The starters on an empty page: what Pip can do, a click away.
const EXAMPLES: [&str; 6] = ["15% of 80", "how much is 100 dollars in euros", "what time is it in Tokyo", "translate good morning to French", "set a timer for 10 minutes", "#53e4ff"];

/// A suggestion for the window Pip sees, by its program (page, code, error, text, sheet, any).
pub fn suggestion(process: &str) -> &'static str {
    let p = process.to_ascii_lowercase();
    let p = p.trim_end_matches(".exe");
    match p {
        "chrome" | "msedge" | "firefox" | "brave" | "opera" | "arc" => "page",
        "code" | "cursor" | "devenv" | "idea64" | "notepad++" => "code",
        "windowsterminal" | "powershell" | "pwsh" | "cmd" | "wezterm-gui" => "error",
        "winword" | "outlook" | "onenote" | "notepad" => "text",
        "excel" => "sheet",
        _ => "any",
    }
}

/// The conversation's height, and while he thinks: Pip himself comes to the place kept for him under it.
const LOG_H: f32 = 190.0;
const THINK_H: (f32, f32) = (118.0, 62.0);
/// the line that says so, with the globe
const THINKS_H: f32 = 24.0;

/// The dots of the globe (22 px) that turns while Pip thinks (Orb.svelte): from its middle, radius, opacity. Fifteen
/// pictures a second.
pub(crate) fn globe(t: f32) -> impl Iterator<Item = (f32, f32, f32, f32)> {
    const N: usize = 64;
    let turn = (t * 15.0).floor() / 15.0 / 0.7 + 0.6;
    (0..N).map(move |i| {
        let y = 1.0 - (i as f32 + 0.5) * 2.0 / N as f32;
        let (r, a) = ((1.0 - y * y).sqrt(), (i as f32 * 2.39996 + turn) % std::f32::consts::TAU);
        let near = (a.sin() * r + 1.0) / 2.0;
        (a.cos() * r * 9.0, y * 9.0, 0.35 + near * 0.75, 0.18 + 0.82 * near)
    })
}

/// The globe right onto the pixels, without Direct2D (see `Surface::tint`).
pub(crate) fn globe_onto(s: &mut pebble_ui::Surface, scale: f32, (x, y): (f32, f32), color: Color, t: f32) {
    let width = s.width as usize;
    for (dx, dy, r, a) in globe(t) {
        let (cx, cy, r) = ((x + dx) * scale, (y + dy) * scale, r * scale);
        let px = |v: f32| (v - r - 0.5).max(0.0) as usize..=(v + r + 0.5).max(0.0) as usize;
        s.tint(color, px(cy).flat_map(|py| px(cx).map(move |px| (px, py))).filter(|p| p.0 < width).map(|(px, py)| {
            let off = (px as f32 + 0.5 - cx).hypot(py as f32 + 0.5 - cy);
            (py * width + px, (r - off + 0.5).clamp(0.0, 1.0) * a * color.a)
        }));
    }
}

pub fn page(ui: &mut Ui, cx: &mut Ctx, chat: &Chat, x: f32, y: f32, w: f32) -> Result<f32> {
    let pal = ui.pal;
    let name = chat.name.as_str();
    // who answers, and Clear
    let pt = ui.layout(&chat.provider, &pal.font(0.85), 200.0)?;
    ui.c.text(&pt, x, y + (26.0 - pt.height) / 2.0, pal.muted);
    if !chat.messages.is_empty() {
        ui.button(&t("i.common.clear", &[]), Some("trash"), x + pt.width + 10.0, y + 1.0, 0.0, Style::Ghost, Action::Do(Do::ChatClear))?;
    }
    let mut cy = y + 36.0;
    if !chat.ready {
        let msg = t("i.chat.needsKey", &[("name", name), ("provider", &chat.provider)]);
        let th = ui.layout(&msg, &pal.font(0.95).wrapped(), w * 0.8)?;
        ui.c.text(&th, x + (w - th.width) / 2.0, cy + 30.0, pal.muted);
        let label = t("i.chat.openSettings", &[]);
        let bw = ui.layout(&label, &pal.font(0.93), 260.0)?.width + 16.0;
        ui.button(&label, None, x + (w - bw) / 2.0, cy + 40.0 + th.height, 0.0, Style::Normal, Action::Do(Do::Settings("chat")))?;
        return Ok(cy + 80.0 + th.height - y)
    }
    if let Some(wd) = &chat.word { return Ok(cy + word(ui, wd, name, x, cy, w)? - y) }
    if let Some(windows) = &chat.windows {
        // which window to look at
        ui.text(&t("i.chat.whichWindow", &[("name", name)]), &pal.font(0.9), x, cy, w, pal.muted)?;
        cy += 24.0;
        for win in windows.iter().take(7) {
            let f = Frame { x, y: cy, w, h: 30.0 };
            if ui.hovered(f) { ui.rect(x, cy, w, 30.0, 10.0, pal.s2)?; }
            let pw = ui.layout(&win.process, &pal.font(0.8), 160.0)?.width;
            ui.text(&win.title, &pal.font(0.92).semibold(), x + 10.0, cy + 6.0, w - pw - 36.0, pal.text)?;
            ui.text(&win.process, &pal.font(0.8), x + w - pw - 10.0, cy + 8.0, 160.0, pal.muted)?;
            ui.hit(f, Action::Do(Do::ChatLook(win.hwnd)), &win.title, Role::Button)?;
            cy += 32.0;
        }
        ui.button(&t("i.common.cancel", &[]), None, x, cy + 2.0, 0.0, Style::Ghost, Action::Do(Do::ChatLook(0)))?;
        return Ok(cy + 34.0 - y)
    }

    // the conversation, newest at the bottom, scrolled with the wheel
    let thinking = chat.thinking();
    let log = Frame { x, y: cy, w, h: if thinking { THINK_H.0 - THINKS_H } else { LOG_H } };
    if chat.messages.is_empty() {
        let th = ui.layout(&t("i.chat.empty", &[("name", name)]), &pal.font(0.92).wrapped(), w * 0.8)?;
        ui.c.text(&th, x + (w - th.width) / 2.0, cy + 14.0, pal.muted);
        starters(ui, cx, x, cy + 26.0 + th.height, w)?;
    } else {
        let clip = ui.c.gfx.rrect(log.x - 2.0, log.y, log.w + 4.0, log.h, 0.0, 0.0)?;
        // an answer that hasn't begun is Pip thinking, not an empty bubble
        let shown: Vec<&Message> = chat.messages.iter().filter(|m| m.user || !m.text.is_empty() || !m.acts.is_empty()).collect();
        let mut bubbles = Vec::with_capacity(shown.len());
        let mut total = 0.0;
        for m in &shown { let b = bubble(ui, m, w)?; total += b.h + 8.0; bubbles.push(b); }
        let landed = land(cx, chat, &shown, &bubbles);
        cx.views.chat_scroll_max = (total - log.h).max(0.0);
        cx.views.chat_scroll = cx.views.chat_scroll.min(cx.views.chat_scroll_max);
        // from the bottom up: scroll 0 shows the newest words
        let mut by = log.y + log.h.max(total) - total - (cx.views.chat_scroll_max - cx.views.chat_scroll);
        let (pal, mouse, focus, glide) = (ui.pal, ui.mouse, ui.focus, ui.glide);
        let hits = &mut *ui.hits;
        ui.c.layer(&clip, 1.0, |c| -> Result<()> {
            let mut inner = Ui { c, pal, hits, mouse, focus, pressed: None, glide };
            for (m, b) in shown.iter().zip(&bubbles) {
                if by + b.h >= log.y && by <= log.y + log.h { draw_bubble(&mut inner, chat, m, b, x, by, w, log, if cx.views.land.as_ref().is_some_and(|l| l.0 == m.id) { &landed } else { &[] })?; }
                by += b.h + 8.0;
            }
            Ok(())
        })??;
    }
    cy += log.h + 6.0;
    if thinking {
        cx.views.globe.set(Some((x + 17.0, cy + 8.0)));
        ui.text(&t("i.chat.thinking", &[("name", name)]), &pal.font(1.0), x + 37.0, cy - 1.0, w - 40.0, pal.muted)?;
        cy += THINKS_H;
        cx.stage = Some(cy + THINK_H.1 / 2.0);
        let frame = Frame { x, y: cy, w, h: THINK_H.1 };
        ui.hits.push(crate::ui::Hit { frame, action: Action::Do(Do::ChatStop), label: t("i.chat.thinking", &[("name", name)]), role: Role::Status, toggled: None, value: None });
        cy += THINK_H.1;
    }
    if let Some(e) = &chat.error {
        let et = ui.layout(e, &pal.font(0.82), w - 90.0)?;
        ui.c.text(&et, x, cy, pal.error);
        let ew = et.width;
        if chat.sign_in { ui.button(&t("i.chat.signIn", &[]), None, x + ew + 8.0, cy - 4.0, 0.0, Style::Ghost, Action::Do(Do::ChatSignIn))?; }
        cy += 22.0;
    }
    if let Some((title, process)) = &chat.look {
        // the window Pip sees, a suggestion for it, and remove
        icons::draw(ui.c, "eye", x, cy + 3.0, 13.0, pal.text)?;
        let typed = cx.fields.get(&FieldId::Chat).is_some_and(|f| !f.edit.text.is_empty());
        let s = t(&format!("i.chat.s.{}", suggestion(process)), &[]);
        // Word's chip is Fix in Word
        let (s, act) = if is_word(process) { (t("i.chat.fixWord", &[]), Do::WordCheck) } else { (s.clone(), Do::ChatSetBox(s)) };
        let typed = typed && act != Do::WordCheck;
        let sw = if typed { 0.0 } else { ui.layout(&s, &pal.font(0.8), 240.0)?.width + 20.0 };
        let st = ui.layout(&t("i.chat.sees", &[("name", name), ("title", title)]), &pal.font(0.86), w - sw - 60.0)?;
        ui.c.text(&st, x + 18.0, cy + 1.0, pal.text);
        let tw = st.width;
        if !typed {
            let f = Frame { x: x + 26.0 + tw, y: cy, w: sw, h: 20.0 };
            ui.rect(f.x, f.y, f.w, f.h, 10.0, pal.accent.alpha(if ui.hovered(f) { 0.4 } else { 0.25 }))?;
            ui.text(&s, &pal.font(0.8), f.x + 10.0, f.y + 2.0, sw, pal.text)?;
            ui.hit(f, Action::Do(act), &s, Role::Button)?;
        }
        ui.icon_button("close", &t("i.chat.removeWindow", &[]), x + w - 22.0, cy - 1.0, 22.0, Style::Ghost, Action::Do(Do::ChatLook(0)))?;
        cy += 26.0;
    }
    if let Some(i) = &chat.instant { cy += instant(ui, chat, i, x, cy, w, cx.now)? + 6.0; }
    // the box is one piece: Look, Speak, the words, Send or Stop
    let b = 34.0;
    let whole = Frame { x, y: cy, w, h: b + 8.0 };
    pal.card(ui.c, whole, 21.0, None)?;
    ui.icon_button("eye", &t("i.chat.look", &[]), x + 4.0, cy + 4.0, b, Style::Ghost, Action::Do(Do::ChatWindows))?;
    ui.icon_button("mic", &t("i.chat.speak", &[]), x + b + 6.0, cy + 4.0, b, Style::Ghost, Action::Do(Do::ChatDictate))?;
    let fx = x + 2.0 * b + 8.0;
    text_field(ui, cx.fields, FieldId::Chat, &t("i.chat.message", &[("name", name)]), fx, cy, w - fx + x - b - 8.0, b + 8.0, true)?;
    if let Some(f) = cx.fields.get_mut(&FieldId::Chat) {
        f.bare = true;
        if f.focused { pal.focus_ring(ui.c, whole, 21.0)?; }
    }
    // Send and Stop take each other's place
    let send = Frame { x: x + w - b - 4.0, y: cy + 4.0, w: b, h: b };
    let (label, act) = if chat.busy { (t("i.common.stop", &[]), Do::ChatStop) } else { (t("i.chat.send", &[]), Do::ChatEnter(String::new())) };
    let hover = ui.hovered(send);
    ui.c.circle(send.x + b / 2.0, send.y + b / 2.0, b / 2.0, if hover { pal.accent.mix(Color::rgb(255, 255, 255), 0.12) } else { pal.accent });
    pal.raise(ui.c, send, b / 2.0)?;
    ui.swap_icon("send", chat.busy, ("stop", "send"), send.x + 8.5, send.y + 8.5, 17.0, pal.on_accent)?;
    ui.hit(send, Action::Do(act), &label, Role::Button)?;
    Ok(cy + b + 14.0 - y)
}

fn starters(ui: &mut Ui, cx: &mut Ctx, x: f32, y: f32, w: f32) -> Result<()> {
    let pal = ui.pal;
    let mut items: Vec<(Option<&str>, String, Do)> = EXAMPLES.iter().map(|e| (None, e.to_string(), Do::ChatSetBox(e.to_string()))).collect();
    items.push((Some("eye"), t("i.chat.startLook", &[]), Do::ChatWindows));
    items.push((Some("chat"), t("i.chat.startExplain", &[]), Do::ChatSetBox(t("i.chat.startExplainText", &[]))));
    items.push((Some("mic"), t("i.chat.speak", &[]), Do::ChatDictate));
    // wrapped rows, each centred
    let font = pal.font(0.82);
    let mut rows: Vec<Vec<(f32, usize)>> = vec![vec![]];
    let mut rw = 0.0;
    for (i, (icon, label, _)) in items.iter().enumerate() {
        let bw = ui.layout(label, &font, 300.0)?.width + 24.0 + if icon.is_some() { 18.0 } else { 0.0 };
        if rw + bw > w && rw > 0.0 { rows.push(vec![]); rw = 0.0; }
        rows.last_mut().expect("one row").push((bw, i));
        rw += bw + 6.0;
    }
    let mut ry = y;
    for row in rows.iter().take(4) {
        let total: f32 = row.iter().map(|(bw, _)| bw + 6.0).sum::<f32>() - 6.0;
        let mut bx = x + (w - total) / 2.0;
        for (bw, i) in row {
            let (icon, label, d) = &items[*i];
            let f = Frame { x: bx, y: ry, w: *bw, h: 26.0 };
            pal.sheet(ui.c, f, 13.0, ui.hovered(f).then_some(pal.s2))?;
            let mut tx = bx + 12.0;
            if let Some(name) = icon { icons::draw(ui.c, name, tx, ry + 7.0, 12.0, pal.text)?; tx += 18.0; }
            ui.text(label, &font, tx, ry + 5.0, 300.0, pal.text)?;
            ui.hit(f, Action::Do(d.clone()), label, Role::Button)?;
            bx += bw + 6.0;
        }
        ry += 32.0;
    }
    let _ = cx;
    Ok(())
}

/// A message laid out: its size, the window it came with, and its words (Pip's as Markdown).
struct Bubble { w: f32, h: f32, look: Option<pebble_ui::gfx::Text>, body: Body, body_h: f32, acts: Vec<pebble_ui::gfx::Text> }
enum Body { Words(pebble_ui::gfx::Text), Md(md::Laid) }

/// Your words sit on a plate; Pip's are larger and have none: (font, most of the width, left, right, top and bottom).
fn dress(user: bool) -> (f32, f32, f32, f32, f32) { if user { (1.0, 0.85, 12.0, 12.0, 8.0) } else { (1.14, 0.94, 6.0, 30.0, 4.0) } }

fn bubble(ui: &Ui, m: &Message, w: f32) -> Result<Bubble> {
    let pal = ui.pal;
    let (size, most, left, right, edge) = dress(m.user);
    let (max, pad) = (w * most, left + right);
    let inner = max - pad;
    let look = m.look.as_ref().map(|title| ui.layout(title, &pal.font(0.75), inner - 16.0)).transpose()?;
    let top = if look.is_some() { 18.0 } else { 0.0 };
    let (body, bw, bh) = if m.user {
        let tt = ui.layout(&m.text, &pal.font(size).wrapped(), inner)?;
        let (w, h) = (tt.width, tt.height);
        (Body::Words(tt), w, h)
    } else {
        let l = md::lay(ui.c.gfx, &pal.font(size), &m.text, inner)?;
        let (w, h) = (l.w, if m.text.is_empty() { 0.0 } else { l.h.max(16.0) });
        (Body::Md(l), w, h)
    };
    let lw = look.as_ref().map_or(0.0, |t| t.width + 16.0);
    let font = pal.font(ACT_FONT);
    let side = |d: &Did| -> Result<f32> { Ok(if d.waiting { 0.0 } else { 20.0 + if d.undo { ui.layout(&t("i.act.undo", &[]), &pal.font(0.93), 120.0)?.width + 22.0 } else if d.note.is_empty() { 0.0 } else { ui.layout(&d.note, &font, 120.0)?.width + 8.0 } }) };
    let (mut acts, mut aw, mut ah) = (Vec::with_capacity(m.acts.len()), 0.0f32, 0.0);
    for d in &m.acts {
        let s = side(d)?;
        // a question shows whole; what was done stays on one line
        let l = ui.layout(&d.text, &if d.waiting { font.clone().wrapped() } else { font.clone() }, inner - 24.0 - s)?;
        aw = aw.max(l.width + 24.0 + s).max(if d.waiting { ASK_W } else { 0.0 });
        ah += act_h(d, &l) + 6.0;
        acts.push(l);
    }
    if bh == 0.0 && ah > 0.0 { ah -= 6.0; }
    Ok(Bubble { w: (bw.max(lw).max(aw) + pad).min(max).max(44.0), h: 2.0 * edge + top + bh + ah, look, body, body_h: bh, acts })
}

const ACT_FONT: f32 = 0.86;
/// room for "Do it" and "Not now" side by side
const ASK_W: f32 = 190.0;

/// A thing Pip did is one line; one he asks for has its two buttons under it.
fn act_h(d: &Did, text: &pebble_ui::gfx::Text) -> f32 { if d.waiting { text.height + 54.0 } else { 28.0 } }

/// What Pip did, or asks to do, on its own plate in his answer.
fn act(ui: &mut Ui, d: &Did, text: &pebble_ui::gfx::Text, x: f32, y: f32, w: f32, log: Frame) -> Result<()> {
    let pal = ui.pal;
    let h = act_h(d, text);
    let plate = Frame { x, y, w, h };
    if d.waiting { pal.card(ui.c, plate, 12.0, Some(pal.s1))?; } else { pal.sheet(ui.c, plate, 12.0, None)?; }
    // a button half out of the page's view takes no clicks
    let whole = |by: f32, bh: f32| by >= log.y && by + bh <= log.y + log.h;
    if d.waiting {
        ui.c.text(text, x + 12.0, y + 9.0, pal.text);
        let by = y + text.height + 16.0;
        if whole(by, 30.0) {
            let bw = ui.button(&t("i.act.yes", &[]), None, x + 10.0, by, 0.0, Style::Likely, Action::Do(Do::ChatAnswer(d.id, true)))?;
            ui.button(&t("i.act.no", &[]), None, x + 18.0 + bw, by + 3.0, 0.0, Style::Ghost, Action::Do(Do::ChatAnswer(d.id, false)))?;
        }
        return Ok(())
    }
    icons::draw(ui.c, if d.done { "check" } else { "close" }, x + 12.0, y + 8.0, 12.0, if d.done { pal.done } else { pal.muted })?;
    ui.c.text(text, x + 32.0, y + (h - text.height) / 2.0, if d.done { pal.text } else { pal.muted });
    let ex = x + 32.0 + text.width;
    if d.undo { if whole(y + 2.0, 24.0) { ui.button(&t("i.act.undo", &[]), None, ex + 4.0, y + 2.0, 0.0, Style::Ghost, Action::Do(Do::ChatUndo(d.id)))?; } }
    else if !d.note.is_empty() { ui.text(&d.note, &pal.font(ACT_FONT), ex + 8.0, y + (h - text.height) / 2.0, 120.0, pal.muted)?; }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_bubble(ui: &mut Ui, chat: &Chat, m: &Message, b: &Bubble, x: f32, y: f32, w: f32, log: Frame, landed: &[f32]) -> Result<()> {
    let pal = ui.pal;
    let (_, _, left, right, edge) = dress(m.user);
    let bx = if m.user { x + w - b.w } else { x };
    if m.user {
        let shape = ui.c.gfx.path().and_then(|mut p| {
            // 14 px corners, the one by the speaker 5 px
            let (r, s) = (14.0, 5.0);
            let (x0, y0, x1, y1) = (bx, y, bx + b.w, y + b.h);
            p.move_to(x0 + r, y0);
            p.line_to(x1 - r, y0); p.arc_to(r, r, 0.0, false, true, x1, y0 + r);
            p.line_to(x1, y1 - s); p.arc_to(s, s, 0.0, false, true, x1 - s, y1);
            p.line_to(x0 + r, y1); p.arc_to(r, r, 0.0, false, true, x0, y1 - r);
            p.line_to(x0, y0 + r); p.arc_to(r, r, 0.0, false, true, x0 + r, y0);
            p.close();
            p.finish()
        })?;
        ui.c.fill_vertical(&shape, y, pal.accent.alpha(0.46), y + b.h, pal.accent.alpha(0.32))?;
        ui.c.stroke_vertical(&shape, y, pal.text.alpha(0.24), y + 14.0, pal.stroke, 0.8)?;
    }
    let fg = pal.text;
    let mut ty = y + edge;
    if let Some(lt) = &b.look {
        icons::draw(ui.c, "eye", bx + left, ty + 1.0, 11.0, fg.alpha(0.8))?;
        ui.c.text(lt, bx + left + 16.0, ty, fg.alpha(0.8));
        ty += 18.0;
    }
    match &b.body {
        Body::Words(tt) => ui.c.text(tt, bx + left, ty, fg),
        Body::Md(l) => md::draw(ui.c, l, bx + left, ty, fg, pal.s1, landed)?,
    }
    let mut ay = ty + b.body_h + if b.body_h > 0.0 { 6.0 } else { 0.0 };
    for (d, text) in m.acts.iter().zip(&b.acts) {
        act(ui, d, text, bx + left, ay, b.w - left - right, log)?;
        ay += act_h(d, text) + 6.0;
    }
    let streaming = chat.busy && chat.messages.last().is_some_and(|l| l.id == m.id);
    if !m.user && !streaming && !m.text.is_empty() {
        // read aloud (or stop reading)
        let on = chat.speaking == Some(m.id);
        let f = Frame { x: bx + b.w - 26.0, y: y + 6.0, w: 20.0, h: 20.0 };
        if f.y + f.h <= log.y + log.h && f.y >= log.y {
            let c = if on { pal.accent_text } else if ui.hovered(f) { pal.text } else { pal.text.alpha(0.5) };
            icons::draw(ui.c, "speaker", f.x + 4.0, f.y + 4.0, 12.0, c)?;
            let label = if on { t("i.chat.stopReading", &[]) } else { t("i.chat.read", &[]) };
            ui.hit(f, Action::Do(Do::ChatSay(m.id)), &label, Role::Button)?;
            ui.toggled(on);
        }
    }
    Ok(())
}

/// The words of the answer you watch arrive fade in one after another (land.ts): how far each has come. An answer that
/// was there already just shows.
/// shortcut: they fade without Electron's blur, a blurred layer per word if the fade ever looks plain
fn land(cx: &mut Ctx, chat: &Chat, shown: &[&Message], bubbles: &[Bubble]) -> Vec<f32> {
    let Some((m, Body::Md(l))) = shown.last().zip(bubbles.last().map(|b| &b.body)).filter(|(m, _)| !m.user && !cx.reduced) else { return vec![] };
    if cx.views.land.as_ref().is_none_or(|l| l.0 != m.id) {
        if !chat.busy { return vec![] }
        cx.views.land = Some((m.id, vec![]));
    }
    let Some((_, births)) = &mut cx.views.land else { return vec![] };
    let n = l.parts.iter().map(|p| p.words.len()).sum::<usize>();
    let old = births.len();
    births.truncate(n);
    for i in old..n { births.push(cx.t + (i - old).min(20) as f32 * 0.024); }
    let ends = births.iter().fold(0.0f32, |a, b| a.max(*b)) + 0.45;
    if ends > cx.t { cx.views.moves_until = cx.views.moves_until.max(ends); }
    births.iter().map(|b| ((cx.t - b) / 0.45).clamp(0.0, 1.0)).collect()
}

/// The instant answer above the box; returns its height.
fn instant(ui: &mut Ui, chat: &Chat, i: &Instant, x: f32, y: f32, w: f32, now_ms: i64) -> Result<f32> {
    let pal = ui.pal;
    let _ = (chat, now_ms);
    let note = |ui: &mut Ui, s: &str| -> Result<f32> {
        pal.card(ui.c, Frame { x, y, w, h: 36.0 }, 14.0, None)?;
        ui.text(s, &pal.font(0.88), x + 14.0, y + 9.0, w - 28.0, pal.muted)?;
        Ok(36.0)
    };
    match i {
        Instant::Note(s) => note(ui, s),
        Instant::Pick(Some(n)) => note(ui, &t("i.quick.pickIn", &[("n", &n.to_string())])),
        Instant::Pick(None) => {
            let f = Frame { x, y, w, h: 38.0 };
            ui.card(f, 14.0, ui.hovered(f))?;
            icons::draw(ui.c, "eye", x + 14.0, y + 11.0, 16.0, pal.text)?;
            let label = t("i.quick.pick", &[]);
            ui.text(&label, &pal.font(0.95).semibold(), x + 38.0, y + 9.0, w - 50.0, pal.text)?;
            ui.hit(f, Action::Do(Do::ChatEnter(String::new())), &label, Role::Button)?;
            Ok(38.0)
        }
        Instant::Timers(list) if list.is_empty() => note(ui, &t("i.quick.noTimers", &[])),
        Instant::Timers(list) => {
            let h = 8.0 + list.len().min(4) as f32 * 30.0;
            pal.card(ui.c, Frame { x, y, w, h }, 14.0, None)?;
            for (k, (id, name, left)) in list.iter().take(4).enumerate() {
                let ry = y + 4.0 + k as f32 * 30.0;
                icons::draw(ui.c, "focus", x + 14.0, ry + 8.0, 14.0, pal.text)?;
                let name = if name.is_empty() { t("i.timer.name", &[]) } else { name.clone() };
                ui.text(&name, &pal.font(0.92), x + 36.0, ry + 6.0, w - 200.0, pal.text)?;
                let clock = clock(*left);
                let ct = ui.layout(&clock, &pal.font(0.95).semibold(), 120.0)?;
                ui.c.text(&ct, x + w - 80.0 - ct.width, ry + 6.0, pal.text);
                ui.button(&t("i.quick.stop", &[]), None, x + w - 66.0, ry + 3.0, 0.0, Style::Ghost, Action::Do(Do::TimerStop(*id)))?;
            }
            Ok(h)
        }
        Instant::Answer { text, sub, swatch, copied } => {
            let long = text.chars().count() > 60;
            let font = if long { pebble_ui::gfx::Font::new("Cascadia Mono", pal.size * 0.88).lines(6) } else { pal.font(1.4).semibold().lines(3) };
            let hint = if *copied { t("i.quick.copied", &[]) } else { t("i.quick.enter", &[]) };
            let ht = ui.layout(&hint, &pal.font(0.75), 160.0)?;
            let sx = if swatch.is_some() { 34.0 } else { 0.0 };
            let at = ui.layout(text, &font, w - 28.0 - sx - ht.width - 10.0)?;
            let st = if sub.is_empty() { None } else { Some(ui.layout(sub, &pal.font(0.8).lines(2), w - 28.0)?) };
            let h = 16.0 + at.height + st.as_ref().map_or(0.0, |s| s.height + 2.0);
            let f = Frame { x, y, w, h };
            ui.card(f, 14.0, ui.hovered(f))?;
            if let Some(c) = swatch { ui.rect(x + 14.0, y + 8.0 + (at.height - 24.0).max(0.0) / 2.0, 24.0, 24.0, 7.0, *c)?; }
            ui.c.text(&at, x + 14.0 + sx, y + 8.0, if *copied { pal.accent_text } else { pal.text });
            ui.c.text(&ht, x + w - 14.0 - ht.width, y + 8.0 + (at.height - ht.height) / 2.0, pal.muted);
            if let Some(st) = st { ui.c.text(&st, x + 14.0, y + 10.0 + at.height, pal.muted); }
            ui.hit(f, Action::Do(Do::ChatEnter(String::new())), text, Role::Button)?;
            Ok(h)
        }
    }
}

/// 75 → "1:15", 3700 → "1:01:40"
pub fn clock(s: i64) -> String {
    let s = s.max(0);
    let (h, m, x) = (s / 3600, s % 3600 / 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{x:02}") } else { format!("{m}:{x:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_by_program() {
        assert_eq!(suggestion("chrome.exe"), "page");
        assert_eq!(suggestion("Code"), "code");
        assert_eq!(suggestion("WindowsTerminal.exe"), "error");
        assert_eq!(suggestion("EXCEL.EXE"), "sheet");
        assert_eq!(suggestion("spotify"), "any");
    }

    #[test]
    fn the_globe_turns_fifteen_times_a_second_inside_its_place() {
        assert_eq!(globe(1.0).collect::<Vec<_>>(), globe(1.05).collect::<Vec<_>>());
        assert_ne!(globe(1.0).collect::<Vec<_>>(), globe(1.1).collect::<Vec<_>>());
        assert!(globe(7.3).all(|(x, y, r, a)| x.hypot(y) + r < 11.0 && a <= 1.0));
    }

    #[test]
    fn clocks() {
        assert_eq!(clock(75), "1:15");
        assert_eq!(clock(3700), "1:01:40");
        assert_eq!(clock(-3), "0:00");
    }
}
