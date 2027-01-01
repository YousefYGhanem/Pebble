// Settings' search (about 70 settings in 11 sections: people search before they guess a section). It looks through
// the words themselves, as App.svelte does: a key's first part says which section it lives in.
use crate::{Tab, View, t_or, tv};

/// which section a word lives in, by its key's first part
fn home(prefix: &str) -> Option<Tab> {
    Some(match prefix {
        "general" | "notify" | "update" => Tab::General,
        "island" | "size" | "chip" => Tab::Island,
        "look" | "colors" | "motion" | "icon" => Tab::Look,
        "pipLook" | "pip" => Tab::Pip,
        "agents" | "terminals" => Tab::Agents,
        "chat" | "quick" => Tab::Chat,
        "strip" => Tab::Strip,
        "extras" | "guard" => Tab::Extras,
        "well" | "prayer" => Tab::Day,
        "connectors" => Tab::Connectors,
        "advanced" => Tab::Advanced,
        _ => return None,
    })
}

/// words that are states, not settings (shown only sometimes: nothing to go to), or Pebble-only (M6)
const NOT_FOUND: &[&str] = &["colors.custom", "colors.revert", "connectors.on", "connectors.off", "connectors.attention", "connectors.starting",
    "general.taken", "general.reset", "size.reset", "advanced.restartNow", "advanced.historyCleared", "advanced.removeAllConfirm", "advanced.remove", "advanced.scene", "advanced.sceneHint",
    "advanced.sceneOff", "connectors.add", "general.pressKeys", "guard.title", "advanced.removeAllHint", "guard.in", "guard.out", "guard.back", "guard.anyway", "guard.still"];

#[derive(Clone, Debug, PartialEq)]
pub struct Found { pub tab: Tab, pub label: String, pub hint: Option<String> }

pub fn search(q: &str, v: &View) -> Vec<Found> {
    let q = fold(q.trim());
    if q.chars().count() < 2 { return vec![] }
    let pip = v.settings.pip.name.as_str();
    let vars = [("pip", pip), ("name", pip), ("count", ""), ("n", ""), ("min", ""), ("max", ""), ("version", ""), ("port", ""), ("error", ""), ("percent", ""), ("keys", ""), ("item", "")];
    let mut keys: Vec<&str> = pebble_core::i18n::keys().collect();
    keys.sort_unstable(); // the same order every time
    let mut out: Vec<Found> = vec![];
    let mut add = |tab: Tab, label: String, hint: Option<String>| {
        if out.len() < 30 && !out.iter().any(|f| f.tab == tab && f.label == label) { out.push(Found { tab, label, hint }) }
    };
    for key in keys {
        let Some(tab) = key.split('.').next().and_then(home) else { continue };
        if NOT_FOUND.contains(&key) { continue }
        let text = tv(key, &vars);
        if !fold(&text).contains(&q) { continue }
        // a hint finds its setting: the result names the setting, with the hint under it
        match key.strip_suffix("Hint").filter(|b| pebble_core::i18n::t_or(b).is_some()) {
            Some(base) => add(tab, tv(base, &vars), Some(text)),
            None => add(tab, text, None),
        }
    }
    for c in &v.connectors {
        let name = t_or(&format!("c.{}.name", c.id), &c.name);
        let desc = t_or(&format!("c.{}.desc", c.id), &c.description);
        if fold(&format!("{name} {desc}")).contains(&q) { add(Tab::Connectors, name, Some(desc)); }
    }
    out
}

/// Lowered for searching: Turkish İ, I and ı are all found by an i.
fn fold(s: &str) -> String { s.to_lowercase().replace('\u{307}', "").replace('ı', "i") }

#[cfg(test)]
#[test]
fn turkish_letters_are_found_by_an_i() { assert_eq!((fold("İzin"), fold("IŞIK"), fold("ışık")), ("izin".into(), "işik".into(), "işik".into())) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_settings_and_their_hints() {
        let v = View::default();
        let r = search("lyrics", &v);
        assert!(r.iter().any(|f| f.tab == Tab::Extras && f.label == "Song lyrics"), "{r:?}");
        // "LRCLIB" is only in the hint: the result is the setting, with the hint under it
        let r = search("lrclib", &v);
        assert_eq!(r[0].label, "Song lyrics");
        assert!(r[0].hint.is_some());
        assert!(search("x", &v).is_empty());
        assert!(search("zzzzqqq", &v).is_empty());
    }
}
