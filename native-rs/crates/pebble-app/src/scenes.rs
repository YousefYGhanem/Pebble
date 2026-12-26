// Test mode: made-up sessions and a made-up day on the island (`--scene=name`, Settings → Advanced, and --shots).
// While a scene plays, the real sessions and the real day wait; "off" brings them back.
use pebble_island::chat::{Chat, Message};
use pebble_island::day::{self as d, PageId};
use pebble_island::island::Island;
use pebble_island::pip::Mood;
use pebble_island::widgets as wd;
use pebble_state::{Agent, Ask, Diff, QOption, Question, Session, Status, Step, StepKind, Usage, Window};

/// (id, label in Settings)
pub const SCENES: &[(&str, &str)] = &[
    ("resting", "Resting"), ("working", "Working"), ("ask", "Asks permission"), ("question", "Asks a question"), ("plan", "Has a plan"),
    ("reply", "Done, waits for a reply"), ("done", "Done"), ("error", "Error"), ("open", "Open page"), ("split", "Split pill"), ("tucked", "Tucked"),
    ("pip-curious", "Pip: curious"), ("pip-focused", "Pip: focused"), ("pip-alert", "Pip: asks you"), ("pip-happy", "Pip: happy (+ confetti)"),
    ("pip-love", "Pip: love (+ hearts)"), ("pip-sleepy", "Pip: sleepy"), ("pip-dizzy", "Pip: dizzy"), ("pip-grumpy", "Pip: grumpy"),
    ("pip-dancing", "Pip: dancing"), ("pip-sad", "Pip: sad (error)"),
    ("music", "Music playing (wave + lyrics)"), ("music-agent", "Music + an agent working"), ("focus", "Focus timer running"),
    ("drop", "A file dragged over the island"),
    ("page-home", "Page: Home"), ("page-agents", "Page: Agents"), ("page-music", "Page: Music"), ("page-files", "Page: Files"),
    ("page-phone", "Page: Files → phone drop"), ("page-clipboard", "Page: Clipboard"), ("page-notes", "Page: Notes"),
    ("page-usage", "Page: Agents → Usage"), ("page-week", "Page: Agents → History (your week)"), ("page-actions", "Page: Widgets with buttons"),
    ("page-focus", "Page: Focus"), ("page-widgets", "Page: Widgets (connectors)"), ("page-pip", "Page: Pip's chat"), ("page-thinks", "Page: Pip thinks"),
    ("strip", "Game strip"), ("activity", "A live activity (score)"), ("hello", "Hello (startup)"), ("bye", "Goodbye (without quitting)"),
    ("jelly", "Jelly kick"),
];

pub fn known(name: &str) -> bool { SCENES.iter().any(|(id, _)| *id == name) }

fn step(now: i64, kind: StepKind, text: &str) -> Step { Step { at: now - 20_000, kind, text: text.into(), failed: false } }

pub fn running(now: i64) -> Session {
    Session {
        id: "a1b2c3d4-run".into(), agent: Agent::Claude, project: "pebble".into(), cwd: Some(r"C:\Projects\pebble".into()), status: Status::Running,
        detail: "Editing island.rs".into(), prompt: Some("Make the island spring open faster and keep Pip's blink".into()),
        at: now, started_at: Some(now - 94_000), context: Some(38.0), model: Some("Opus 5.5".into()), window_pid: Some(1),
        steps: vec![step(now, StepKind::Read, "island.rs"), step(now, StepKind::Search, "spring response"), step(now, StepKind::Run, "cargo test -p pebble-island"), step(now, StepKind::Edit, "island.rs")],
        diff: Some(Diff { file: "src/island.rs".into(), line: 263, removed: vec!["    sp.step(dt, response / speed, 1.0);".into()], added: vec!["    sp.step(dt, response * 0.8 / speed, 1.0);".into(), "    // a touch quicker, as Pebble feels".into()] }),
        ..Default::default()
    }
}

pub fn permission(now: i64) -> Session {
    Session {
        id: "e5f6a7b8-ask".into(), agent: Agent::Codex, project: "site".into(), status: Status::Question, detail: "Run npm run build".into(), at: now,
        ask: Some(Ask::Permission { tool: "Bash".into(), summary: "npm run build".into(), input: serde_json::from_str(r#"{"command":"npm run build"}"#).unwrap_or_default(), can_always: true }),
        ..Default::default()
    }
}

pub fn question(now: i64) -> Session {
    Session {
        id: "c9d0e1f2-q".into(), agent: Agent::Claude, project: "videos".into(), status: Status::Question, detail: "Asks you".into(), at: now,
        prompt: Some("Cut the launch film".into()),
        ask: Some(Ask::Question { input: Default::default(), questions: vec![Question {
            question: "Which length should the launch film be?".into(), header: Some("Length".into()), multi_select: false,
            options: vec![QOption { label: "30 seconds (Recommended)".into(), description: None }, QOption { label: "60 seconds".into(), description: None }, QOption { label: "90 seconds".into(), description: None }],
        }, Question {
            // three questions: more than the island's height, so the list scrolls
            question: "Should it end on the download page?".into(), header: Some("Ending".into()), multi_select: false,
            options: vec![QOption { label: "Yes (Recommended)".into(), description: None }, QOption { label: "No".into(), description: None }],
        }, Question {
            question: "Music under the voice-over?".into(), header: Some("Music".into()), multi_select: false,
            options: vec![QOption { label: "Soft (Recommended)".into(), description: None }, QOption { label: "None".into(), description: None }],
        }] }),
        ..Default::default()
    }
}

fn plan(now: i64) -> Session {
    Session {
        id: "b7c8d9e0-plan".into(), agent: Agent::Claude, project: "pebble".into(), status: Status::Question, detail: "Has a plan".into(), at: now,
        ask: Some(Ask::Plan { input: Default::default(), plan: "## Faster island\n1. Lower the spring's response by a fifth\n2. Keep Pip's blink timing\n3. Run the island tests".into() }),
        ..Default::default()
    }
}

pub fn usage(now: i64) -> Vec<(Agent, Usage)> {
    vec![(Agent::Claude, Usage { five_hour: Some(Window { used: 62.0, resets_at: now + 2 * 3_600_000 }), seven_day: Some(Window { used: 81.0, resets_at: now + 3 * 86_400_000 }), ..Default::default() })]
}

/// Limits heading everywhere: calm, full before the reset, nearly there.
pub fn busy_usage(now: i64) -> Vec<(Agent, Usage)> {
    let w = |used, hours: f64| Some(Window { used, resets_at: now + (hours * 3_600_000.0) as i64 });
    vec![
        (Agent::Claude, Usage { five_hour: w(64.0, 2.4), seven_day: w(31.0, 96.0), extra: vec![pebble_state::ExtraWindow { name: "Opus".into(), used: 78.0, resets_at: now + 96 * 3_600_000 }], ..Default::default() }),
        (Agent::Codex, Usage { five_hour: w(12.0, 1.5), seven_day: w(93.0, 9.6), ..Default::default() }),
    ]
}

/// Seven days, oldest first, one of them empty.
pub fn week(now: i64) -> Vec<(i64, pebble_state::today::Day)> {
    use pebble_state::today::{AgentDay, empty_day};
    [(3, 1_900, 1.1), (7, 5_200, 4.2), (12, 11_800, 9.8), (0, 0, 0.0), (4, 3_100, 2.4), (9, 7_400, 6.1), (6, 5_400, 3.2)].into_iter().zip((0..7).rev()).map(|((tasks, seconds, cost), back)| {
        let at = now - back * 86_400_000;
        let mut d = empty_day(at, 0);
        (d.tasks, d.seconds) = (tasks, seconds);
        if tasks > 0 { d.agents = [(Agent::Claude, AgentDay { tasks: tasks - tasks / 3, seconds: seconds * 7 / 10, cost }), (Agent::Codex, AgentDay { tasks: tasks / 3, seconds: seconds * 3 / 10, cost: 0.0 })].into(); }
        (at, d)
    }).collect()
}

pub fn past_tasks(now: i64) -> Vec<pebble_state::HistoryItem> {
    [("pebble", "Make the island spring open faster", "Done: the spring answers a fifth quicker.", 94, 2), ("site", "Add the new screenshots", "Both languages have them.", 312, 5)].into_iter().enumerate()
        .map(|(i, (project, prompt, result, seconds, files))| pebble_state::HistoryItem { at: now - (i as i64 + 1) * 1_500_000, agent: Agent::Claude, project: project.into(), cwd: None, prompt: prompt.into(), result: result.into(), files, seconds }).collect()
}

/// Cards with buttons: one works, one says why it did not.
pub fn action_cards() -> Vec<wd::Widget> {
    let row = |id: &str, text: &str, sub: &str, tone, button: (&str, bool)| wd::Row { id: id.into(), text: text.into(), sub: sub.into(), tone, link: true, buttons: vec![wd::Button { id: button.0.into(), label: String::new(), sure: button.1 }], ..Default::default() };
    vec![
        wd::Widget { connector: "github".into(), id: "card".into(), title: Some("GitHub".into()), text: "1 review for you".into(), icon: Some("agents".into()), tone: wd::Tone::Error, lines: vec!["3 unread notifications".into()], link: Some("https://github.com".into()), rows: vec![
            row("a", "Add Mollie to checkout", "webshop #41 · waits for your review", wd::Tone::Warn, ("approve", true)),
            row("b", "Fix cart total with a coupon", "webshop #39 · checks passed", wd::Tone::Ok, ("merge", true)),
            wd::Row { busy: Some("rerun".into()), ..row("c", "Faster product search", "webshop #37 · 2 checks failed", wd::Tone::Error, ("rerun", false)) },
        ], ..Default::default() },
        wd::Widget { connector: "localhost".into(), id: "card".into(), title: Some("Local servers".into()), text: "2 running".into(), icon: Some("web".into()), tone: wd::Tone::Ok, lines: vec!["Not running: 8080".into()], link: Some("http://localhost:3000".into()), rows: vec![
            row("3000", "localhost:3000", "", wd::Tone::Ok, ("stop", true)),
            wd::Row { note: Some("com.docker.backend runs this one: stop it there".into()), ..row("5173", "localhost:5173", "", wd::Tone::Ok, ("stop", true)) },
        ], ..Default::default() },
    ]
}

/// A made-up cover: a warm sun over blue.
fn cover() -> pebble_ui::gfx::Image {
    const N: i32 = 128;
    let px = (0..N * N).flat_map(|i| {
        let (x, y) = (i % N, i / N);
        if (x - 80).pow(2) + (y - 52).pow(2) < 900 { [92, 158, 246, 255] } else { [(150 - y / 2) as u8, (60 + y / 3) as u8, (30 + x / 2) as u8, 255] }
    }).collect();
    pebble_ui::gfx::Image { width: N as u32, height: N as u32, bgra: std::sync::Arc::new(px) }
}

/// A full day: music, files, clips, notes, tasks, focus, widgets, batteries.
pub fn day(now: i64) -> d::Day {
    let task = |id: &str, text: &str, due: Option<i64>, done: bool| d::Task { id: id.into(), text: text.into(), due, daily: false, done, done_at: done.then_some(now - 50 * 60_000) };
    d::Day {
        music_on: true,
        media: Some(d::Media { title: "Blue in Green".into(), artist: "Miles Davis".into(), album: "Kind of Blue".into(), app: "Spotify.exe".into(), playing: true,
            can_previous: true, can_next: true, can_seek: true, position_ms: 94_000, duration_ms: 337_000, at_ms: now }),
        cover: Some(cover()),
        lyrics: vec![(80_000, "(piano)".into()), (92_000, "a quiet line, sung low".into()), (101_000, "the next one waits".into()), (108_000, "till the quiet said it back again".into())],
        level: 0.6, volume: Some((0.42, false)), mic_muted: Some(false), power: Some(d::Power::Balanced), cpu: 12, ram: 48, wifi: Some(true), bluetooth: Some(false),
        shelf: vec![d::ShelfFile { path: r"C:\Users\you\Downloads\report.pdf".into(), name: "report.pdf".into(), size: 482_113, icon: None },
            d::ShelfFile { path: r"C:\Users\you\Pictures\Pebble\Snip.png".into(), name: "Snip 2026-12-04 11.58.png".into(), size: 91_204, icon: None }],
        clipboard_on: true,
        clips: vec![d::Clip { id: 1, text: Some("cargo test -p pebble-island".into()), thumb: None, size: String::new(), pinned: true, at: now - 60_000 },
            d::Clip { id: 2, text: Some("sk-a••••••mnop".into()), thumb: None, size: String::new(), pinned: false, at: now - 300_000 },
            d::Clip { id: 3, text: Some("Meet at 4 in the small room".into()), thumb: None, size: String::new(), pinned: false, at: now - 900_000 }],
        notes: vec![d::Note { id: "n1".into(), text: "Release notes 0.2.0\nHome, Music, Files, Clipboard, Notes, Focus".into(), at: now - 120_000 },
            d::Note { id: "n2".into(), text: "Groceries\nmilk, dates, bread".into(), at: now - 86_400_000 }],
        tasks: vec![task("t1", "Send the invoice", Some(now + 3_600_000), false), task("t2", "Water the plants", None, true), task("t3", "Call the bank", None, false)],
        focus: Some(d::Focus { left_s: 1112, total_s: 1500, paused: false, on_break: false, round: 1, rounds: 4 }),
        focus_sound: "rain".into(),
        prayer: Some(("asr".into(), now + 2 * 3_600_000)),
        screen: vec![("Code".into(), 7_380), ("Chrome".into(), 3_100)],
        glasses: 3,
        widgets: vec![
            wd::Widget { connector: "github".into(), id: "reviews".into(), kind: wd::Kind::Card, title: Some("GitHub".into()), text: "2 reviews · 5 unread".into(), icon: Some("agents".into()), tone: wd::Tone::Warn,
                lines: vec!["Fix the island's spring".into(), "Pebble Native M4".into()], link: Some("https://github.com/pulls/review-requested".into()), ..Default::default() },
            wd::Widget { connector: "weather".into(), id: "now".into(), kind: wd::Kind::Card, title: Some("Amman".into()), text: "14°".into(), icon: Some("🌦️".into()),
                lines: vec!["Rain in the next hour".into()], ..Default::default() },
            wd::Widget { connector: "calendar".into(), id: "next".into(), kind: wd::Kind::Card, title: Some("Calendar".into()), text: "Design review · 15:00".into(), icon: Some("history".into()),
                lines: vec!["in 3 h".into()], events: vec![("Design review".into(), now + 24 * 60_000), ("Lunch with Sam".into(), now + 150 * 60_000)], ..Default::default() },
            wd::Widget { connector: "countdowns".into(), id: "all".into(), kind: wd::Kind::Card, title: Some("Countdowns".into()), text: "New year · 27 days".into(), icon: Some("🎉".into()), tone: wd::Tone::Ok, ..Default::default() },
            wd::Widget { connector: "weather".into(), id: "chip".into(), kind: wd::Kind::Chip, text: "🌦️ 14°".into(), ..Default::default() },
        ],
        trouble: vec![wd::Trouble { name: "DeepSeek balance".into(), problem: "needs your API key".into() }],
        batteries: vec![
            wd::Battery { name: "MX Master 3S".into(), kind: wd::Accessory::Mouse, level: 14, charging: false },
            wd::Battery { name: "Xbox Wireless Controller".into(), kind: wd::Accessory::Controller, level: 62, charging: true },
            wd::Battery { name: "WH-1000XM5".into(), kind: wd::Accessory::Headset, level: 80, charging: false },
        ],
        sensors: wd::Sensors { gpu: Some(87), gpu_temp: Some(71), cpu_temp: None },
        agents_day: Some((true, pebble_state::today::Day { day: "2026-12-04".into(), tasks: 5, seconds: 4_920, files: 12, agents: Default::default(),
            spent: [(Agent::Claude, pebble_state::today::Spent { unit: pebble_state::today::Unit::Percent, base: 70.0, prev: 0.0, acc: 81.0, at: 0 })].into() })),
        ..Default::default()
    }
}

pub fn activities() -> Vec<wd::Widget> {
    vec![wd::Widget { connector: "scores".into(), id: "live".into(), kind: wd::Kind::Activity, title: Some("Arsenal 2–1 Chelsea".into()), text: "67'".into(), icon: Some("⚽".into()), ..Default::default() },
        wd::Widget { connector: "webhook".into(), id: "upload".into(), kind: wd::Kind::Activity, title: Some("Upload".into()), text: "site build".into(), progress: Some(64.0), ..Default::default() }]
}

/// Puts the scene on the island. False: no scene by that name.
pub fn play(island: &mut Island, name: &str, now: i64) -> bool {
    if !known(name) { return false }
    let full = day(now);
    let quiet = d::Day { media: None, focus: None, ..full.clone() };
    let (mut sessions, mut today, mut open, mut page) = (vec![], d::Day::default(), false, None);
    island.mood_override = None;
    island.tucked = false;
    island.set_dropping(false);
    match name {
        "working" => sessions = vec![running(now)],
        "ask" => sessions = vec![permission(now), running(now)],
        "question" => sessions = vec![question(now)],
        "plan" => sessions = vec![plan(now)],
        "reply" => sessions = vec![Session { status: Status::Done, detail: "Waits for your reply".into(), ..running(now) }],
        "done" => sessions = vec![Session { status: Status::Done, detail: "Finished".into(), diff: None, ..running(now) }],
        "error" | "pip-sad" => sessions = vec![Session { status: Status::Error, detail: "cargo test failed".into(), diff: None, ..running(now) }],
        "open" => (sessions, open) = (vec![running(now)], true),
        "tucked" => island.tucked = true,
        "music" => today = d::Day { focus: None, ..full.clone() },
        "music-agent" | "split" => (sessions, today) = (vec![running(now)], d::Day { focus: None, ..full.clone() }),
        "focus" => today = d::Day { media: None, ..full.clone() },
        "drop" => island.set_dropping(true),
        "strip" => today = d::Day { strip: true, ..quiet.clone() },
        "activity" => today = d::Day { widgets: activities(), ..quiet.clone() },
        "page-phone" => {
            let qr = pebble_drop::qr_modules("http://192.168.1.8:47912/#k=test-scene-not-a-key").unwrap_or_default();
            today = d::Day { drop: Some(d::PhoneDrop { qr, expires_at_ms: now + 3_600_000, ..Default::default() }), ..full.clone() };
            (open, page) = (true, Some(PageId::Files));
        }
        "page-usage" | "page-week" => (sessions, today, open, page) = (vec![running(now)], d::Day { week: week(now), ..full.clone() }, true, Some(PageId::Agents)),
        "page-actions" => (today, open, page) = (d::Day { widgets: action_cards(), ..full.clone() }, true, Some(PageId::Widgets)),
        p if p.starts_with("page-") => {
            let id = match p { "page-agents" => PageId::Agents, "page-music" => PageId::Music, "page-files" => PageId::Files, "page-clipboard" => PageId::Clipboard,
                "page-notes" => PageId::Notes, "page-focus" => PageId::Focus, "page-widgets" => PageId::Widgets, "page-pip" | "page-thinks" => PageId::Chat, _ => PageId::Home };
            if p == "page-thinks" { island.set_chat(Chat { name: "Pip".into(), provider: "Free AI".into(), ready: true, busy: true, messages: vec![Message { id: 1, user: true, text: "What should I do before my 10 o’clock review?".into(), look: None, acts: vec![] }], ..Default::default() }); }
            if id == PageId::Agents { sessions = vec![permission(now), running(now)] }
            (today, open, page) = (full.clone(), true, Some(id));
        }
        _ => {}
    }
    island.mood_override = match name {
        "pip-curious" => Some(Mood::Curious), "pip-focused" => Some(Mood::Focused), "pip-alert" => Some(Mood::Alert), "pip-happy" => Some(Mood::Happy),
        "pip-love" => Some(Mood::Love), "pip-sleepy" => Some(Mood::Sleepy), "pip-dizzy" => Some(Mood::Dizzy), "pip-grumpy" => Some(Mood::Grumpy),
        "pip-dancing" => Some(Mood::Dancing), "pip-sad" => Some(Mood::Sad), _ => None,
    };
    (island.page.usage, island.page.history) = (name == "page-usage", name == "page-week");
    island.set_state(sessions, if name == "page-usage" { busy_usage(now) } else { usage(now) }, if name == "page-week" { past_tasks(now) } else { vec![] }, now);
    island.set_day(today);
    match page { Some(p) => island.open_page(p), None => island.open = open }
    if page.is_none() && !open { island.open = false }
    match name {
        "pip-happy" => { island.confetti(); island.kick(); }
        "pip-love" => island.love(),
        "hello" => island.hello(),
        "bye" => island.bye(),
        "jelly" => island.kick(),
        _ => {}
    }
    true
}

impl crate::App {
    /// Test mode: a scene plays, or (None) the real sessions and day come back.
    pub fn play_scene(&mut self, name: Option<String>) {
        self.scene = name.filter(|n| known(n));
        self.island.in_scene = self.scene.is_some();
        self.push_chat(); // (the scene before this one may have had its own)
        match self.scene.clone() {
            Some(n) => { play(&mut self.island, &n, pebble_core::time::now_ms()); }
            None => {
                (self.island.mood_override, self.island.tucked, self.island.open) = (None, false, false);
                self.island.set_dropping(false);
                self.push_state();
                self.push_day();
            }
        }
        pebble_core::info!("scene", "{}", self.scene.as_deref().unwrap_or("off"));
        self.kick();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_plays() {
        let theme = pebble_core::theme::built_in("default").unwrap();
        for (id, _) in SCENES {
            let mut island = Island::new(Default::default(), theme.clone(), 400.0);
            assert!(play(&mut island, id, 1_796_385_600_000), "{id}");
        }
        let mut island = Island::new(Default::default(), theme, 400.0);
        assert!(!play(&mut island, "nope", 0));
        assert!(play(&mut island, "page-phone", 0) && island.open && island.day.drop.as_ref().is_some_and(|p| !p.qr.is_empty()));
        assert!(play(&mut island, "page-week", 0) && island.page.history && island.day.week.len() == 7);
        assert!(play(&mut island, "pip-grumpy", 0) && island.mood_override == Some(Mood::Grumpy));
        assert!(play(&mut island, "resting", 0) && island.mood_override.is_none() && !island.open);
    }
}
