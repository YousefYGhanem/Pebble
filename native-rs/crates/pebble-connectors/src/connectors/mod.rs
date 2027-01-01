// The built-in connectors (plugins/*/plugin.json + index.js), each a module with its manifest and its logic.
pub(crate) mod apps;
pub(crate) mod calendar;
pub(crate) mod countdowns;
pub(crate) mod deepseek;
pub(crate) mod github;
pub(crate) mod localhost;
pub(crate) mod rss;
pub(crate) mod scores;
pub(crate) mod watch;
pub(crate) mod weather;
pub(crate) mod webhook;

pub(crate) use crate::api::{Connector, Cx, lines, widget};
pub(crate) use crate::{Button, FieldKind, Kind, Row, Tone, Widget};
pub(crate) use serde_json::{Value, json};
pub(crate) use pebble_core::t;
pub(crate) use std::time::Duration;

/// A count in words: its own line for one ("1 review"), {n} for the rest.
pub(crate) fn count_of(one: &str, many: &str, n: usize) -> String { if n == 1 { t(one, &[]) } else { t(many, &[("n", &n.to_string())]) } }

pub(crate) struct FieldDef {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    pub required: bool,
    pub default: Value,
    /// chosen from the values found at the address in this other setting ("Find values")
    pub pick: Option<&'static str>,
}

pub(crate) fn field(key: &'static str, label: &'static str, kind: FieldKind, required: bool, default: Value) -> FieldDef {
    FieldDef { key, label, kind, required, default, pick: None }
}

pub(crate) struct Def {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub icon: &'static str,
    /// setting keys that are secrets: kept DPAPI-encrypted, never in connectors.json
    pub secrets: &'static [&'static str],
    pub fields: fn() -> Vec<FieldDef>,
    pub make: fn() -> Box<dyn Connector>,
}

impl Def {
    pub fn fields(&self) -> Vec<FieldDef> { (self.fields)() }
}

/// In Electron's order (its plugins folder, alphabetical).
pub(crate) fn all() -> Vec<Def> {
    vec![apps::DEF, calendar::DEF, countdowns::DEF, deepseek::DEF, github::DEF, localhost::DEF, rss::DEF, scores::DEF, watch::DEF, weather::DEF, webhook::DEF]
}
