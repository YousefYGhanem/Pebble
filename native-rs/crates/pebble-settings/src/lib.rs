#![allow(clippy::type_complexity)]
//! The Settings window (app/renderer/settings/App.svelte): a section list on the left with a search box, the chosen
//! section on the right. Every control saves at once: the window sends an `Act`, the app applies it (settings.json is
//! checked by the same schema) and sends the whole `View` back, so what you see is always what is saved.
use pebble_core::settings::Settings;
use pebble_core::theme::Theme;
use serde_json::{Value, json};

pub mod search;
pub mod tabs;
pub mod tour;
pub mod ui;
mod window;

pub use window::{Kind, Window, shot, shot_tour};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tab { #[default] General, Island, Look, Pip, Agents, Chat, Extras, Day, Strip, Connectors, Advanced, WhatsNew }

impl Tab {
    pub const ALL: [Tab; 12] = [Tab::General, Tab::Island, Tab::Look, Tab::Pip, Tab::Agents, Tab::Chat, Tab::Extras, Tab::Day, Tab::Strip, Tab::Connectors, Tab::Advanced, Tab::WhatsNew];
    /// its i18n key (`tab.{key}`) and the name `--settings=<tab>` and the island use
    pub fn key(self) -> &'static str {
        match self {
            Tab::General => "general", Tab::Island => "island", Tab::Look => "look", Tab::Pip => "pip", Tab::Agents => "agents",
            Tab::Chat => "chat", Tab::Extras => "extras", Tab::Day => "day", Tab::Strip => "strip", Tab::Connectors => "connectors",
            Tab::Advanced => "advanced", Tab::WhatsNew => "whatsnew",
        }
    }
    /// its picture in the section list
    pub fn icon(self) -> &'static str {
        match self {
            Tab::General => "settings", Tab::Island => "island", Tab::Look => "eye", Tab::Pip => "pip", Tab::Agents => "agents",
            Tab::Chat => "chat", Tab::Extras => "grid", Tab::Day => "cup", Tab::Strip => "gamepad", Tab::Connectors => "plug",
            Tab::Advanced => "run", Tab::WhatsNew => "notes",
        }
    }
    pub fn from_key(k: &str) -> Option<Tab> { Tab::ALL.into_iter().find(|t| t.key() == k) }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Agent { pub id: String, pub name: String, pub connected: bool, pub available: bool }

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Models { pub provider: String, pub loading: bool, pub error: Option<String>, pub list: Vec<(String, String)> }

/// "Find values" for a connector's field: what it found at the address.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pick { pub id: String, pub key: String, pub loading: bool, pub error: Option<String>, pub items: Vec<pebble_connectors::Found> }

/// Pip's progress, for the Pip section.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PipView { pub done: u32, pub wearable: Vec<String>, pub custom: Vec<String> }

/// Everything the window shows.
#[derive(Clone)]
pub struct View {
    pub settings: Settings,
    pub theme: Theme,
    /// (id, name) of every theme: built-in and your own
    pub themes: Vec<(String, String)>,
    pub version: String,
    /// the last change that could not be saved
    pub error: Option<String>,
    pub note: Option<String>,
    pub agents: Vec<Agent>,
    /// (shell id, on)
    pub terminals: Vec<(String, bool)>,
    pub connectors: Vec<pebble_connectors::View>,
    /// connector chips: (id as in `island.chips`, label)
    pub chip_widgets: Vec<(String, String)>,
    /// provider id → a key is saved
    pub chat_keys: Vec<(String, bool)>,
    pub chat_models: Option<Models>,
    /// "missing", "downloading", "ready" or "failed: …"
    pub voice_engine: String,
    pub pick: Option<Pick>,
    /// (display id, label), when there is more than one screen
    pub displays: Vec<(i64, String)>,
    /// shortcut setting names (`toggleShortcut`…) another app holds
    pub shortcuts_taken: Vec<String>,
    pub pip: PipView,
    /// Electron Pebble's data was found on this PC, and whether it was imported already
    pub pebble_found: bool,
    pub imported: bool,
    /// the port the server listens on now (a changed `server.port` waits for a restart)
    pub port_now: i64,
    /// the updater: (state key of `update.*`, version, percent, error)
    pub update: (String, String, u32, String),
    /// Diagnostics: (name, ok or a note, detail), once checked; and whether a check runs
    pub diag: Option<Vec<(String, Option<bool>, String)>>,
    pub diag_running: bool,
    /// the chat apps' browser extension: (its folder, the bridge's port)
    pub chat_ext: (String, u16),
    /// test mode: (id, label) of every scene, and the one playing
    pub scenes: Vec<(String, String)>,
    pub scene: Option<String>,
}

impl Default for View {
    fn default() -> View {
        View {
            settings: Settings::default(), theme: pebble_core::theme::built_in("default").expect("built in"), themes: vec![], version: String::new(),
            error: None, note: None, agents: vec![], terminals: vec![], connectors: vec![], chip_widgets: vec![], chat_keys: vec![], chat_models: None,
            voice_engine: String::new(), pick: None, displays: vec![], shortcuts_taken: vec![], pip: PipView::default(), pebble_found: false,
            imported: false, port_now: 47911, update: ("off".into(), String::new(), 0, String::new()), diag: None, diag_running: false, chat_ext: (String::new(), 47931), scenes: vec![], scene: None,
        }
    }
}

/// What a control asks the app to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// a partial settings.json change (`set("island.style", "notch")`)
    Set(Value),
    /// colours of the custom theme (starts from the theme in use)
    ThemeEdit(Value),
    /// switch an agent's hooks on or off
    Agent(String),
    Terminal(String),
    Connector(String),
    ConnectorSet(String, String, Value),
    ConnectorPick(String, String),
    ConnectorPickClose,
    CopyWebhook(String),
    /// the chat apps' pairing key
    CopyChatKey,
    /// test mode: play this scene, or None for the real sessions
    Scene(Option<String>),
    /// (provider, key; "" removes it)
    ChatKey(String, String),
    ChatModels,
    PrayerFind(String),
    /// a folder or file: "themes", "outfits", "settings", "log", "connectors", "plugins"
    Open(&'static str),
    Welcome,
    /// the welcome tour finished or skipped: it doesn't open again by itself
    WelcomeDone,
    Gallery,
    ClearHistory,
    /// Pebble's hooks out of every agent and shell, and kept off
    RemoveEverywhere,
    Import,
    Restart,
    Quit,
    CheckUpdate,
    InstallUpdate,
    DiagRun,
    DiagCopy,
    /// Report a problem: (kind "crash" | "slow" | "broken" | "other", what happened, add the diagnostics, add the log)
    Report(String, String, bool, bool),
}

/// `set("island.style", "notch")` → `{"island": {"style": "notch"}}`
pub fn set(path: &str, value: Value) -> Act { Act::Set(patch(path, value)) }

pub fn patch(path: &str, value: Value) -> Value { path.rsplit('.').fold(value, |inner, k| json!({ k: inner })) }

pub fn t(key: &str) -> String { pebble_core::i18n::t(key, &[]) }
pub fn tv(key: &str, vars: &[(&str, &str)]) -> String { pebble_core::i18n::t(key, vars) }
/// the words for key, else `or` (a connector's own name)
pub fn t_or(key: &str, or: &str) -> String { pebble_core::i18n::t_or(key).unwrap_or(or).to_string() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_nest_by_path() {
        assert_eq!(set("island.chips.left", json!("time")), Act::Set(json!({ "island": { "chips": { "left": "time" } } })));
        assert_eq!(patch("theme", json!("mist")), json!({ "theme": "mist" }));
        assert_eq!(Tab::from_key("strip"), Some(Tab::Strip));
    }
}
