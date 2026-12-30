//! Pebble Native's instant answers (app/shared/quick.ts): what the quick bar shows as you type, worked out purely
//! so it is tested. [`answer`] says what to do; the caller does the effects (fetch rates, read the clipboard, start a timer…).
//! Numbers and dates are written as the language writes them, 12-hour clocks only in English.
mod color;
mod convert;
mod natural;
mod rates;
pub mod speech;
mod tools;
pub mod zones;

use std::collections::HashMap;

pub use convert::evaluate;
pub use rates::{fetch_rates, parse_rates};
pub use tools::digest;

/// A regex compiled once, at its first use.
macro_rules! re {
    ($p:expr) => {{
        static R: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new($p).expect("regex"));
        &*R
    }};
}
pub(crate) use re;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Calc, Unit, Currency, Time, Tool }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algo { Sha1, Sha256, Sha512 }

impl Algo {
    /// "SHA-256", as shown under the answer.
    pub fn name(self) -> &'static str { match self { Algo::Sha1 => "SHA-1", Algo::Sha256 => "SHA-256", Algo::Sha512 => "SHA-512" } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How { Ask, Explain, Summarize }

#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    /// A result row: Enter copies `text`.
    Text { kind: Kind, text: String, sub: String },
    /// A colour in the other two forms; `color` is the hex to paint.
    Color { text: String, sub: String, color: String },
    /// Ask the chat provider to translate `text` into the language code `to`.
    Translate { text: String, to: String },
    /// A currency question and no rates yet: fetch them (see [`fetch_rates`]) and ask again.
    Rates,
    /// The hash of `text` (the copied text), worked out with [`digest`].
    Hash { algo: Algo, text: String },
    /// The colour under the mouse: the caller reads it.
    Pick,
    /// A clipboard tool with nothing copied yet ("Copy some text first").
    Clip,
    /// Send to Pip's chat provider on Enter. Explain and summarize send what was copied (`text` empty); ask sends `text`.
    Ai { how: How, text: String },
    /// Started on Enter: 1 s to 7 days.
    Timer { seconds: u64, name: String },
    /// The running timers, to stop.
    Timers,
}

pub struct Ctx {
    /// units per 1 EUR (ECB rates), once fetched
    pub rates: Option<HashMap<String, f64>>,
    /// ms since 1970
    pub now: i64,
    /// the app's language: "en", "ar"…
    pub locale: String,
    /// the text on the clipboard (clipboard tools work on it)
    pub clip: Option<String>,
    /// Settings → Pip: the language translations go into ("auto" or None: the app's; in English and Arabic, those two into each other)
    pub translate_to: Option<String>,
    /// Settings → Pip: the clipboard tools (json, base64…)
    pub tools: bool,
    /// Settings → Pip: explain/summarize (they send what you copied)
    pub copy_to_ai: bool,
    /// Minutes a Windows time zone id is ahead of UTC at a moment (ms); "" is this PC's zone. Tests pass their own.
    pub zone_offset: fn(&str, i64) -> Option<i64>,
}

impl Ctx {
    pub fn new(locale: &str, now: i64) -> Ctx {
        Ctx { rates: None, now, locale: locale.into(), clip: None, translate_to: None, tools: true, copy_to_ai: true, zone_offset: zones::windows_offset }
    }
}

pub fn answer(q: &str, c: &Ctx) -> Option<Answer> {
    let s = natural::natural(&natural::points(q.trim(), &c.locale));
    if s.is_empty() { return None }
    tools::tool(&s, c)
        .or_else(|| color::color(&s))
        .or_else(|| translate(&s, c))
        .or_else(|| zones::answer(&s, c))
        .or_else(|| convert::currency(&s, c))
        .or_else(|| convert::units(&s, c))
        .or_else(|| stamp(&s, c))
        .or_else(|| convert::calc(&s, c))
}

/// language code → name, for "Translating into French"
pub const LANG_NAMES: [(&str, &str); 18] = [("en", "English"), ("ar", "Arabic"), ("fr", "French"), ("es", "Spanish"), ("de", "German"),
    ("it", "Italian"), ("pt", "Portuguese"), ("tr", "Turkish"), ("ru", "Russian"), ("zh", "Chinese"), ("ja", "Japanese"), ("ko", "Korean"),
    ("hi", "Hindi"), ("ur", "Urdu"), ("fa", "Persian"), ("he", "Hebrew"), ("nl", "Dutch"), ("id", "Indonesian")];

fn translate(s: &str, c: &Ctx) -> Option<Answer> {
    let m = re!(r"(?is)^(?:tr|translate|ترجم)\s+(.+)$").captures(s)?;
    let mut text = m[1].trim().to_string();
    let mut to = String::new();
    if let Some(l) = re!(r"(?is)^([a-z]{2})\s+(.+)$").captures(&text) {
        let code = l[1].to_lowercase();
        if LANG_NAMES.iter().any(|(k, _)| *k == code) { to = code; text = l[2].trim().to_string() }
    }
    if to.is_empty() {
        // the app's language (the AI turns what is that already into English); in English and Arabic: Arabic becomes
        // English, anything else becomes the app's language, or Arabic when that is English already
        to = match c.translate_to.as_deref() {
            Some(t) if t != "auto" && !t.is_empty() => t.into(),
            _ if !c.locale.starts_with("en") && !c.locale.starts_with("ar") => c.locale.get(..2).unwrap_or("en").into(),
            _ if text.chars().any(|ch| ('\u{600}'..='\u{6ff}').contains(&ch)) => "en".into(),
            _ if c.locale.starts_with("ar") || text.is_ascii() => "ar".into(),
            _ => "en".into(),
        };
    }
    (!text.is_empty()).then_some(Answer::Translate { text, to })
}

/// A number as the language writes it: 1,234.5, 1.234,5 or 1 234,5 (at most `digits` decimals, 6 from 1 up), no trailing zeros.
pub(crate) fn fmt(n: f64, digits: usize, locale: &str) -> String {
    let (group, point) = match locale.get(..2).unwrap_or("en") { "es" | "de" | "pt" | "tr" => ('.', ','), "fr" => ('\u{202f}', ','), "ru" => ('\u{a0}', ','), _ => (',', '.') };
    let d = if n.abs() >= 1.0 { digits.min(6) } else { digits };
    let s = format!("{:.*}", d, n.abs());
    let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
    let frac = frac.trim_end_matches('0');
    let mut out = String::from(if n < 0.0 { "-" } else { "" });
    for (i, ch) in int.chars().enumerate() {
        // Spanish leaves four figures together: 1234, 12.345
        if i > 0 && (int.len() - i) % 3 == 0 && !(int.len() == 4 && locale.starts_with("es")) { out.push(group) }
        out.push(ch);
    }
    if !frac.is_empty() { out.push(point); out.push_str(frac) }
    out
}

/// (y, m, d, h, min, s) of a moment shifted into a zone.
pub(crate) fn parts(ms: i64, offset_min: i64) -> (i64, u32, u32, i64, i64, i64) {
    let local = ms + offset_min * 60_000;
    let (y, mo, d) = pebble_core::time::civil(local.div_euclid(86_400_000));
    let secs = local.rem_euclid(86_400_000) / 1000;
    (y, mo, d, secs / 3600, secs / 60 % 60, secs % 60)
}

/// "07:00 PM" (English) or "19:00".
pub(crate) fn hm(h: i64, m: i64, locale: &str) -> String {
    if locale.starts_with("en") { format!("{:02}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" }) } else { format!("{h:02}:{m:02}") }
}

/// "7:05:09 PM" (English) or "19:05:09"
pub(crate) fn hms(h: i64, m: i64, s: i64, locale: &str) -> String {
    if locale.starts_with("en") { format!("{}:{m:02}:{s:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" }) } else { format!("{h:02}:{m:02}:{s:02}") }
}

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// "Nov 17, 2024, 12:00:00 AM", or "17 nov. 2024, 00:00:00" in the other languages (this PC's zone)
pub(crate) fn stamp_text(ms: i64, c: &Ctx) -> String {
    let (y, mo, d, h, mi, s) = parts(ms, (c.zone_offset)("", ms).unwrap_or(0));
    if !c.locale.starts_with("en") {
        let date = pebble_core::time::date(ms, match c.locale.as_str() { "zh-CN" => "yyyy年M月d日", "de" => "d. MMM yyyy", _ => "d MMM yyyy" });
        return format!("{date}{} {}", if c.locale.starts_with("ar") { '،' } else { ',' }, hms(h, mi, s, &c.locale))
    }
    format!("{} {d}, {y}, {}", MONTHS[mo as usize - 1], hms(h, mi, s, &c.locale))
}

/// A 10- or 13-digit number: a Unix time, as a date.
fn stamp(s: &str, c: &Ctx) -> Option<Answer> {
    if !re!(r"^[0-9]{10}([0-9]{3})?$").is_match(s) { return None }
    let n: i64 = s.parse().ok()?;
    let ms = if s.len() == 13 { n } else { n * 1000 };
    Some(Answer::Text { kind: Kind::Tool, text: stamp_text(ms, c), sub: pebble_core::time::iso(ms) })
}

#[cfg(test)]
mod languages {
    use super::*;
    use pebble_core::i18n::{languages, t_in};

    #[test]
    fn the_examples_on_pips_page_are_answered_in_every_language() {
        for (id, _) in languages() {
            let mut c = Ctx::new(id, 0);
            c.rates = Some([("USD".to_string(), 1.1), ("EUR".to_string(), 1.0)].into());
            let ask = |ex: &str| answer(&t_in(id, &format!("i.chat.ex.{ex}"), &[]), &c);
            assert!(matches!(ask("calc"), Some(Answer::Text { kind: Kind::Calc, text, .. }) if text == "12"), "{id}: {:?}", ask("calc"));
            assert!(matches!(ask("money"), Some(Answer::Text { kind: Kind::Currency, text, .. }) if text.ends_with("EUR")), "{id}: {:?}", ask("money"));
            assert!(matches!(ask("time"), Some(Answer::Text { kind: Kind::Time, sub, .. }) if sub == "Tokyo"), "{id}: {:?}", ask("time"));
            assert!(matches!(ask("translate"), Some(Answer::Translate { to, .. }) if to == if id == "fr" { "es" } else { "fr" }), "{id}: {:?}", ask("translate"));
            assert!(matches!(ask("timer"), Some(Answer::Timer { seconds: 600, .. })), "{id}: {:?}", ask("timer"));
        }
        let text = |q: &str, l: &str| match answer(q, &Ctx::new(l, 0)) { Some(Answer::Text { text, .. }) => text, a => format!("{a:?}") };
        assert_eq!(text("1.234,5 + 1", "de"), "1.235,5");
        assert_eq!(text("1.234 + 1", "es"), "1235");
        assert_eq!(text("1234.5 * 10", "fr"), "12\u{202f}345");
        assert_eq!(answer("merhaba İngilizceye çevir", &Ctx::new("tr", 0)), Some(Answer::Translate { text: "merhaba".into(), to: "en".into() }));
        assert_eq!(answer("tr hello", &Ctx::new("de", 0)), Some(Answer::Translate { text: "hello".into(), to: "de".into() }));
    }
}
