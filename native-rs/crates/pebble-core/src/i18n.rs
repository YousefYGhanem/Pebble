// The words: i18n/en.json, the same keys as Electron Pebble. English only for now; other languages come after parity.
use std::collections::HashMap;
use std::sync::OnceLock;

fn words() -> &'static HashMap<String, String> {
    static WORDS: OnceLock<HashMap<String, String>> = OnceLock::new();
    WORDS.get_or_init(|| serde_json::from_str(include_str!("../../../../i18n/en.json")).expect("en.json is valid"))
}

/// The words for key with {name} filled in from vars (unknown names stay as they are); the key itself when missing.
pub fn t(key: &str, vars: &[(&str, &str)]) -> String {
    let s = words().get(key).map_or(key, String::as_str);
    if vars.is_empty() || !s.contains('{') { return s.to_string() }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('}').map(|close| (&after[..close], close)) {
            Some((name, close)) if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') => {
                match vars.iter().find(|(k, _)| *k == name) {
                    Some((_, v)) => out.push_str(v),
                    None => { out.push('{'); out.push_str(name); out.push('}') }
                }
                rest = &after[close + 1..];
            }
            _ => { out.push('{'); rest = after; }
        }
    }
    out.push_str(rest);
    out
}

/// The words for key, or None (a connector's own name, for example).
pub fn t_or(key: &str) -> Option<&'static str> { words().get(key).map(String::as_str) }

/// Every key (Settings' search looks through the words).
pub fn keys() -> impl Iterator<Item = &'static str> { words().keys().map(String::as_str) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_in_and_falls_back() {
        assert_eq!(t("tab.general", &[]), "General");
        assert_eq!(t("general.buddyShortcut", &[("pip", "Pip")]), "Show Pip the window under the mouse");
        assert_eq!(t("general.buddyShortcut", &[]), "Show {pip} the window under the mouse");
        assert_eq!(t("no.such.key", &[]), "no.such.key");
        assert_eq!(t("update.downloading", &[("version", "0.1.0"), ("percent", "40")]), "Downloading 0.1.0… 40%");
        assert!(t_or("nope").is_none());
    }
}
