// The sections, as in App.svelte. Each draws its rows from the view and says what a change does (an `Act`).
use crate::ui::{On, Ui, num};
use crate::{Act, Tab, View, set, t, t_or, tv};
use pebble_island::pip::{self, Mood, PipLook};
use pebble_ui::layout::Frame;
use serde_json::{Value, json};
use windows::core::Result;

pub const SHORTCUTS: [&str; 9] = ["toggleShortcut", "quickShortcut", "allowShortcut", "denyShortcut", "tuckShortcut", "stripShortcut", "buddyShortcut", "voiceShortcut", "micShortcut"];
const SIZES: [(&str, f64, f64); 7] = [("restingWidth", 60.0, 600.0), ("restingHeight", 20.0, 60.0), ("width", 120.0, 1200.0), ("height", 24.0, 80.0), ("askWidth", 200.0, 1200.0), ("openWidth", 300.0, 1400.0), ("offsetTop", 0.0, 200.0)];
const THEME_COLORS: [&str; 9] = ["background", "text", "muted", "accent", "ready", "running", "done", "error", "question"];

/// settings.json's value at a dotted path ("general.toggleShortcut")
pub fn get<'a>(v: &'a Value, path: &str) -> &'a Value { path.split('.').fold(v, |o, k| &o[k]) }
/// "Control+Alt+P" as Windows writes it: "Ctrl+Alt+P"
pub fn keys_label(k: &str) -> String { k.replace("CommandOrControl", "Ctrl").replace("Control", "Ctrl") }

fn choice(label: String, on: bool, act: Act) -> (String, bool, Act) { (label, on, act) }

pub fn draw(ui: &mut Ui, v: &View, tab: Tab) -> Result<()> {
    let s = serde_json::to_value(&v.settings).unwrap_or_default();
    let defaults = serde_json::to_value(pebble_core::settings::Settings::default()).unwrap_or_default();
    let pip = v.settings.pip.name.as_str();
    if let Some(e) = &v.error {
        let h = ui.text(&tv("notSaved", &[("error", e)]), &ui.pal.font(0.93).wrapped(), ui.x + 12.0, ui.y + 8.0, ui.w - 24.0, ui.pal.error)?;
        ui.y += h + 22.0;
    }
    if let Some(n) = &v.note {
        let h = ui.text(n, &ui.pal.font(0.93).wrapped(), ui.x + 12.0, ui.y + 8.0, ui.w - 24.0, ui.pal.muted)?;
        ui.y += h + 22.0;
    }
    let b = |p: &str| get(&s, p).as_bool().unwrap_or(false);
    let toggle = |p: &str| set(p, json!(!get(&s, p).as_bool().unwrap_or(false)));
    match tab {
        Tab::General => {
            ui.h1(&t("tab.general"), None)?;
            ui.card()?;
            ui.select_row(&t("general.language"), Some(&t("general.languageHint")), "language", languages(v))?;
            ui.switch_row(&t("general.startWithWindows"), None, v.settings.general.start_with_windows, toggle("general.startWithWindows"))?;
            for key in SHORTCUTS {
                let path = format!("general.{key}");
                let now = get(&s, &path).as_str().unwrap_or("");
                let default = get(&defaults, &path).as_str().unwrap_or("");
                let label = tv(&path, &[("pip", pip)]);
                let hint = (key == "tuckShortcut").then(|| t("general.tuckHint"));
                let taken = v.shortcuts_taken.iter().any(|k| k == key).then(|| t("general.taken"));
                let reset = now != default;
                let f = ui.row(&label, hint.as_deref(), taken.as_deref(), 190.0 + if reset { 34.0 } else { 0.0 }, 30.0)?;
                if reset { ui.button(f.x, f.y, "↺", On::Act(set(&path, json!(default))), false, false)?; if let Some(h) = ui.hits.last_mut() { h.label = format!("{} · {}", t("general.reset"), label); } }
                let shown = if now.is_empty() { t("general.none") } else { keys_label(now) };
                ui.keys(Frame { x: f.x + f.w - 190.0, y: f.y, w: 190.0, h: 30.0 }, key, &label, &shown)?;
            }
            ui.end()?;
            // updates
            ui.h2(&t("update.title"), Some(&v.version))?;
            ui.card()?;
            let (state, version, percent, error) = &v.update;
            if state != "store" { ui.switch_row(&t("update.auto"), Some(&t("update.autoHint")), v.settings.general.updates, toggle("general.updates"))?; }
            let line = tv(&format!("update.{state}"), &[("version", version), ("percent", &percent.to_string()), ("error", error)]);
            let button = match state.as_str() { "ready" => Some((t("update.install"), Act::InstallUpdate, false)), "off" | "store" => None,
                busy => Some((t("update.check"), Act::CheckUpdate, busy == "checking" || busy == "downloading")) };
            let bw = match &button { Some((l, _, _)) => ui.button_size(l)?, None => 0.0 };
            let f = ui.row(&line, None, None, bw, 30.0)?;
            if let Some((l, a, off)) = button { ui.button(f.x, f.y, &l, On::Act(a), state == "ready", off)?; }
            ui.end()?;
            ui.link(&t("general.welcome"), On::Act(Act::Welcome))?;
            if !v.settings.general.tips_seen.is_empty() { ui.link(&t("general.tipsAgain"), On::Act(set("general.tipsSeen", json!([]))))?; }

            ui.h2(&t("notify.title"), None)?;
            ui.card()?;
            ui.switch_row(&t("notify.toasts"), Some(&t("notify.toastsHint")), b("features.toasts"), toggle("features.toasts"))?;
            for k in ["asks", "done", "connectors", "extras"] {
                let p = format!("features.notify.{k}");
                ui.switch_row_off(&format!("  {}", t(&format!("notify.{k}"))), Some(&t(&format!("notify.{k}Hint"))), b(&p), toggle(&p), !b("features.toasts"))?;
            }
            ui.switch_row(&t("notify.sound"), None, b("features.sound"), toggle("features.sound"))?;
            ui.number_row(&t("notify.doneSeconds"), Some(&t("unit.seconds")), "features.doneSeconds", v.settings.features.done_seconds, 1.0, 600.0)?;
            ui.switch_row(&t("notify.peeks"), Some(&t("notify.peeksHint")), b("features.peeks"), toggle("features.peeks"))?;
            ui.switch_row(&t("notify.batteries"), Some(&t("notify.batteriesHint")), b("features.batteries"), toggle("features.batteries"))?;
            ui.switch_row(&t("notify.usage"), Some(&t("notify.usageHint")), b("features.usageAlerts"), toggle("features.usageAlerts"))?;
            ui.switch_row(&t("notify.awake"), Some(&t("notify.awakeHint")), b("features.keepAwake"), toggle("features.keepAwake"))?;
            ui.end()?;

            // Native only for now (settings.json in Electron)
            ui.h2(&t("nat.rest"), Some(&t("nat.restHint")))?;
            ui.card()?;
            ui.switch_row(&t("nat.restAway"), None, b("features.rest.away"), toggle("features.rest.away"))?;
            ui.switch_row(&t("nat.restGames"), None, b("features.rest.games"), toggle("features.rest.games"))?;
            ui.switch_row(&t("nat.restBattery"), None, b("features.rest.battery"), toggle("features.rest.battery"))?;
            ui.end()?;
        }
        Tab::Island => {
            let i = &v.settings.island;
            ui.h1(&t("tab.island"), None)?;
            ui.card()?;
            ui.seg_row(&t("island.shape"), None, ["notch", "floating"].map(|x| choice(t(&format!("island.{x}")), i.style == x, set("island.style", json!(x)))).to_vec())?;
            ui.seg_row(&t("island.opens"), None, ["hover", "click"].map(|x| choice(t(&format!("island.{x}")), i.open_on == x, set("island.openOn", json!(x)))).to_vec())?;
            ui.seg_row(&t("island.position"), None, ["left", "center", "right"].map(|x| choice(t(&format!("island.pos.{x}")), i.position == x, set("island.position", json!(x)))).to_vec())?;
            if v.displays.len() > 1 {
                let now = get(&s, "island.display").clone();
                let mut opts = vec![choice(t("island.mainScreen"), now == json!("main"), set("island.display", json!("main")))];
                opts.extend(v.displays.iter().map(|(id, l)| choice(l.clone(), now == json!(id), set("island.display", json!(id)))));
                ui.select_row(&t("island.screen"), None, "display", opts)?;
            }
            ui.switch_row(&t("island.gameMode"), None, i.game_mode, toggle("island.gameMode"))?;
            let f = ui.row(&t("island.seeThrough"), Some(&format!("{}%", num(i.see_through))), None, 200.0, 24.0)?;
            ui.slider(f, "seeThrough", &t("island.seeThrough"), i.see_through as f32, 0.0, 60.0, 1.0, |x| set("island.seeThrough", json!(x.round())))?;
            ui.seg_row(&t("island.compact"), Some(&t("island.compactHint")), ["detailed", "minimal"].map(|x| choice(t(&format!("island.compact.{x}")), i.compact == x, set("island.compact", json!(x)))).to_vec())?;
            ui.switch_row(&t("island.skins"), Some(&t("island.skinsHint")), i.skins, toggle("island.skins"))?;
            ui.end()?;

            ui.h2(&t("island.pages"), Some(&t("island.pagesHint")))?;
            ui.card()?;
            for id in ["chat", "music", "files", "clipboard", "notes", "focus", "widgets"] {
                let hidden = i.hidden_pages.iter().any(|x| x == id);
                let next: Vec<&str> = if hidden { i.hidden_pages.iter().map(String::as_str).filter(|x| *x != id).collect() } else { i.hidden_pages.iter().map(String::as_str).chain([id]).collect() };
                ui.switch_row(&t(&format!("i.page.{id}")), None, !hidden, set("island.hiddenPages", json!(next)))?;
            }
            ui.end()?;

            ui.h2(&t("island.resting"), None)?;
            ui.card()?;
            for side in ["left", "right"] {
                let now = if side == "left" { &i.chips.left } else { &i.chips.right };
                let p = format!("island.chips.{side}");
                let mut opts: Vec<_> = pebble_core::settings::CHIPS.iter().map(|c| choice(t(&format!("chip.{c}")), now == c, set(&p, json!(c)))).collect();
                opts.extend(v.chip_widgets.iter().map(|(id, l)| choice(l.clone(), now == id, set(&p, json!(id)))));
                ui.select_row(&tv(&format!("island.{side}"), &[("pip", pip)]), None, &p, opts)?;
            }
            ui.end()?;

            if fold(ui, "sizes", &t("island.size"))? {
                ui.card()?;
                for (key, min, max) in SIZES {
                    let p = format!("island.{key}");
                    ui.number_row(&t(&format!("size.{key}")), Some(&tv("unit.px", &[("min", &num(min)), ("max", &num(max))])), &p, get(&s, &p).as_f64().unwrap_or(0.0), min, max)?;
                }
                ui.end()?;
                let back: serde_json::Map<String, Value> = SIZES.iter().map(|(k, _, _)| (k.to_string(), get(&defaults, &format!("island.{k}")).clone())).collect();
                ui.link(&t("size.reset"), On::Act(Act::Set(json!({ "island": back }))))?;
            }
        }
        Tab::Look => {
            let tok = &v.theme.tokens;
            ui.h1(&t("tab.look"), None)?;
            ui.card()?;
            let mut opts = vec![choice(t("theme.auto"), v.settings.theme == "auto", set("theme", json!("auto")))];
            opts.extend(v.themes.iter().map(|(id, name)| choice(t_or(&format!("theme.{id}"), name), &v.settings.theme == id, set("theme", json!(id)))));
            ui.select_row(&t("look.theme"), None, "theme", opts)?;
            if v.settings.theme == "custom" {
                let w = ui.button_size(&t("colors.revert"))?;
                let f = ui.row(&t("colors.custom"), None, None, w, 30.0)?;
                ui.button(f.x, f.y, &t("colors.revert"), On::Act(set("theme", json!("default"))), false, false)?;
            }
            ui.seg_row(&t("look.motion"), None, ["system", "full", "reduced"].map(|x| choice(t(&format!("motion.{x}")), v.settings.motion.mode == x, set("motion.mode", json!(x)))).to_vec())?;
            // motion.speed: settings.json only in Electron
            let f = ui.row(&t("nat.speed"), Some(&format!("{}×", num(v.settings.motion.speed))), None, 200.0, 24.0)?;
            ui.slider(f, "speed", &t("nat.speed"), v.settings.motion.speed as f32, 0.5, 2.0, 0.1, |x| set("motion.speed", json!((x * 10.0).round() / 10.0)))?;
            let f = ui.col(&t("look.icon"), Some(&t("nat.iconHint")), 74.0)?;
            for (n, (id, art)) in [("lavender", "copper"), ("cream", "blackpearl"), ("graphite", "graphite")].into_iter().enumerate() {
                let cell = Frame { x: f.x + n as f32 * 96.0, y: f.y, w: 88.0, h: 74.0 };
                look_cell(ui, cell, Some(n), id, &t(&format!("icon.{art}")), v.settings.general.icon == id, set("general.icon", json!(id)), v)?;
            }
            ui.end()?;
            ui.link(&t("look.themesFolder"), On::Act(Act::Open("themes")))?;

            if fold(ui, "colors", &t("colors.customize"))? || v.settings.theme == "custom" && ui.st.local.insert("fold:colors".into()) && false {
                ui.card()?;
                let f = ui.col(&t("colors.title"), Some(&t("colors.hint")), 44.0 + 12.0 + 2.0 * 58.0)?;
                // the island in these colours
                let bg = tok.color(&tok.background);
                ui.rect(f.x, f.y, 300.0_f32.min(f.w), 44.0, tok.radius.min(22.0), bg)?;
                let mut x = f.x + 14.0;
                for st in ["ready", "running", "done", "error", "question"] { ui.c.circle(x + 4.0, f.y + 22.0, 4.0, tok.color(token(tok, st))); x += 13.0; }
                let font = ui.pal.font(0.93);
                x += 6.0;
                let w = ui.c.line("Claude Code", &font.clone().semibold(), x, f.y + 27.0, tok.color(&tok.text))?;
                ui.c.line(&t("colors.sample"), &font, x + w + 6.0, f.y + 27.0, tok.color(&tok.muted))?;
                ui.rect(f.x + 300.0_f32.min(f.w) - 30.0, f.y + 16.0, 16.0, 12.0, 6.0, tok.color(&tok.accent))?;
                for (n, k) in THEME_COLORS.into_iter().enumerate() {
                    let (cx, cy) = (f.x + (n % 5) as f32 * 120.0, f.y + 56.0 + (n / 5) as f32 * 58.0);
                    let label = t(&format!("colors.{k}"));
                    let key = k.to_string();
                    ui.swatch(Frame { x: cx, y: cy, w: 40.0, h: 28.0 }, &format!("color.{k}"), &label, tok.color(token(tok, k)), move |hex| Act::ThemeEdit(json!({ key.as_str(): hex })))?;
                    ui.text(&label, &ui.pal.font(0.8), cx, cy + 31.0, 110.0, ui.pal.muted)?;
                }
                let f = ui.row(&t("colors.radius"), Some(&format!("{}px", num(tok.radius as f64))), None, 200.0, 24.0)?;
                ui.slider(f, "radius", &t("colors.radius"), tok.radius, 0.0, 40.0, 1.0, |x| Act::ThemeEdit(json!({ "radius": x.round() })))?;
                ui.end()?;
            }
        }
        Tab::Pip => {
            let p = &v.settings.pip;
            ui.h1(pip, Some(&tv("pip.done", &[("count", &v.pip.done.to_string())])))?;
            ui.h2(&tv("pipLook.title", &[("name", pip)]), Some(&t("pipLook.hint")))?;
            ui.card()?;
            let f = ui.col("", None, 74.0)?;
            for (n, id) in pip::LOOKS.iter().enumerate() {
                let label = match *id { "theme" => t("pipLook.theme"), "custom" => t("pipLook.custom"), x => t(&format!("icon.{x}")) };
                look_cell(ui, Frame { x: f.x + n as f32 * 96.0, y: f.y, w: 88.0, h: 74.0 }, None, id, &label, p.look == *id, set("pip.look", json!(id)), v)?;
            }
            ui.seg_row(&t("pipLook.style"), Some(&t("pipLook.styleHint")), pebble_core::settings::PIP_STYLES.iter().map(|id| choice(t(&format!("pipLook.{id}")), p.style == *id, set("pip.style", json!(id)))).collect())?;
            if p.look == "custom" {
                for k in ["body", "visor"] {
                    let f = ui.row(&t(&format!("pipLook.{k}")), None, None, 40.0, 28.0)?;
                    let hex = if k == "body" { &p.body } else { &p.visor };
                    let path = format!("pip.{k}");
                    ui.swatch(f, &path.clone(), &t(&format!("pipLook.{k}")), pebble_core::theme::Color::parse(hex).unwrap_or(ui.pal.text), move |hex| set(&path, json!(hex)))?;
                }
            }
            ui.end()?;

            ui.h2(&tv("pip.about", &[("name", pip)]), None)?;
            ui.card()?;
            let f = ui.row(&t("pip.name"), Some(&t("pip.nameHint")), None, 200.0, 30.0)?;
            ui.field(f, "pip.name", &t("pip.name"), &p.name, "Pip", |x| {
                let n: String = x.trim().chars().take(24).collect();
                Some(set("pip.name", json!(if n.is_empty() { "Pip".into() } else { n })))
            })?;
            ui.switch_row(&t("pip.followMouse"), None, p.follow_mouse, toggle("pip.followMouse"))?;
            ui.number_row(&t("pip.sleep"), Some(&t("unit.minutes")), "pip.sleepAfterMinutes", p.sleep_after_minutes, 1.0, 240.0)?;
            // outfits: auto, none, the built-in ones (earned or in season), your own
            let mut outfits: Vec<(String, String, bool, Option<String>)> = vec![("auto".into(), t("pip.auto"), true, None), ("none".into(), t("pip.none"), true, None)];
            for (id, tasks) in pip::OUTFITS {
                let ok = v.pip.wearable.iter().any(|w| w == id);
                let hint = match tasks { Some(n) => tv("pip.tasks", &[("count", &n.to_string())]), None => t("pip.inSeason") };
                outfits.push((id.to_string(), t_or(&format!("o.{id}"), id), ok, (!ok).then_some(hint)));
            }
            outfits.extend(v.pip.custom.iter().map(|id| (id.clone(), id.clone(), true, Some(t("pip.yours")))));
            let f = ui.col(&t("nat.outfit"), None, ((outfits.len() as f32 / 4.0).ceil()) * 46.0)?;
            for (n, (id, name, ok, hint)) in outfits.into_iter().enumerate() {
                let cell = Frame { x: f.x + (n % 4) as f32 * (f.w / 4.0), y: f.y + (n / 4) as f32 * 46.0, w: f.w / 4.0 - 8.0, h: 40.0 };
                let on = p.outfit == id;
                ui.rect(cell.x, cell.y, cell.w, cell.h, 10.0, if on { ui.pal.accent } else if ui.hovered(cell) && ok { ui.pal.s3 } else { ui.pal.s2 })?;
                if on { ui.pal.raise(ui.c, cell, 10.0)?; } else { ui.pal.edge(ui.c, cell, 10.0)?; }
                let (fg, a) = (if on { ui.pal.on_accent } else { ui.pal.text }, if ok { 1.0 } else { 0.45 });
                let th = ui.text(&name, &ui.pal.font(0.88), cell.x + 10.0, cell.y + if hint.is_some() { 4.0 } else { 11.0 }, cell.w - 16.0, fg.alpha(a))?;
                if let Some(h) = &hint { ui.text(h, &ui.pal.font(0.76), cell.x + 10.0, cell.y + 5.0 + th, cell.w - 16.0, if on { fg } else { ui.pal.muted })?; }
                ui.hit(cell, if ok { On::Act(set("pip.outfit", json!(id))) } else { On::Local(String::new()) }, &name, pebble_ui::a11y::Role::RadioButton)?;
                if let Some(h) = ui.hits.last_mut() { h.toggled = Some(on); h.disabled = !ok; }
            }
            ui.end()?;
            ui.link(&t("pip.addOutfit"), On::Act(Act::Open("outfits")))?;
            ui.link(&t("nat.gallery"), On::Act(Act::Gallery))?;
        }
        Tab::Agents => {
            ui.h1(&t("tab.agents"), None)?;
            ui.card()?;
            for g in &v.agents {
                let hint = t(if g.connected { "agents.connected" } else if g.available { "agents.found" } else { "agents.notFound" });
                ui.switch_row(&g.name, Some(&hint), g.connected, Act::Agent(g.id.clone()))?;
            }
            ui.switch_row(&t("agents.permissions"), None, b("agents.claude.answerPermissions"), toggle("agents.claude.answerPermissions"))?;
            ui.switch_row(&t("agents.planUsage"), Some(&t("agents.planUsageHint")), b("agents.claude.planUsage"), toggle("agents.claude.planUsage"))?;
            ui.end()?;
            ui.h2(&t("terminals.title"), Some(&t("terminals.hint")))?;
            ui.card()?;
            for (id, on) in &v.terminals {
                let name = match id.as_str() { "powershell" => "Windows PowerShell", "pwsh" => "PowerShell 7", "bash" => "Git Bash", x => x };
                ui.switch_row(name, Some(&t("terminals.newOnly")), *on, Act::Terminal(id.clone()))?;
            }
            ui.number_row(&t("terminals.min"), Some(&t("unit.seconds")), "terminals.minSeconds", v.settings.terminals.min_seconds as f64, 1.0, 3600.0)?;
            ui.end()?;
        }
        Tab::Chat => {
            let c = &v.settings.chat;
            let prov = pebble_ai::provider(&c.provider);
            let models = v.chat_models.as_ref().filter(|m| m.provider == c.provider);
            ui.h1(&t("tab.chat"), None)?;
            ui.card()?;
            let opts = pebble_ai::PROVIDERS.iter().map(|x| choice(t_or(&format!("p.{}", x.id), x.name), x.id == c.provider, Act::Set(json!({ "chat": { "provider": x.id, "model": "" } })))).collect();
            ui.select_row(&t("chat.who"), Some(&t(if c.provider == "free" { "chat.freeHint" } else { "chat.whoHint" })), "provider", opts)?;
            let hint = match models { Some(m) if m.loading => t("chat.modelsLoading"), Some(Models { error: Some(e), .. }) => tv("chat.modelsError", &[("error", e)]), _ => t("chat.modelHint") };
            let default = if prov.model.is_empty() { t("chat.cliDefault") } else { prov.model.to_string() };
            let mut opts = vec![choice(tv("chat.modelDefault", &[("model", &default)]), c.model.is_empty(), set("chat.model", json!("")))];
            let list = models.map(|m| m.list.as_slice()).unwrap_or_default();
            if !c.model.is_empty() && !list.iter().any(|(id, _)| *id == c.model) { opts.push(choice(c.model.clone(), true, set("chat.model", json!(c.model)))); }
            opts.extend(list.iter().map(|(id, name)| choice(if name == id { id.clone() } else { format!("{name} ({id})") }, *id == c.model, set("chat.model", json!(id)))));
            ui.select_row(&t("chat.model"), Some(&hint), "model", opts)?;
            ui.switch_row(&tv("chat.actions", &[("pip", &v.settings.pip.name)]), Some(&t("chat.actionsHint")), c.actions, toggle("chat.actions"))?;
            ui.switch_row(&t("chat.voiceSend"), Some(&t("chat.voiceSendHint")), c.voice_send, toggle("chat.voiceSend"))?;
            ui.switch_row(&t("chat.readAloud"), Some(&t("chat.readAloudHint")), c.read_aloud, toggle("chat.readAloud"))?;
            let engine = v.voice_engine.as_str();
            let hint = if c.voice != "natural" { t("chat.voiceWindowsHint") } else if engine == "downloading" { t("chat.voiceDownloading") }
                else if let Some(e) = engine.strip_prefix("failed: ") { tv("chat.voiceFailed", &[("error", e)]) } else { t("chat.voiceNaturalHint") };
            ui.seg_row(&t("chat.voice"), Some(&hint), ["natural", "windows"].map(|x| choice(t(&format!("chat.voice.{x}")), c.voice == x, set("chat.voice", json!(x)))).to_vec())?;
            if c.voice == "natural" && engine.starts_with("failed") { ui.end()?; ui.link(&t("chat.voiceRetry"), On::Act(set("chat.voice", json!("natural"))))?; ui.card()?; }
            ui.end()?;

            ui.h2(&t("chat.keys"), Some(&t("chat.keysHint")))?;
            ui.card()?;
            for x in pebble_ai::PROVIDERS.iter().filter(|x| x.key) {
                let saved = v.chat_keys.iter().any(|(id, on)| id == x.id && *on);
                let remove = saved.then(|| t("secret.remove"));
                let rw = match &remove { Some(r) => ui.button_size(r)? + 8.0, None => 0.0 };
                let f = ui.row(x.name, Some(&t(if saved { "secret.savedState" } else { "secret.notSetState" })), None, 240.0 + rw, 30.0)?;
                if let Some(r) = remove { ui.button(f.x, f.y, &r, On::Act(Act::ChatKey(x.id.into(), String::new())), false, false)?; }
                let id = x.id.to_string();
                secret(ui, Frame { x: f.x + rw, y: f.y, w: 240.0, h: 30.0 }, &format!("key.{id}"), x.name, saved, move |k| Act::ChatKey(id.clone(), k.to_string()))?;
            }
            ui.end()?;

            ui.h2(&t("quick.title"), Some(&tv("quick.hint", &[("pip", pip)])))?;
            ui.card()?;
            let q = &v.settings.quick;
            let mut opts = vec![choice(t("quick.auto"), q.translate_to == "auto", set("quick.translateTo", json!("auto")))];
            opts.extend(pebble_quick::LANG_NAMES.iter().map(|(code, name)| choice(t_or(&format!("lang.{code}"), name), q.translate_to == *code, set("quick.translateTo", json!(code)))));
            ui.select_row(&t("quick.translateTo"), None, "translateTo", opts)?;
            ui.switch_row(&t("quick.tools"), Some(&t("quick.toolsHint")), q.tools, toggle("quick.tools"))?;
            ui.switch_row(&t("quick.copyToAi"), Some(&t("quick.copyToAiHint")), q.copy_to_ai, toggle("quick.copyToAi"))?;
            ui.end()?;

            // the chat apps: the browser extension (load it unpacked, paste the key) and the desktop apps (beta)
            ui.h2(&t("apps.title"), Some(&t("apps.hint")))?;
            ui.note(&t("apps.warning"))?;
            ui.card()?;
            let (folder, port) = &v.chat_ext;
            ui.row(&t("apps.browser"), Some(&t("apps.browserHint")), None, 0.0, 0.0)?;
            let (open, copy) = (t("apps.openFolder"), t("apps.copyKey"));
            let f = ui.row(&t("apps.folder"), Some(folder), None, ui.button_size(&open)?, 30.0)?;
            ui.button(f.x, f.y, &open, On::Act(Act::Open("extension")), false, false)?;
            let f = ui.row(&t("apps.key"), Some(&tv("apps.port", &[("port", &port.to_string())])), None, ui.button_size(&copy)?, 30.0)?;
            ui.button(f.x, f.y, &copy, On::Act(Act::CopyChatKey), false, false)?;
            let desk = &v.settings.chat_apps.desktop;
            for app in ["claude", "chatgpt"] {
                let on = desk.iter().any(|d| d == app);
                let next: Vec<&str> = desk.iter().map(String::as_str).filter(|d| *d != app).chain((!on).then_some(app)).collect();
                ui.switch_row(&t(&format!("apps.{app}")), Some(&format!("{} · {}", t("apps.desktopHint"), t("apps.emptyOnly"))), on, set("chatApps.desktop", json!(next)))?;
            }
            ui.end()?;
        }
        Tab::Extras => {
            ui.h1(&t("tab.extras"), None)?;
            ui.card()?;
            ui.switch_row(&t("extras.music"), Some(&t("extras.musicHint")), b("music.enabled"), toggle("music.enabled"))?;
            ui.switch_row_off(&t("extras.lyrics"), Some(&t("extras.lyricsHint")), b("music.lyrics"), toggle("music.lyrics"), !b("music.enabled"))?;
            ui.seg_row(&t("i.focus.sound"), Some(&t("extras.focusSoundHint")), ["off", "rain", "deep", "waves"].map(|x| choice(t(&format!("i.focus.sound.{x}")), v.settings.music.focus_sound == x, set("music.focusSound", json!(x)))).to_vec())?;
            ui.switch_row(&t("extras.clipboard"), Some(&t("extras.clipboardHint")), b("clipboard.enabled"), toggle("clipboard.enabled"))?;
            ui.switch_row(&t("extras.screenTime"), Some(&t("extras.screenTimeHint")), b("screenTime.enabled"), toggle("screenTime.enabled"))?;
            ui.end()?;
            ui.h2(&t("guard.heading"), None)?;
            ui.card()?;
            ui.switch_row(&t("guard.enabled"), None, b("focusGuard.enabled"), toggle("focusGuard.enabled"))?;
            let f = ui.col(&t("guard.sites"), Some(&t("guard.sitesHint")), 110.0)?;
            ui.area(f, "focusGuard.sites", &t("guard.sites"), &v.settings.focus_guard.sites.join("\n"), |x| {
                Some(set("focusGuard.sites", json!(x.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>())))
            })?;
            ui.number_row(&t("guard.snooze"), Some(&t("unit.minutes")), "focusGuard.snoozeMinutes", v.settings.focus_guard.snooze_minutes as f64, 1.0, 120.0)?;
            ui.end()?;
        }
        Tab::Day => {
            let w = &v.settings.wellness;
            ui.h1(&t("tab.day"), None)?;
            ui.h2(&tv("well.title", &[("pip", pip)]), Some(&t("well.hint")))?;
            ui.card()?;
            for (k, hint, min, max, on, minutes) in [("water", "well.every", 15.0, 240.0, w.water, w.water_minutes), ("stand", "well.after", 15.0, 180.0, w.stand, w.stand_minutes)] {
                let f = ui.row(&t(&format!("well.{k}")), Some(&t(hint)), None, 90.0 + 12.0 + 40.0, 30.0)?;
                ui.number(Frame { x: f.x, y: f.y, w: 90.0, h: 30.0 }, &format!("wellness.{k}Minutes"), &t(&format!("well.{k}")), minutes as f64, min, max)?;
                ui.switch(Frame { x: f.x + 102.0, y: f.y, w: 40.0, h: 30.0 }, on, &t(&format!("well.{k}")), toggle(&format!("wellness.{k}")), false)?;
            }
            let f = ui.row(&t("well.hours"), None, None, 70.0 + 24.0 + 70.0, 30.0)?;
            ui.number(Frame { x: f.x, y: f.y, w: 70.0, h: 30.0 }, "wellness.from", &t("well.from"), w.from as f64, 0.0, 23.0)?;
            ui.text("–", &ui.pal.font(1.0), f.x + 78.0, f.y + 5.0, 20.0, ui.pal.muted)?;
            ui.number(Frame { x: f.x + 94.0, y: f.y, w: 70.0, h: 30.0 }, "wellness.to", &t("well.to"), w.to as f64, 1.0, 24.0)?;
            ui.end()?;

            let p = &v.settings.prayer;
            ui.h2(&t("prayer.title"), Some(&t("prayer.hint")))?;
            ui.card()?;
            let hint = match (p.lat, p.lng) { (Some(a), Some(b)) => format!("{} · {a:.2}, {b:.2}", p.city), _ => t("prayer.cityHint") };
            let bw = ui.button_size(&t("prayer.find"))?;
            let f = ui.row(&t("prayer.city"), Some(&hint), None, 180.0 + 8.0 + bw, 30.0)?;
            let placeholder = if p.city.is_empty() { t("prayer.cityPlaceholder") } else { p.city.clone() };
            ui.field(Frame { x: f.x, y: f.y, w: 180.0, h: 30.0 }, "prayer.city", &t("prayer.city"), "", &placeholder, |x| (!x.trim().is_empty()).then(|| Act::PrayerFind(x.trim().to_string())))?;
            ui.button(f.x + 188.0, f.y, &t("prayer.find"), On::Local("submit:prayer.city".into()), false, false)?;
            ui.switch_row(&t("prayer.enabled"), None, p.enabled, toggle("prayer.enabled"))?;
            if p.enabled {
                let opts = pebble_core::settings::PRAYER_METHODS.iter().map(|m| choice(t(&format!("prayer.m.{m}")), p.method == *m, set("prayer.method", json!(m)))).collect();
                ui.select_row(&t("prayer.method"), None, "method", opts)?;
                ui.seg_row(&t("prayer.asr"), None, ["shafi", "hanafi"].map(|x| choice(t(&format!("prayer.{x}")), p.madhab == x, set("prayer.madhab", json!(x)))).to_vec())?;
                ui.switch_row(&t("prayer.notify"), None, p.notify, toggle("prayer.notify"))?;
                ui.switch_row(&t("prayer.pauseMusic"), None, p.pause_music, toggle("prayer.pauseMusic"))?;
            }
            ui.end()?;
        }
        Tab::Strip => {
            let i = &v.settings.island;
            ui.h1(&t("tab.strip"), None)?;
            ui.note(&t("strip.hint"))?;
            ui.card()?;
            let hint = if i.game_mode { tv("strip.shortcut", &[("keys", &keys_label(&v.settings.general.strip_shortcut))]) } else { t("strip.needsGameMode") };
            ui.switch_row_off(&t("island.gameStrip"), Some(&hint), i.game_strip, toggle("island.gameStrip"), !i.game_mode)?;
            ui.end()?;
            ui.h2(&t("strip.items"), Some(&t("strip.itemsHint")))?;
            ui.card()?;
            let items = &v.settings.strip.items;
            let all: Vec<&str> = items.iter().map(String::as_str).chain(pebble_core::settings::STRIP_ITEMS.iter().copied().filter(|x| !items.iter().any(|i| i == x))).collect();
            for (n, item) in all.iter().enumerate() {
                let on = items.iter().any(|x| x == item);
                let name = t(&format!("strip.item.{item}"));
                let hint = matches!(*item, "cpuTemp" | "gpuTemp").then(|| t(&format!("strip.item.{item}Hint")));
                let f = ui.row(&name, hint.as_deref(), None, 34.0 * 2.0 + 8.0 + 40.0, 30.0)?;
                if on {
                    let swap = |a: usize, b: usize| { let mut l = items.clone(); l.swap(a, b); set("strip.items", json!(l)) };
                    ui.button(f.x, f.y, "↑", On::Act(swap(n.saturating_sub(1), n)), false, n == 0)?;
                    if let Some(h) = ui.hits.last_mut() { h.label = tv("strip.up", &[("item", &name)]); }
                    ui.button(f.x + 34.0, f.y, "↓", On::Act(swap(n, (n + 1).min(items.len() - 1))), false, n + 1 >= items.len())?;
                    if let Some(h) = ui.hits.last_mut() { h.label = tv("strip.down", &[("item", &name)]); }
                }
                let next: Vec<&str> = if on { items.iter().map(String::as_str).filter(|x| x != item).collect() } else { items.iter().map(String::as_str).chain([*item]).collect() };
                ui.switch(Frame { x: f.x + 76.0, y: f.y, w: 40.0, h: 30.0 }, on, &name, set("strip.items", json!(next)), false)?;
            }
            ui.end()?;
            ui.note(&t("strip.fps"))?;
        }
        Tab::Connectors => connectors(ui, v)?,
        Tab::WhatsNew => whats_new(ui, v)?,
        Tab::Advanced => {
            ui.h1(&t("tab.advanced"), None)?;
            ui.card()?;
            let scenes = std::iter::once(choice(t("advanced.sceneOff"), v.scene.is_none(), Act::Scene(None)))
                .chain(v.scenes.iter().map(|(id, label)| choice(label.clone(), v.scene.as_deref() == Some(id.as_str()), Act::Scene(Some(id.clone())))));
            ui.select_row(&t("advanced.scene"), Some(&t("advanced.sceneHint")), "advanced.scene", scenes.collect())?;
            let edited = v.settings.server.port != v.port_now;
            let rw = if edited { ui.button_size(&t("advanced.restartNow"))? + 8.0 } else { 0.0 };
            let f = ui.row(&t("advanced.port"), Some(&t("advanced.portHint")), None, 90.0 + rw, 30.0)?;
            if edited { ui.button(f.x, f.y, &t("advanced.restartNow"), On::Act(Act::Restart), true, false)?; }
            ui.number(Frame { x: f.x + rw, y: f.y, w: 90.0, h: 30.0 }, "server.port", &t("advanced.port"), v.settings.server.port as f64, 1024.0, 65535.0)?;
            ui.end()?;

            // Native only: Electron Pebble's things, brought over once
            ui.h2(&t("nat.import"), Some(&t("nat.importHint")))?;
            ui.card()?;
            let (hint, label) = if v.imported { ("nat.importDone", "nat.importAgain") } else if v.pebble_found { ("nat.importFound", "nat.importDo") } else { ("nat.importNone", "nat.importDo") };
            let (hint, label) = (t(hint), t(label));
            let w = ui.button_size(&label)?;
            let f = ui.row(&t("nat.importRow"), Some(&hint), None, w, 30.0)?;
            ui.button(f.x, f.y, &label, On::Act(Act::Import), !v.imported, !v.pebble_found)?;
            ui.end()?;

            // Diagnostics
            ui.h2(&t("diag.title"), Some(&t("diag.hint")))?;
            ui.card()?;
            let run = t(if v.diag_running { "diag.running" } else { "diag.run" });
            let (rw, cw) = (ui.button_size(&run)?, ui.button_size(&t("diag.copy"))?);
            let f = ui.row(&t("diag.hint"), None, None, rw + 8.0 + cw, 30.0)?;
            ui.button(f.x, f.y, &run, On::Act(Act::DiagRun), true, v.diag_running)?;
            ui.button(f.x + rw + 8.0, f.y, &t("diag.copy"), On::Act(Act::DiagCopy), false, v.diag.is_none())?;
            for (name, ok, detail) in v.diag.iter().flatten() {
                let (mark, color) = match ok { Some(true) => ("✓", ui.pal.done), Some(false) => ("✗", ui.pal.error), None => ("·", ui.pal.muted) };
                let f = ui.row(name, (!detail.is_empty()).then_some(detail.as_str()), None, 20.0, 20.0)?;
                ui.text(mark, &ui.pal.font(1.1).semibold(), f.x + 4.0, f.y, 20.0, color)?;
            }
            ui.end()?;

            // Report a problem
            ui.h2(&t("report.title"), Some(&t("report.hint")))?;
            ui.card()?;
            let kind = ["crash", "slow", "broken", "other"].into_iter().find(|k| ui.st.local.contains(&format!("report:kind:{k}"))).unwrap_or("broken");
            let kinds: Vec<(String, &str)> = ["crash", "slow", "broken", "other"].into_iter().map(|k| (t(&format!("report.{k}")), k)).collect();
            let kw: f32 = kinds.iter().map(|(l, _)| ui.button_size(l).unwrap_or(60.0) + 6.0).sum();
            let f = ui.row(&t("report.kind"), None, None, kw, 30.0)?;
            let mut kx = f.x;
            for (l, k) in kinds {
                kx += ui.button(kx, f.y, &l, On::Local(format!("report:kind:{k}")), k == kind, false)? + 6.0;
                if let Some(h) = ui.hits.last_mut() { h.role = pebble_ui::a11y::Role::RadioButton; h.toggled = Some(k == kind); }
            }
            let f = ui.col(&t("report.what"), Some(&t("report.whatHint")), 90.0)?;
            // what you type stays (it isn't a setting): the box's own text is its value, so a redraw never resets it
            let what = ui.st.fields.get("report.what").map(|f| f.edit.text.clone()).unwrap_or_default();
            ui.area(f, "report.what", &t("report.what"), &what, |_| None)?;
            for (key, label, hint) in [("report:diag", "report.diagnostics", "report.diagnosticsHint"), ("report:log", "report.log", "report.logHint")] {
                let on = ui.st.local.contains(key);
                let f = ui.row(&t(label), Some(&t(hint)), None, Ui::SWITCH.0, Ui::SWITCH.1)?;
                ui.switch_on(f, on, &t(label), On::Local(key.into()), false)?;
            }
            // the ticked checks run first: the button says so until the link opens
            let waiting = v.diag_running && ui.st.local.contains("report:diag");
            let open = t(if waiting { "diag.running" } else { "report.open" });
            let ow = ui.button_size(&open)?;
            let f = ui.row(&t("report.github"), None, None, ow, 30.0)?;
            ui.button(f.x, f.y, &open, On::Local("report:open".into()), true, waiting)?;
            ui.end()?;

            ui.card()?;
            let sure = ui.st.local.contains("removing");
            let (label, on) = if sure { ("advanced.removeAllConfirm", On::Act(Act::RemoveEverywhere)) } else { ("advanced.remove", On::Local("removing".into())) };
            let w = ui.button_size(&t(label))?;
            let f = ui.row(&t("advanced.removeAll"), Some(&t("nat.removeAllHint")), None, w, 30.0)?;
            ui.button(f.x, f.y, &t(label), on, sure, false)?;
            ui.end()?;

            let y = ui.y + 6.0;
            let mut x = ui.x;
            let clearing = ui.st.local.contains("clearing");
            let clear = if clearing { format!("{} · {}", t("advanced.historyCleared"), t("i.common.undo")) } else { t("advanced.history") };
            for (label, on) in [(t("advanced.settings"), On::Act(Act::Open("settings"))), (t("advanced.log"), On::Act(Act::Open("log"))), (clear, On::Local("clear".into()))] {
                x += ui.button(x, y, &label, on, false, false)? + 8.0;
            }
            let y = y + 30.0 + 26.0;
            let w = ui.button(ui.x, y, &t("advanced.restart"), On::Act(Act::Restart), false, false)?;
            ui.button(ui.x + w + 8.0, y, &t("advanced.quit"), On::Act(Act::Quit), false, false)?;
            ui.y = y + 30.0 + 16.0;
        }
    }
    Ok(())
}

use crate::Models;

fn token<'a>(tok: &'a pebble_core::theme::Tokens, k: &str) -> &'a str {
    match k { "background" => &tok.background, "text" => &tok.text, "muted" => &tok.muted, "accent" => &tok.accent, "ready" => &tok.ready,
        "running" => &tok.running, "done" => &tok.done, "error" => &tok.error, _ => &tok.question }
}

/// Every language Pebble Native speaks, by its own name.
pub fn languages(v: &View) -> Vec<(String, bool, Act)> {
    pebble_core::i18n::languages().map(|(id, name)| choice(name.into(), v.settings.general.language == id, set("general.language", json!(id)))).collect()
}

/// A folded part (details in App.svelte): its summary line; true while it is open.
fn fold(ui: &mut Ui, id: &str, label: &str) -> Result<bool> {
    let key = format!("fold:{id}");
    let open = ui.st.local.contains(&key);
    ui.y += 14.0;
    let t = ui.layout(&format!("{} {label}", if open { "▾" } else if ui.c.turned() { "◂" } else { "▸" }), &ui.pal.font(1.0).semibold(), ui.w)?;
    let f = Frame { x: ui.x, y: ui.y, w: t.width + 12.0, h: t.height + 8.0 };
    ui.c.text(&t, f.x + 4.0, f.y + 4.0, ui.pal.text);
    ui.hit(f, On::Local(key), label, pebble_ui::a11y::Role::Button)?;
    if let Some(h) = ui.hits.last_mut() { h.toggled = Some(open); }
    ui.rows.push((label.to_string(), ui.y, f.h));
    ui.y += f.h + 6.0;
    Ok(open)
}

/// A look to choose (Pip's look, the app icon): Pip in those colours with its name under him.
/// icon: which app icon to show instead of Pip in that look
fn look_cell(ui: &mut Ui, f: Frame, icon: Option<usize>, look: &str, label: &str, on: bool, act: Act, v: &View) -> Result<()> {
    let hover = ui.hovered(f);
    ui.rect(f.x, f.y, f.w, f.h, 12.0, if on { ui.pal.accent.alpha(0.14) } else if hover { ui.pal.s3 } else { ui.pal.s2 })?;
    if !on { ui.pal.edge(ui.c, f, 12.0)?; }
    if on { let p = ui.c.gfx.rrect(f.x, f.y, f.w, f.h, 12.0, 12.0)?; ui.c.stroke(&p, ui.pal.accent, 2.0); }
    let p = &v.settings.pip;
    let (body, visor) = pip::colors(look, &p.body, &p.visor, &v.theme.tokens);
    if let Some(n) = icon {
        if let Some(img) = icon_picture(n) { ui.c.image(&img, f.x + f.w / 2.0 - 22.0, f.y + 7.0, 44.0, 44.0, 0.0, 1.0)?; }
    } else { pip::draw(ui.c, &PipLook { x: f.x + f.w / 2.0, y: f.y + 28.0, size: 26.0, mood: Mood::Idle, color: ui.pal.running, body, visor, pearl: pearl_of(ui, p, false), ..Default::default() })?; }
    let t = ui.layout(label, &ui.pal.font(0.82), f.w - 6.0)?;
    ui.c.text(&t, f.x + (f.w - t.width) / 2.0, f.y + f.h - t.height - 6.0, if on { ui.pal.text } else { ui.pal.muted });
    ui.hit(f, On::Act(act), label, pebble_ui::a11y::Role::RadioButton)?;
    if let Some(h) = ui.hits.last_mut() { h.toggled = Some(on); }
    Ok(())
}

/// Pip at rest (or glad) as a pearl, if that is how he is drawn.
pub(crate) fn pearl_of(ui: &Ui, p: &pebble_core::settings::Pip, glad: bool) -> Option<pebble_island::pearl::Pearl> {
    use pebble_island::pearl::{Pearl, resting_glow};
    (p.style == "pearl").then(|| Pearl::of(if glad { ui.pal.done } else { resting_glow(ui.pal.accent) }, !glad, pip::is_light(ui.pal.bg)))
}

/// The app icons (copper, black pearl, graphite), decoded once.
fn icon_picture(n: usize) -> Option<pebble_ui::gfx::Image> {
    const ART: [&[u8]; 3] = [include_bytes!("../../pebble-app/res/copper.png"), include_bytes!("../../pebble-app/res/blackpearl.png"), include_bytes!("../../pebble-app/res/graphite.png")];
    thread_local!(static DONE: [std::cell::OnceCell<Option<pebble_ui::gfx::Image>>; 3] = const { [const { std::cell::OnceCell::new() }; 3] });
    DONE.with(|d| d[n].get_or_init(|| pebble_ui::gfx::Image::decode(ART[n], 88).ok()).clone())
}

/// A secret: never shown; what you paste is saved (encrypted by the app) and the field empties.
fn secret(ui: &mut Ui, f: Frame, id: &str, label: &str, saved: bool, commit: impl Fn(&str) -> Act + 'static) -> Result<()> {
    let placeholder = t(if saved { "secret.replace" } else { "secret.paste" });
    ui.st.local.insert(format!("secret:{id}"));
    ui.field(f, id, label, "", &placeholder, move |x| (!x.trim().is_empty()).then(|| commit(x.trim())))
}

fn connectors(ui: &mut Ui, v: &View) -> Result<()> {
    use pebble_connectors::{FieldKind, Status};
    ui.h1(&t("tab.connectors"), None)?;
    for c in &v.connectors {
        let name = t_or(&format!("c.{}.name", c.id), &c.name);
        let desc = t_or(&format!("c.{}.desc", c.id), &c.description);
        let problem = c.status == Status::NeedsAttention;
        let state = t(if !c.enabled { "connectors.off" } else if problem { "connectors.attention" } else if c.status == Status::On { "connectors.on" } else { "connectors.starting" });
        ui.card()?;
        let f = ui.row(&name, Some(&format!("{desc}\n{state}")), None, 40.0, 22.0)?;
        ui.switch(f, c.enabled, &name, Act::Connector(c.id.clone()), false)?;
        if c.enabled {
            if let (true, Some(e)) = (problem, &c.error) {
                let h = ui.layout(e, &ui.pal.font(0.88).wrapped(), ui.w - 48.0)?.height;
                ui.rect(ui.x + 16.0, ui.y, ui.w - 32.0, h + 14.0, 8.0, ui.pal.question.alpha(0.14))?;
                ui.text(e, &ui.pal.font(0.88).wrapped(), ui.x + 24.0, ui.y + 7.0, ui.w - 48.0, ui.pal.text)?;
                ui.y += h + 20.0;
            }
            for fl in &c.fields {
                let label = t_or(&format!("c.{}.{}", c.id, fl.key), &fl.label);
                let (id, key) = (c.id.clone(), fl.key.clone());
                let fid = format!("c.{}.{}", c.id, fl.key);
                if fl.pick.is_some() {
                    pick(ui, v, c, fl, &label)?;
                } else if fl.kind == FieldKind::Bool {
                    ui.switch_row(&label, None, fl.value == json!(true), Act::ConnectorSet(id, key, json!(fl.value != json!(true))))?;
                } else if let FieldKind::Choice(opts) = &fl.kind {
                    let opts = opts.iter().map(|o| choice(o.clone(), fl.value == json!(o), Act::ConnectorSet(id.clone(), key.clone(), json!(o)))).collect();
                    ui.select_row(&label, None, &fid, opts)?;
                } else {
                    let hint = if fl.secret { Some(t(if fl.set { "secret.savedState" } else { "secret.notSetState" })) } else if fl.required { Some(t("connectors.needed")) } else { None };
                    let f = ui.row(&label, hint.as_deref(), None, 240.0, 30.0)?;
                    if fl.secret {
                        secret(ui, f, &fid, &label, fl.set, move |x| Act::ConnectorSet(id.clone(), key.clone(), json!(x)))?;
                    } else {
                        let (shown, kind) = match &fl.kind {
                            FieldKind::List => (fl.value.as_array().map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")).unwrap_or_default(), 1),
                            FieldKind::Number => (fl.value.as_f64().map(num).unwrap_or_default(), 2),
                            _ => (fl.value.as_str().unwrap_or_default().to_string(), 0),
                        };
                        let placeholder = if kind == 1 { t("connectors.list") } else { String::new() };
                        ui.field(f, &fid, &label, &shown, &placeholder, move |x| {
                            let value = match kind {
                                1 => json!(x.split(',').map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>()),
                                2 => json!(x.trim().parse::<f64>().ok()?),
                                _ => json!(x),
                            };
                            Some(Act::ConnectorSet(id.clone(), key.clone(), value))
                        })?;
                    }
                }
            }
        }
        ui.end()?;
        if c.enabled && c.id == "webhook" && c.status == Status::On { ui.link(&t("connectors.webhook"), On::Act(Act::CopyWebhook(c.id.clone())))?; }
    }
    ui.y += 4.0;
    ui.button(ui.x, ui.y, &t("connectors.edit"), On::Act(Act::Open("connectors")), false, false)?;
    ui.y += 46.0;
    Ok(())
}

/// A field filled by "Find values": the button, then what was found to choose from (with a filter).
fn pick(ui: &mut Ui, v: &View, c: &pebble_connectors::View, fl: &pebble_connectors::Field, label: &str) -> Result<()> {
    let open = v.pick.as_ref().filter(|p| p.id == c.id && p.key == fl.key);
    let loading = open.is_some_and(|p| p.loading);
    let items: Vec<&pebble_connectors::Found> = open.map(|p| p.items.iter().collect()).unwrap_or_default();
    let filter_id = format!("pick.{}.{}", c.id, fl.key);
    let filter = ui.st.fields.get(&filter_id).map(|f| f.edit.text.to_lowercase()).unwrap_or_default();
    let shown: Vec<_> = items.into_iter().filter(|x| filter.is_empty() || format!("{} {}", x.label, x.value).to_lowercase().contains(&filter)).take(80).collect();
    let list_h = if open.is_some_and(|p| !p.items.is_empty()) { 38.0 + (shown.len().min(8) as f32) * 30.0 } else { 0.0 };
    let err_h = if open.and_then(|p| p.error.as_ref()).is_some() { 26.0 } else { 0.0 };
    let current = fl.value.as_str().filter(|s| !s.is_empty()).map(|x| tv("pick.current", &[("value", x)]));
    let f = ui.col(label, current.as_deref(), 30.0 + err_h + list_h)?;
    let w = ui.button(f.x, f.y, &t(if loading { "pick.finding" } else { "pick.find" }), On::Act(Act::ConnectorPick(c.id.clone(), fl.key.clone())), false, loading)?;
    if open.is_some() { ui.button(f.x + w + 8.0, f.y, &t("pick.close"), On::Act(Act::ConnectorPickClose), false, false)?; }
    let mut y = f.y + 36.0;
    if let Some(e) = open.and_then(|p| p.error.as_ref()) { ui.text(e, &ui.pal.font(0.88), f.x, y, f.w, ui.pal.error)?; y += err_h; }
    if list_h > 0.0 {
        ui.field(Frame { x: f.x, y, w: f.w.min(320.0), h: 30.0 }, &filter_id, &t("pick.filter"), &filter, &t("pick.filter"), |_| None)?;
        y += 38.0;
        for x in shown.into_iter().take(8) {
            let r = Frame { x: f.x, y, w: f.w, h: 28.0 };
            if ui.hovered(r) { ui.rect(r.x, r.y, r.w, r.h, 6.0, ui.pal.s3)?; }
            ui.text(&x.label, &ui.pal.font(0.88), r.x + 8.0, r.y + 5.0, r.w * 0.6, ui.pal.text)?;
            let vt = ui.layout(&x.value, &ui.pal.font(0.88).semibold(), r.w * 0.35)?;
            ui.c.text(&vt, r.x + r.w - vt.width - 8.0, r.y + 5.0, ui.pal.text);
            ui.hit(r, On::Act(Act::ConnectorSet(c.id.clone(), fl.key.clone(), json!(x.path))), &format!("{} {}", x.label, x.value), pebble_ui::a11y::Role::ListItem)?;
            y += 30.0;
        }
    }
    Ok(())
}

/// The release notes that come with Pebble Native, newest first (add each release's file here).
pub const NOTES: &[(&str, &str)] = &[
    ("0.11.0", include_str!("../../../release-notes/0.11.0.md")),
    ("0.10.0", include_str!("../../../release-notes/0.10.0.md")),
    ("0.9.0", include_str!("../../../release-notes/0.9.0.md")),
    ("0.8.0", include_str!("../../../release-notes/0.8.0.md")),
    ("0.7.1", include_str!("../../../release-notes/0.7.1.md")),
    ("0.7.0", include_str!("../../../release-notes/0.7.0.md")),
    ("0.6.0", include_str!("../../../release-notes/0.6.0.md")),
    ("0.5.0", include_str!("../../../release-notes/0.5.0.md")),
    ("0.4.0", include_str!("../../../release-notes/0.4.0.md")),
    ("0.3.0", include_str!("../../../release-notes/0.3.0.md")),
    ("0.2.0", include_str!("../../../release-notes/0.2.0.md")),
    ("0.1.0", include_str!("../../../release-notes/0.1.0.md")),
];

/// "0.5.0" → (0, 5, 0)
fn ver(s: &str) -> (u32, u32, u32) {
    let mut n = s.split_whitespace().next().unwrap_or("").trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0));
    (n.next().unwrap_or(0), n.next().unwrap_or(0), n.next().unwrap_or(0))
}

/// Notes up to the version running, a button per release, the chosen one's notes.
fn whats_new(ui: &mut Ui, v: &View) -> Result<()> {
    ui.h1(&t("tab.whatsnew"), None)?;
    let now = ver(&v.version);
    let releases: Vec<_> = NOTES.iter().filter(|(r, _)| v.version.is_empty() || ver(r) <= now).collect();
    let chosen = releases.iter().position(|(r, _)| ui.st.local.contains(&format!("release:{r}"))).unwrap_or(0);
    let mut x = ui.x;
    for (i, (r, _)) in releases.iter().enumerate() {
        let label = if i == 0 { format!("{r} · {}", t("whatsnew.latest")) } else { r.to_string() };
        // a narrow window: the next button goes on a new line, not past the edge
        if x > ui.x && x + ui.button_size(&label)? > ui.x + ui.w { x = ui.x; ui.y += 36.0; }
        x += ui.button(x, ui.y, &label, On::Local(format!("release:{r}")), i == chosen, false)? + 6.0;
        if let Some(h) = ui.hits.last_mut() { h.role = pebble_ui::a11y::Role::Tab; h.toggled = Some(i == chosen); }
    }
    ui.y += 46.0;
    let Some((r, text)) = releases.get(chosen) else { return Ok(()) };
    // the notes are in English: from left to right on a turned window too
    let turned = ui.c.turned();
    if turned { ui.c.turn(ui.x, ui.w); }
    ui.h2(&format!("Pebble Native {r}"), None)?;
    for line in text.lines() {
        let plain = line.replace("**", "").replace('`', "");
        let trimmed = plain.trim_start();
        if trimmed.is_empty() { ui.y += 4.0; continue }
        if let Some(h) = trimmed.strip_prefix("### ") { ui.h2(h, None)?; continue }
        let (indent, body) = match trimmed.strip_prefix("- ") {
            Some(b) => (12.0 + (plain.len() - trimmed.len()) as f32 * 6.0, format!("•  {b}")),
            None => (4.0, trimmed.to_string()),
        };
        ui.y += ui.text(&body, &ui.pal.font(0.95).wrapped(), ui.x + indent, ui.y, ui.w - indent - 8.0, ui.pal.text)? + 5.0;
    }
    if turned { ui.c.turn(ui.x, ui.w); }
    Ok(())
}
