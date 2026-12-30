// The words: i18n/*.json, the same keys as Electron Pebble. One language is spoken at a time (Settings → General); a word
// it lacks falls back to English.
use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

type Words = HashMap<String, String>;

/// Every language: its id, its own name for itself, and its words.
const ALL: [(&str, &str, &str); 9] = [
    ("en", "English", include_str!("../../../../i18n/en.json")),
    ("ar", "العربية", include_str!("../../../../i18n/ar.json")),
    ("es", "Español", include_str!("../../../../i18n/es.json")),
    ("fr", "Français", include_str!("../../../../i18n/fr.json")),
    ("de", "Deutsch", include_str!("../../../../i18n/de.json")),
    ("pt-BR", "Português (Brasil)", include_str!("../../../../i18n/pt-BR.json")),
    ("tr", "Türkçe", include_str!("../../../../i18n/tr.json")),
    ("ru", "Русский", include_str!("../../../../i18n/ru.json")),
    ("zh-CN", "简体中文", include_str!("../../../../i18n/zh-CN.json")),
];
const EN: usize = 0;

/// The one spoken now.
static NOW: AtomicUsize = AtomicUsize::new(EN);

/// A language's words, read the first time they are needed.
fn words(i: usize) -> &'static Words {
    static WORDS: [OnceLock<Words>; ALL.len()] = [const { OnceLock::new() }; ALL.len()];
    WORDS[i].get_or_init(|| serde_json::from_str(ALL[i].2).expect("the language files are valid"))
}

fn index(id: &str) -> usize { ALL.iter().position(|l| l.0 == id).unwrap_or(EN) }

/// Every language Pebble speaks: (id, its own name).
pub fn languages() -> impl Iterator<Item = (&'static str, &'static str)> { ALL.iter().map(|l| (l.0, l.1)) }
/// Speak this language from now on (one Pebble doesn't know: English).
pub fn set_language(id: &str) { NOW.store(index(id), Relaxed); }
/// The language spoken now ("en", "pt-BR").
pub fn language() -> &'static str { ALL[NOW.load(Relaxed)].0 }
/// It is written from right to left.
pub fn rtl() -> bool { language() == "ar" }

/// The first of Windows' languages Pebble speaks: exact, else the same language from elsewhere (pt-PT → pt-BR, zh-TW → zh-CN).
pub fn language_for(preferred: &[String]) -> &'static str {
    let base = |id: &str| id.split('-').next().unwrap_or_default().to_ascii_lowercase();
    preferred.iter().find_map(|p| ALL.iter().find(|l| l.0.eq_ignore_ascii_case(p)).or_else(|| ALL.iter().find(|l| base(l.0) == base(p)))).map_or("en", |l| l.0)
}

/// Windows' own languages, the first one first ("en-US", "ar-EG").
pub fn windows_languages() -> Vec<String> {
    use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut n, mut len) = (0, 0);
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, None, &mut len).is_err() { return vec![] }
        let mut buf = vec![0u16; len as usize];
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, Some(windows::core::PWSTR(buf.as_mut_ptr())), &mut len).is_err() { return vec![] }
        buf.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// A key's words in language i, else in English.
fn word(i: usize, key: &str) -> Option<&'static str> { words(i).get(key).or_else(|| words(EN).get(key)).map(String::as_str) }

static PIP: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());

/// Pip's name, as you set it: the words' {pip} where the caller gives none ("Pip", "Pip's chat").
pub fn set_pip_name(name: &str) { *PIP.write().unwrap_or_else(|e| e.into_inner()) = name.to_string(); }

/// The words for key with {name} filled in from vars (unknown names stay as they are); the key itself when missing.
pub fn t(key: &str, vars: &[(&str, &str)]) -> String { say(NOW.load(Relaxed), key, vars) }

/// The same in a given language.
pub fn t_in(language: &str, key: &str, vars: &[(&str, &str)]) -> String { say(index(language), key, vars) }

fn say(i: usize, key: &str, vars: &[(&str, &str)]) -> String {
    let s = word(i, key).unwrap_or(key);
    if s.contains("{pip}") && !vars.iter().any(|(k, _)| *k == "pip") {
        let pip = PIP.read().unwrap_or_else(|e| e.into_inner()).clone();
        let pip = if pip.is_empty() { "Pip".to_string() } else { pip };
        return t_with(s, &[vars, &[("pip", pip.as_str())]].concat());
    }
    t_with(s, vars)
}

fn t_with(s: &str, vars: &[(&str, &str)]) -> String {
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
pub fn t_or(key: &str) -> Option<&'static str> { word(NOW.load(Relaxed), key) }

/// Every key (Settings' search looks through the words).
pub fn keys() -> impl Iterator<Item = &'static str> { words(EN).keys().map(String::as_str) }

/// What every language calls the keys under a prefix ("lang."): (key, words). The files are read and dropped again, so
/// eight languages nobody speaks here don't stay in memory.
pub fn in_every_language(prefix: &str) -> Vec<(String, String)> {
    ALL.iter().flat_map(|l| serde_json::from_str::<Words>(l.2).unwrap_or_default().into_iter().filter(|(k, _)| k.starts_with(prefix))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_in_and_falls_back() {
        assert_eq!(t("tab.general", &[]), "General");
        assert_eq!(t("general.buddyShortcut", &[("pip", "Pip")]), "Show Pip the window under the mouse");
        assert_eq!(t("general.buddyShortcut", &[]), "Show Pip the window under the mouse");
        set_pip_name("Bolt");
        assert_eq!(t("tab.chat", &[]), "Bolt's chat");
        assert_eq!(t("tab.chat", &[("pip", "Pip")]), "Pip's chat");
        set_pip_name("");
        assert_eq!(t("no.such.key", &[]), "no.such.key");
        assert_eq!(t("update.downloading", &[("version", "0.1.0"), ("percent", "40")]), "Downloading 0.1.0… 40%");
        assert!(t_or("nope").is_none());
    }
    #[test]
    fn every_language_has_every_word_and_its_holes() {
        let holes = |s: &str| {
            let mut v: Vec<String> = s.split('{').skip(1).filter_map(|r| r.split_once('}')).map(|r| r.0.to_string()).collect();
            v.sort();
            v.dedup();
            v
        };
        for (i, (id, name, _)) in ALL.iter().enumerate() {
            assert_eq!(words(i).get("language.name").map(String::as_str), Some(*name));
            for (key, en) in words(EN) {
                let there = words(i).get(key).unwrap_or_else(|| panic!("{id} lacks {key}"));
                assert!(!there.trim().is_empty(), "{id} {key}");
                assert!(holes(there).iter().all(|h| holes(en).contains(h)), "{id} {key}: {there}");
            }
        }
        assert_eq!(t_in("de", "language.name", &[]), "Deutsch");
        assert_eq!(t_in("nl", "language.name", &[]), "English");
    }

    #[test]
    fn a_new_install_takes_windows_language_when_pebble_speaks_it() {
        let of = |l: &[&str]| language_for(&l.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!([of(&["de-AT", "en-US"]), of(&["pt-PT"]), of(&["nl-NL", "fr-FR"]), of(&["nl-NL"])], ["de", "pt-BR", "fr", "en"]);
        assert!(!windows_languages().is_empty());
    }
}
