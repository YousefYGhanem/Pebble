// Everything the user can change: the same JSON shape as Electron Pebble's settings.json (app/shared/settings.ts), so
// Import from Pebble is a copy. settings.json holds only what differs from the defaults; it is merged over them, read,
// then checked (`problems`). Choices stay strings, as in the TypeScript, and are checked against their lists here.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const STRIP_ITEMS: &[&str] = &["time", "cpu", "cpuTemp", "ram", "gpu", "gpuTemp", "agent", "music"];
pub const PRAYER_METHODS: &[&str] = &["MuslimWorldLeague", "Egyptian", "Karachi", "UmmAlQura", "Dubai", "MoonsightingCommittee", "NorthAmerica", "Kuwait", "Qatar", "Singapore", "Tehran", "Turkey"];
pub const CHIPS: &[&str] = &["none", "time", "battery", "cpu", "ram", "prayer"];
pub const PROVIDER_IDS: &[&str] = &["free", "claude-cli", "codex-cli", "anthropic", "openai", "gemini", "deepseek"];
pub const PIP_STYLES: &[&str] = &["pearl", "robot"];
pub const PIP_LOOKS: &[&str] = &["theme", "lavender", "cream", "graphite", "custom"];
pub const HIDEABLE_PAGES: &[&str] = &["chat", "music", "files", "clipboard", "notes", "focus", "widgets"];
/// Native's own agent hub port (Electron Pebble uses 47901), so both can be installed side by side.
pub const DEFAULT_PORT: u16 = 47911;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub version: u8,
    pub theme: String,
    pub general: General,
    pub island: Island,
    pub music: Music,
    pub clipboard: Enabled,
    pub screen_time: Enabled,
    pub wellness: Wellness,
    pub prayer: Prayer,
    pub focus_guard: FocusGuard,
    pub pip: Pip,
    pub motion: Motion,
    pub agents: Agents,
    pub terminals: Terminals,
    pub features: Features,
    pub strip: Strip,
    pub quick: Quick,
    pub chat: Chat,
    pub chat_apps: ChatApps,
    pub server: Server,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct General {
    pub language: String,
    pub welcomed: bool,
    pub tips_seen: Vec<String>,
    pub start_with_windows: bool,
    pub icon: String,
    pub updates: bool,
    pub toggle_shortcut: String,
    pub tuck_shortcut: String,
    pub buddy_shortcut: String,
    pub voice_shortcut: String,
    pub quick_shortcut: String,
    pub strip_shortcut: String,
    pub allow_shortcut: String,
    pub deny_shortcut: String,
    pub mic_shortcut: String,
}

/// 'main' or a display id
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Display {
    Id(i64),
    Named(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Island {
    pub style: String,
    pub open_on: String,
    pub display: Display,
    pub position: String,
    pub resting_width: i64,
    pub resting_height: i64,
    pub width: i64,
    pub height: i64,
    pub ask_width: i64,
    pub open_width: i64,
    pub offset_top: i64,
    pub see_through: f64,
    pub game_mode: bool,
    pub game_strip: bool,
    pub skins: bool,
    pub compact: String,
    pub chips: Chips,
    pub hidden_pages: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chips {
    pub left: String,
    pub right: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Music {
    pub enabled: bool,
    pub lyrics: bool,
    pub focus_sound: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Enabled {
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wellness {
    pub water: bool,
    pub water_minutes: i64,
    pub stand: bool,
    pub stand_minutes: i64,
    pub from: i64,
    pub to: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prayer {
    pub enabled: bool,
    pub city: String,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
    pub method: String,
    pub madhab: String,
    pub notify: bool,
    pub pause_music: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusGuard {
    pub enabled: bool,
    pub sites: Vec<String>,
    pub snooze_minutes: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pip {
    pub name: String,
    pub outfit: String,
    pub follow_mouse: bool,
    /// the glass pearl, or the robot he was before
    pub style: String,
    pub look: String,
    pub body: String,
    pub visor: String,
    pub sleep_after_minutes: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    pub mode: String,
    pub speed: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Agents {
    pub claude: Claude,
    pub codex: Enabled,
    pub gemini: Enabled,
    pub cursor: Enabled,
    pub opencode: Enabled,
    pub aider: Enabled,
    pub dsh: Enabled,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Claude {
    pub enabled: bool,
    pub answer_permissions: bool,
    pub plan_usage: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Terminals {
    pub min_seconds: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Features {
    pub sound: bool,
    pub toasts: bool,
    pub peeks: bool,
    pub batteries: bool,
    pub usage_alerts: bool,
    /// the PC doesn't go to sleep while an agent works (plugged in only)
    pub keep_awake: bool,
    pub notify: Notify,
    pub rest: Rest,
    pub done_seconds: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notify {
    pub asks: bool,
    pub done: bool,
    pub connectors: bool,
    pub extras: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rest {
    pub away: bool,
    pub games: bool,
    pub battery: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Strip {
    pub items: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Quick {
    pub translate_to: String,
    pub tools: bool,
    pub copy_to_ai: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Chat {
    pub provider: String,
    pub model: String,
    pub actions: bool,
    pub voice_send: bool,
    pub read_aloud: bool,
    pub voice: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChatApps {
    pub desktop: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Server {
    pub port: i64,
}

/// The defaults, as JSON (the TypeScript DEFAULTS, with Native's port).
pub fn defaults_json() -> Value {
    json!({
        "version": 1,
        "theme": "default",
        "general": { "language": "en", "welcomed": false, "tipsSeen": [], "startWithWindows": false, "icon": "lavender", "updates": true,
            "toggleShortcut": "Control+Alt+P", "tuckShortcut": "Control+Alt+H", "buddyShortcut": "Control+Alt+B", "voiceShortcut": "Control+Alt+Space",
            "quickShortcut": "Control+Alt+K", "stripShortcut": "Control+Alt+G", "micShortcut": "Control+Alt+M", "allowShortcut": "Control+Alt+Y", "denyShortcut": "Control+Alt+N" },
        "island": { "style": "notch", "openOn": "hover", "display": "main", "position": "center",
            "restingWidth": 180, "restingHeight": 32, "width": 340, "height": 36, "askWidth": 460, "openWidth": 680,
            "offsetTop": 8, "seeThrough": 0, "gameMode": true, "gameStrip": false, "skins": true, "compact": "detailed",
            "chips": { "left": "none", "right": "none" }, "hiddenPages": [] },
        "music": { "enabled": true, "lyrics": true, "focusSound": "off" },
        "clipboard": { "enabled": true },
        "screenTime": { "enabled": true },
        "wellness": { "water": false, "waterMinutes": 60, "stand": false, "standMinutes": 45, "from": 9, "to": 21 },
        "prayer": { "enabled": false, "city": "", "lat": null, "lng": null, "method": "MuslimWorldLeague", "madhab": "shafi", "notify": true, "pauseMusic": true },
        "focusGuard": { "enabled": false, "sites": ["youtube", "tiktok", "instagram", "reddit", "netflix", "twitch", "facebook"], "snoozeMinutes": 5 },
        "pip": { "name": "Pip", "outfit": "auto", "followMouse": true, "style": "pearl", "look": "theme", "body": "#ece9f6", "visor": "#15151c", "sleepAfterMinutes": 10 },
        "motion": { "mode": "system", "speed": 1 },
        "agents": { "claude": { "enabled": true, "answerPermissions": true, "planUsage": false }, "codex": { "enabled": true }, "gemini": { "enabled": true },
            "cursor": { "enabled": true }, "opencode": { "enabled": true }, "aider": { "enabled": true }, "dsh": { "enabled": true } },
        "terminals": { "minSeconds": 10 },
        "features": { "sound": true, "toasts": true, "peeks": true, "batteries": true, "usageAlerts": true, "keepAwake": false,
            "notify": { "asks": true, "done": true, "connectors": true, "extras": true }, "rest": { "away": true, "games": true, "battery": true }, "doneSeconds": 8 },
        "strip": { "items": ["time", "cpu", "gpu", "gpuTemp", "ram"] },
        "quick": { "translateTo": "auto", "tools": true, "copyToAi": true },
        "chat": { "provider": "free", "model": "", "actions": true, "voiceSend": true, "readAloud": false, "voice": "windows" },
        "chatApps": { "desktop": [] },
        "server": { "port": DEFAULT_PORT }
    })
}

impl Default for Settings {
    fn default() -> Self { serde_json::from_value(defaults_json()).expect("the defaults are valid") }
}

/// Deep-merges b over a (objects only; arrays and values from b replace).
pub fn merge(a: &Value, b: &Value) -> Value {
    match (a, b) {
        (Value::Object(a), Value::Object(b)) => {
            let mut out = a.clone();
            for (k, v) in b {
                let merged = out.get(k).map_or_else(|| v.clone(), |old| merge(old, v));
                out.insert(k.clone(), merged);
            }
            Value::Object(out)
        }
        _ => b.clone(),
    }
}

/// User JSON → valid settings, or the problems ("island.width: …").
pub fn parse(user: &Value) -> Result<Settings, Vec<String>> {
    let merged = merge(&defaults_json(), user);
    let s: Settings = serde_path_to_error::deserialize(merged).map_err(|e| vec![format!("{}: {}", e.path(), e.inner())])?;
    let p = problems(&s);
    if p.is_empty() { Ok(s) } else { Err(p) }
}

fn hex(c: &str) -> bool { c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|c| c.is_ascii_hexdigit()) }

fn chip(c: &str) -> bool {
    CHIPS.contains(&c) || c.strip_prefix("widget:").and_then(|r| r.split_once('/')).is_some_and(|(id, w)| {
        !id.is_empty() && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !w.is_empty() && w.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    })
}

/// The schema's ranges and lists (settings.ts), as "path: problem".
pub fn problems(s: &Settings) -> Vec<String> {
    let mut out = Vec::new();
    let mut range = |path: &str, v: f64, lo: f64, hi: f64| if !(lo..=hi).contains(&v) { out.push(format!("{path}: must be between {lo} and {hi}")) };
    let i = &s.island;
    range("island.restingWidth", i.resting_width as f64, 60.0, 600.0);
    range("island.restingHeight", i.resting_height as f64, 20.0, 60.0);
    range("island.width", i.width as f64, 120.0, 1200.0);
    range("island.height", i.height as f64, 24.0, 80.0);
    range("island.askWidth", i.ask_width as f64, 200.0, 1200.0);
    range("island.openWidth", i.open_width as f64, 300.0, 1400.0);
    range("island.offsetTop", i.offset_top as f64, 0.0, 200.0);
    range("island.seeThrough", i.see_through, 0.0, 60.0);
    range("wellness.waterMinutes", s.wellness.water_minutes as f64, 15.0, 240.0);
    range("wellness.standMinutes", s.wellness.stand_minutes as f64, 15.0, 180.0);
    range("wellness.from", s.wellness.from as f64, 0.0, 23.0);
    range("wellness.to", s.wellness.to as f64, 1.0, 24.0);
    if let Some(lat) = s.prayer.lat { range("prayer.lat", lat, -90.0, 90.0) }
    if let Some(lng) = s.prayer.lng { range("prayer.lng", lng, -180.0, 180.0) }
    range("focusGuard.snoozeMinutes", s.focus_guard.snooze_minutes as f64, 1.0, 120.0);
    range("pip.sleepAfterMinutes", s.pip.sleep_after_minutes, 1.0, 240.0);
    range("motion.speed", s.motion.speed, 0.5, 2.0);
    range("terminals.minSeconds", s.terminals.min_seconds as f64, 1.0, 3600.0);
    range("features.doneSeconds", s.features.done_seconds, 1.0, 600.0);
    range("server.port", s.server.port as f64, 1024.0, 65535.0);

    let mut one_of = |path: &str, v: &str, list: &[&str]| if !list.contains(&v) { out.push(format!("{path}: must be one of {}", list.join(", "))) };
    one_of("general.icon", &s.general.icon, &["lavender", "cream", "graphite"]);
    one_of("island.style", &i.style, &["notch", "floating"]);
    one_of("island.openOn", &i.open_on, &["hover", "click"]);
    one_of("island.position", &i.position, &["left", "center", "right"]);
    one_of("island.compact", &i.compact, &["detailed", "minimal"]);
    one_of("music.focusSound", &s.music.focus_sound, &["off", "rain", "deep", "waves"]);
    one_of("prayer.method", &s.prayer.method, PRAYER_METHODS);
    one_of("prayer.madhab", &s.prayer.madhab, &["shafi", "hanafi"]);
    one_of("pip.look", &s.pip.look, PIP_LOOKS);
    one_of("pip.style", &s.pip.style, PIP_STYLES);
    one_of("motion.mode", &s.motion.mode, &["system", "full", "reduced"]);
    one_of("chat.provider", &s.chat.provider, PROVIDER_IDS);
    one_of("chat.voice", &s.chat.voice, &["natural", "windows"]);
    for t in &s.general.tips_seen { one_of("general.tipsSeen", t, &["ask", "tuck", "drop"]) }
    for p in &i.hidden_pages { one_of("island.hiddenPages", p, HIDEABLE_PAGES) }
    for p in &s.strip.items { one_of("strip.items", p, STRIP_ITEMS) }
    for p in &s.chat_apps.desktop { one_of("chatApps.desktop", p, &["claude", "chatgpt"]) }

    let mut check = |path: &str, ok: bool, what: &str| if !ok { out.push(format!("{path}: {what}")) };
    check("version", s.version == 1, "must be 1");
    check("theme", !s.theme.is_empty(), "must not be empty");
    let lang = s.general.language.as_bytes();
    check("general.language", (lang.len() == 2 || (lang.len() == 5 && lang[2] == b'-' && lang[3..].iter().all(u8::is_ascii_uppercase))) && lang[..2].iter().all(u8::is_ascii_lowercase), "must look like en or en-GB");
    if let Display::Named(n) = &i.display { check("island.display", n == "main", "must be 'main' or a display id") }
    check("island.chips.left", chip(&i.chips.left), "unknown chip");
    check("island.chips.right", chip(&i.chips.right), "unknown chip");
    check("prayer.city", s.prayer.city.chars().count() <= 120, "too long");
    check("focusGuard.sites", s.focus_guard.sites.len() <= 50, "at most 50");
    check("pip.name", (1..=24).contains(&s.pip.name.chars().count()), "1 to 24 characters");
    check("pip.body", hex(&s.pip.body), "must be a colour like #aabbcc");
    check("pip.visor", hex(&s.pip.visor), "must be a colour like #aabbcc");
    check("strip.items", s.strip.items.len() <= STRIP_ITEMS.len(), "too many");
    check("quick.translateTo", s.quick.translate_to.len() <= 5, "too long");
    check("chat.model", s.chat.model.len() <= 100 && s.chat.model.chars().all(|c| c.is_ascii_alphanumeric() || "_.:/@-".contains(c)), "letters, digits and _.:/@- only");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_user_settings_are_merged_over_the_defaults() {
        let s = parse(&json!({ "island": { "width": 400 } })).unwrap();
        assert_eq!(s.island, Island { width: 400, ..Settings::default().island });
    }

    #[test]
    fn bad_values_are_reported_with_their_path() {
        let p = parse(&json!({ "island": { "width": "wide" } })).unwrap_err();
        assert!(p[0].starts_with("island.width"), "{p:?}");
        let p = parse(&json!({ "server": { "port": 1 } })).unwrap_err();
        assert!(p[0].starts_with("server.port"), "{p:?}");
    }

    #[test]
    fn pages_tips_colours_and_notifications() {
        assert!(parse(&json!({ "island": { "hiddenPages": ["chat", "notes"] } })).is_ok());
        assert!(parse(&json!({ "island": { "hiddenPages": ["agents"] } })).is_err());
        assert!(parse(&json!({ "features": { "notify": { "done": false } } })).is_ok());
        assert!(parse(&json!({ "general": { "tipsSeen": ["ask", "nope"] } })).is_err());
        assert!(parse(&json!({ "pip": { "look": "custom", "body": "red" } })).is_err());
        assert!(parse(&json!({ "island": { "chips": { "left": "widget:github/prs" } } })).is_ok());
        assert!(parse(&json!({ "island": { "chips": { "left": "widget:../x" } } })).is_err());
        assert!(parse(&json!({ "island": { "display": 2 } })).is_ok());
        assert_eq!(Settings::default().general.mic_shortcut, "Control+Alt+M");
        assert_eq!(Settings::default().server.port, 47911);
    }

    #[test]
    fn unknown_keys_are_ignored_like_zod() {
        assert!(parse(&json!({ "somethingNew": true, "island": { "later": 1 } })).is_ok());
    }
}
