// The welcome tour (app/renderer/welcome): language → which AIs → terminals → try the island → a few more things →
// all set (and Pip's name). Every choice saves at once, like in Settings; closing early keeps what was chosen so far.
// Also the Pip gallery: every mood and outfit, large.
use crate::ui::{On, Ui};
use crate::{Act, View, set, t, tv};
use pebble_island::pip::{self, Mood, PipLook};
use pebble_ui::layout::Frame;
use pebble_ui::Color;
use serde_json::json;
use windows::core::Result;

pub const STEPS: usize = 6;
const DEMO: usize = 3;
/// what you can try on the real island, in the demo's order
pub const TRIED: [&str; 4] = ["open", "close", "tuck", "back"];
const LOOP: f32 = 11.0;

fn keys(k: &str) -> String { crate::tabs::keys_label(k) }

/// Pip, bobbing and blinking (t: seconds since the window opened).
#[allow(clippy::too_many_arguments)]
fn pip_at(ui: &mut Ui, v: &View, x: f32, y: f32, size: f32, mood: Mood, outfit: Option<&str>, t: f32, still: bool) -> Result<()> {
    let p = &v.settings.pip;
    let (body, visor) = pip::colors(&p.look, &p.body, &p.visor, &v.theme.tokens);
    let blink = if (t % 3.6) < 0.14 { (1.0 - 2.0 * ((t % 3.6) / 0.14)).abs() } else { 1.0 };
    let bob = if still { 0.0 } else { (t * 2.0).sin() * 2.0 };
    let pearl = crate::tabs::pearl_of(ui, p, mood == Mood::Happy);
    pip::draw(ui.c, &PipLook { pearl, x, y: y + bob, size, mood, color: pip::resting_eyes(ui.pal.text, visor), body, visor, open: if still { 1.0 } else { blink }, t, outfit, ..Default::default() })
}

/// One step of the tour in a window w × h (secs: since it opened, for Pip and the demo).
#[allow(clippy::too_many_arguments)]
pub fn welcome(ui: &mut Ui, v: &View, step: usize, tried: &[String], secs: f32, paused: bool, still: bool, w: f32, h: f32) -> Result<()> {
    let s = &v.settings;
    let pip_name = s.pip.name.as_str();
    let cx = w / 2.0;
    let mood = if step == STEPS - 1 { Mood::Happy } else if step == 0 { Mood::Idle } else { Mood::Curious };
    if step != DEMO { pip_at(ui, v, cx, 64.0, 52.0, mood, None, secs, still)?; ui.y = 124.0; } else { ui.y = 24.0; }
    let head = |ui: &mut Ui, s: &str| -> Result<()> {
        let f = ui.pal.font(1.5).semibold().wrapped();
        let tx = ui.layout(s, &f, w - 80.0)?;
        ui.c.text(&tx, cx - tx.width / 2.0, ui.y, ui.pal.text);
        ui.hit(Frame { x: cx - tx.width / 2.0, y: ui.y, w: tx.width, h: tx.height }, On::Local(String::new()), s, pebble_ui::a11y::Role::Heading)?;
        ui.y += tx.height + 8.0;
        Ok(())
    };
    let para = |ui: &mut Ui, s: &str| -> Result<()> {
        let f = ui.pal.font(1.0).wrapped();
        let tx = ui.layout(s, &f, 420.0_f32.min(w - 80.0))?;
        ui.c.text(&tx, cx - tx.width / 2.0, ui.y, ui.pal.muted);
        ui.y += tx.height + 18.0;
        Ok(())
    };
    // a list in a card, 380 wide
    let (lx, lw) = (cx - 200.0, 400.0);
    match step {
        0 => {
            head(ui, &t("welcome.hello"))?;
            para(ui, &t("welcome.helloHint"))?;
            let tx = ui.layout(&t("welcome.language"), &ui.pal.font(1.0), w)?;
            ui.c.text(&tx, cx - tx.width / 2.0, ui.y, ui.pal.text);
            ui.y += tx.height + 8.0;
            ui.select(Frame { x: cx - 120.0, y: ui.y, w: 240.0, h: 32.0 }, "language", &t("welcome.language"), pebble_core::i18n::languages().find(|l| l.0 == s.general.language).map_or("English", |l| l.1), crate::tabs::languages(v))?;
        }
        1 => {
            head(ui, &t("welcome.agents"))?;
            para(ui, &t("welcome.agentsHint"))?;
            (ui.x, ui.w) = (lx, lw);
            ui.card()?;
            let found: Vec<_> = v.agents.iter().filter(|g| g.available || g.connected).collect();
            if found.is_empty() {
                let list = v.agents.iter().map(|g| g.name.as_str()).collect::<Vec<_>>().join(", ");
                ui.row(&tv("welcome.noAgents", &[("list", &list)]), None, None, 0.0, 0.0)?;
            }
            for g in found { ui.switch_row(&g.name, None, g.connected, Act::Agent(g.id.clone()))?; }
            ui.end()?;
        }
        2 => {
            head(ui, &t("welcome.terminals"))?;
            para(ui, &t("welcome.terminalsHint"))?;
            (ui.x, ui.w) = (lx, lw);
            ui.card()?;
            for (id, on) in &v.terminals {
                let name = match id.as_str() { "powershell" => "Windows PowerShell", "pwsh" => "PowerShell 7", "bash" => "Git Bash", x => x };
                ui.switch_row(name, Some(&t("terminals.newOnly")), *on, Act::Terminal(id.clone()))?;
            }
            ui.end()?;
        }
        DEMO => {
            head(ui, &t("welcome.how"))?;
            let screen = Frame { x: cx - 180.0, y: ui.y, w: 360.0, h: 150.0 };
            let turned = ui.c.turned(); // a small screen looks the same in every language
            if turned { ui.c.turn(screen.x, screen.w); }
            demo(ui, v, screen, if paused { 2.0 } else { secs % LOOP }, still || paused)?;
            if turned { ui.c.turn(screen.x, screen.w); }
            ui.y += 160.0;
            let f = ui.pal.font(0.86);
            let tx = ui.layout(&t("demo.try"), &f, w - 80.0)?;
            ui.c.text(&tx, cx - tx.width / 2.0, ui.y, ui.pal.accent_text);
            ui.y += tx.height + 8.0;
            let caption = if paused { usize::MAX } else { caption_at(secs % LOOP) };
            let open = if s.island.open_on == "click" { t("demo.openClick") } else { t("demo.openHover") };
            for (i, c) in [open, t("demo.close"), t("demo.tuck"), t("demo.back")].into_iter().enumerate() {
                let did = tried.iter().any(|x| x == TRIED[i]);
                let row = Frame { x: lx, y: ui.y, w: lw, h: 26.0 };
                if i == caption { ui.rect(row.x, row.y, row.w, row.h, 8.0, ui.pal.accent.alpha(0.18))?; }
                let label = if did { format!("✓ {c}") } else { c };
                let color = if did { ui.pal.done } else if i == caption { ui.pal.text } else { ui.pal.muted };
                ui.text(&label, &ui.pal.font(0.93), row.x + 10.0, row.y + 4.0, row.w - 20.0, color)?;
                ui.y += 28.0;
            }
            ui.y += 6.0;
            let k = tv("demo.keys", &[("toggle", &keys(&s.general.toggle_shortcut)), ("tuck", &keys(&s.general.tuck_shortcut))]);
            let tx = ui.layout(&k, &ui.pal.font(0.86).wrapped(), w - 80.0)?;
            ui.c.text(&tx, cx - tx.width / 2.0, ui.y, ui.pal.muted);
            ui.y += tx.height + 6.0;
            let label = t(if paused { "demo.play" } else { "demo.pause" });
            let bw = ui.button_size(&label)?;
            ui.button(cx - bw / 2.0, ui.y, &label, On::Local("welcome:pause".into()), false, false)?;
        }
        4 => {
            head(ui, &t("welcome.more"))?;
            para(ui, &t("welcome.moreHint"))?;
            (ui.x, ui.w) = (lx, lw);
            ui.card()?;
            let themes = ["auto", "default", "mist"].map(|th| (t(&format!("theme.{th}")), s.theme == th, set("theme", json!(th)))).to_vec();
            ui.select_row(&t("look.theme"), None, "theme", themes)?;
            ui.switch_row(&t("well.water"), None, s.wellness.water, set("wellness.water", json!(!s.wellness.water)))?;
            ui.switch_row(&t("well.stand"), None, s.wellness.stand, set("wellness.stand", json!(!s.wellness.stand)))?;
            ui.switch_row(&t("extras.screenTime"), None, s.screen_time.enabled, set("screenTime.enabled", json!(!s.screen_time.enabled)))?;
            ui.switch_row(&t("prayer.enabled"), Some(&t("welcome.prayerCity")), s.prayer.enabled, set("prayer.enabled", json!(!s.prayer.enabled)))?;
            ui.end()?;
        }
        _ => {
            let typed = ui.st.fields.get("pip.name").map(|f| f.edit.text.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or(pip_name.to_string());
            head(ui, &tv("welcome.ready", &[("name", &typed)]))?;
            para(ui, &tv("welcome.readyHint", &[("toggle", &keys(&s.general.toggle_shortcut)), ("buddy", &keys(&s.general.buddy_shortcut))]))?;
            let tx = ui.layout(&t("welcome.nameOptional"), &ui.pal.font(0.93).wrapped(), w - 80.0)?;
            ui.c.text(&tx, cx - tx.width / 2.0, ui.y, ui.pal.text);
            ui.y += tx.height + 8.0;
            ui.field(Frame { x: cx - 120.0, y: ui.y, w: 240.0, h: 34.0 }, "pip.name", &t("pip.name"), pip_name, "Pip", |x| {
                let n: String = x.trim().chars().take(24).collect();
                (!n.is_empty()).then(|| set("pip.name", json!(n)))
            })?;
        }
    }

    // footer: the dots, Back, Skip, Next or Start
    let fy = h - 54.0;
    for i in 0..STEPS {
        let on = i == step;
        let dw = if on { 20.0 } else { 7.0 };
        let x = 40.0 + (0..i).map(|j| if j == step { 26.0 } else { 13.0 }).sum::<f32>();
        ui.rect(x, fy + 12.0, dw, 7.0, 3.5, if on { ui.pal.accent } else { ui.pal.text.alpha(0.22) })?;
    }
    ui.hit(Frame { x: 40.0, y: fy + 8.0, w: 120.0, h: 16.0 }, On::Local(String::new()), &tv("welcome.step", &[("n", &(step + 1).to_string()), ("total", &STEPS.to_string())]), pebble_ui::a11y::Role::Image)?;
    let last = step == STEPS - 1;
    let go = t(if last { "welcome.done" } else { "welcome.next" });
    let mut x = w - 40.0 - ui.button_size(&go)?;
    ui.button(x, fy, &go, On::Local(if last { "welcome:done".into() } else { "welcome:next".into() }), true, false)?;
    if !last {
        let skip = t("welcome.skip");
        x -= ui.button_size(&skip)? + 8.0;
        ui.button(x, fy, &skip, On::Local("welcome:skip".into()), false, false)?;
    }
    if step > 0 && !last {
        let back = t("welcome.back");
        x -= ui.button_size(&back)? + 8.0;
        ui.button(x, fy, &back, On::Local("welcome:back".into()), false, false)?;
    }
    Ok(())
}

/// The demo's timeline (IslandDemo.svelte): which caption is lit at t seconds into the 11 s loop.
fn caption_at(t: f32) -> usize { if t < 3.3 { 0 } else if t < 5.4 { 1 } else if t < 8.0 { 2 } else { 3 } }

/// A small screen where a cursor opens the island, moves away (it closes), right-clicks (it tucks away into a thin
/// tab) and points at the tab (it comes back).
fn demo(ui: &mut Ui, v: &View, f: Frame, t: f32, still: bool) -> Result<()> {
    let tok = &v.theme.tokens;
    let screen = ui.c.gfx.rrect(f.x, f.y, f.w, f.h, 12.0, 12.0)?;
    ui.c.fill_vertical(&screen, f.y, ui.pal.accent.mix(Color::rgb(0x1b, 0x1b, 0x24), 0.78), f.y + f.h, Color::rgb(0x10, 0x10, 0x16))?;
    ui.c.stroke(&screen, ui.pal.text.alpha(0.1), 1.0);
    // where things are (screen px from the screen's corner)
    let (pill, away, tab) = ((180.0, 20.0), (290.0, 118.0), (180.0, 4.0));
    // look: 0 rest, 1 open, 2 tucked; and where the cursor heads, as in the timeline
    let (look, from, to, since) = match t {
        t if t < 0.7 => (0, away, away, t),
        t if t < 1.5 => (0, away, pill, t - 0.7),
        t if t < 3.3 => (1, pill, pill, t - 1.5),
        t if t < 4.1 => (1, pill, away, t - 3.3),
        t if t < 5.4 => (0, away, away, t - 4.1),
        t if t < 6.3 => (0, away, pill, t - 5.4),
        t if t < 8.0 => (2, pill, pill, t - 6.3),
        t if t < 8.9 => (2, pill, tab, t - 8.0),
        t if t < 10.2 => (0, tab, tab, t - 8.9),
        t => (0, tab, away, t - 10.2),
    };
    let k = if still { 1.0 } else { (since / 0.7).min(1.0) };
    let ease = 1.0 - (1.0 - k).powi(3);
    let cur = (from.0 + (to.0 - from.0) * ease, from.1 + (to.1 - from.1) * ease);
    let (iw, ih, iy, r) = match look { 1 => (300.0, 100.0, 8.0, 20.0), 2 => (70.0, 5.0, 0.0, 4.0), _ => (120.0, 26.0, 8.0, 13.0) };
    let ix = f.x + f.w / 2.0 - iw / 2.0;
    let island = ui.c.gfx.rrect(ix, f.y + iy, iw, ih, if look == 2 { 0.0 } else { r }, r)?;
    ui.c.fill(&island, Color::rgb(5, 5, 7));
    let bar = ui.pal.text.alpha(0.3);
    match look {
        1 => for (i, k) in [0.6, 0.85, 0.4].into_iter().enumerate() { ui.rect(ix + 18.0, f.y + iy + 28.0 + i as f32 * 16.0, (iw - 36.0) * k, 7.0, 3.5, bar)?; },
        0 => {
            ui.c.circle(ix + 13.0, f.y + iy + 13.0, 3.5, tok.color(&tok.running));
            ui.rect(ix + 24.0, f.y + iy + 10.0, 48.0, 6.0, 3.0, bar)?;
            let (body, _) = pip::colors(&v.settings.pip.look, &v.settings.pip.body, &v.settings.pip.visor, tok);
            ui.rect(ix + iw - 23.0, f.y + iy + 7.5, 14.0, 11.0, 5.5, body)?;
        }
        _ => {}
    }
    // a click: a ring that grows (a right-click is the colour of "needs you")
    let clicked = [(1.5, false), (6.3, true)].into_iter().find(|(at, _)| t >= *at && t < at + 0.6 && !still);
    if let Some((at, right)) = clicked {
        let g = (t - at) / 0.6;
        let ring = ui.c.gfx.path().and_then(|mut p| { p.arc(f.x + cur.0, f.y + cur.1, 10.0 * (0.4 + 1.2 * g), 10.0 * (0.4 + 1.2 * g), 0.0, std::f32::consts::TAU); p.close(); p.finish() })?;
        ui.c.stroke(&ring, (if right { ui.pal.question } else { Color::rgb(255, 255, 255) }).alpha(1.0 - g), 2.0);
    }
    let arrow = pebble_ui::svg::path(ui.c.gfx, "M1 1 L1 16 L5 12 L8 19 L11 18 L8 11 L14 11 Z")?;
    ui.c.with(pebble_ui::gfx::Affine::translate(f.x + cur.0, f.y + cur.1), |c| { c.fill(&arrow, Color::rgb(255, 255, 255)); c.stroke(&arrow, Color::rgb(17, 17, 17), 1.3); });
    Ok(())
}

/// The gallery: every mood, then every outfit, large.
pub fn gallery(ui: &mut Ui, v: &View, secs: f32, still: bool, w: f32) -> Result<()> {
    const MOODS: [(Mood, &str); 11] = [(Mood::Idle, "idle"), (Mood::Curious, "curious"), (Mood::Focused, "focused"), (Mood::Alert, "alert"), (Mood::Happy, "happy"),
        (Mood::Love, "love"), (Mood::Sleepy, "sleepy"), (Mood::Dizzy, "dizzy"), (Mood::Grumpy, "grumpy"), (Mood::Dancing, "dancing"), (Mood::Sad, "sad")];
    let name = v.settings.pip.name.as_str();
    ui.h1(name, Some(&t("nat.galleryHint")))?;
    grid(ui, v, &t("nat.moods"), MOODS.iter().map(|(m, k)| (t(&format!("nat.mood.{k}")), *m, None)).collect(), secs, still, w)?;
    let outfits = pip::OUTFITS.iter().map(|(id, _)| (crate::t_or(&format!("o.{id}"), id), Mood::Happy, Some(*id))).collect();
    grid(ui, v, &t("nat.outfits"), outfits, secs, still, w)
}

fn grid(ui: &mut Ui, v: &View, title: &str, items: Vec<(String, Mood, Option<&str>)>, t: f32, still: bool, w: f32) -> Result<()> {
    let cell = 150.0;
    let per = ((w - 48.0) / cell).floor().max(1.0) as usize;
    ui.h2(title, None)?;
    let top = ui.y;
    for (i, (label, mood, outfit)) in items.iter().enumerate() {
        let (x, y) = (ui.x + (i % per) as f32 * cell, top + (i / per) as f32 * (cell + 10.0));
        ui.pal.card(ui.c, Frame { x, y, w: cell - 12.0, h: cell }, 18.0, None)?;
        pip_at(ui, v, x + (cell - 12.0) / 2.0, y + 78.0, 64.0, *mood, *outfit, t, still)?;
        let tx = ui.layout(label, &ui.pal.font(0.9), cell - 20.0)?;
        ui.c.text(&tx, x + (cell - 12.0 - tx.width) / 2.0, y + cell - tx.height - 10.0, ui.pal.muted);
    }
    ui.y = top + items.len().div_ceil(per) as f32 * (cell + 10.0) + 6.0;
    Ok(())
}
