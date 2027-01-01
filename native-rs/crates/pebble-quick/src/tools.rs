//! Clipboard tools (json, base64…), hashes, uuid, timers and "ask Pip": a tool's name works on what you copied.
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use pebble_core::i18n::t_in;
use sha2::Digest;

use crate::{Algo, Answer, Ctx, How, Kind, hms, parts, re};

fn words(t: &str) -> Vec<String> {
    let spaced = re!(r"([a-z0-9])([A-Z])").replace_all(t, "${1} ${2}");
    re!(r"[^\p{L}\p{N}]+").split(&spaced).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// JSON.stringify(JSON.parse(t)): checked by serde_json, then re-spaced as written (key order and number text kept).
/// Shortcut: numbers like 1.0 or 1e2 and \u escapes stay as typed; upgrade if a tool needs them normalised.
fn json(t: &str, pretty: bool) -> Result<String, ()> {
    serde_json::from_str::<serde_json::Value>(t).map_err(|_| ())?;
    // true while inside a string; the escape flag skips an escaped quote
    let in_str = |ch: char, (quoted, esc): &mut (bool, bool)| -> bool {
        if !*quoted { *quoted = ch == '"'; return false }
        if *esc { *esc = false } else if ch == '\\' { *esc = true } else if ch == '"' { *quoted = false }
        true
    };
    let (mut st, mut min) = ((false, false), String::new());
    for ch in t.chars() {
        let inside = in_str(ch, &mut st);
        if inside || !ch.is_whitespace() { min.push(ch) }
    }
    if !pretty { return Ok(min) }
    let (mut st, mut out, mut depth) = ((false, false), String::new(), 0_usize);
    let chars: Vec<char> = min.chars().collect();
    let nl = |out: &mut String, depth: usize| { out.push('\n'); out.push_str(&"  ".repeat(depth)) };
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        i += 1;
        let inside = in_str(ch, &mut st);
        out.push(ch);
        if inside || ch == '"' { continue }
        match ch {
            '{' | '[' if matches!(chars.get(i), Some('}' | ']')) => { out.push(chars[i]); i += 1 } // empty: {} and []
            '{' | '[' => { depth += 1; nl(&mut out, depth) }
            '}' | ']' => { out.pop(); depth -= 1; nl(&mut out, depth); out.push(ch) }
            ',' => nl(&mut out, depth),
            ':' => out.push(' '),
            _ => {}
        }
    }
    Ok(out)
}

fn title(t: &str) -> String {
    re!(r#"(^|[\s(\-"'])(\p{L})"#).replace_all(&t.to_lowercase(), |c: &regex::Captures| format!("{}{}", &c[1], c[2].to_uppercase())).into_owned()
}

fn camel(t: &str) -> String {
    words(t).iter().enumerate().map(|(i, w)| {
        if i == 0 { return w.to_lowercase() }
        let mut cs = w.chars();
        cs.next().map(|f| f.to_uppercase().chain(cs.as_str().to_lowercase().chars()).collect()).unwrap_or_default()
    }).collect()
}

fn unb64(t: &str) -> Result<String, ()> {
    let clean: String = t.chars().filter(|c| !c.is_whitespace() && *c != '=').collect();
    String::from_utf8(STANDARD_NO_PAD.decode(clean).map_err(|_| ())?).map_err(|_| ())
}

/// encodeURIComponent
fn url(t: &str) -> String {
    t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// decodeURIComponent
fn unurl(t: &str) -> Result<String, ()> {
    let (b, mut out, mut i) = (t.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'%' {
            out.push(t.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()).ok_or(())?);
            i += 3;
        } else { out.push(b[i]); i += 1 }
    }
    String::from_utf8(out).map_err(|_| ())
}

fn count(t: &str, l: &str) -> String {
    [(words(t).len(), "word"), (t.chars().count(), "char"), (t.split('\n').count(), "line")]
        .map(|(n, w)| t_in(l, &format!("x.quick.{w}{}", if n == 1 { "1" } else { "s" }), &[("n", &n.to_string())])).join(" · ")
}

fn run(name: &str, t: &str, l: &str) -> Option<Result<String, ()>> {
    Some(match name {
        "json" => json(t, true),
        "minify" => json(t, false),
        "upper" => Ok(t.to_uppercase()),
        "lower" => Ok(t.to_lowercase()),
        "title" => Ok(title(t)),
        "camel" => Ok(camel(t)),
        "snake" => Ok(words(t).join("_").to_lowercase()),
        "kebab" => Ok(words(t).join("-").to_lowercase()),
        "base64" => Ok(STANDARD.encode(t)),
        "unbase64" => unb64(t),
        "url" => Ok(url(t)),
        "unurl" => unurl(t),
        "trim" => Ok(t.split('\n').map(str::trim).collect::<Vec<_>>().join("\n").trim().into()),
        "count" => Ok(count(t, l)),
        _ => return None,
    })
}

/// A clipboard tool's hash, as hex.
pub fn digest(algo: Algo, text: &str) -> String {
    let bytes = match algo {
        Algo::Sha1 => sha1::Sha1::digest(text).to_vec(),
        Algo::Sha256 => sha2::Sha256::digest(text).to_vec(),
        Algo::Sha512 => sha2::Sha512::digest(text).to_vec(),
    };
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn preview(t: &str) -> String {
    let one = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > 40 { format!("{}…", one.chars().take(39).collect::<String>()) } else { one }
}

fn tool_text(text: String, sub: String) -> Option<Answer> { Some(Answer::Text { kind: Kind::Tool, text, sub }) }

pub(crate) fn tool(s: &str, c: &Ctx) -> Option<Answer> {
    let name = s.to_lowercase();
    if name == "uuid" { return tool_text(uuid::Uuid::new_v4().to_string(), "uuid".into()) }
    if name == "now" || name == "timestamp" {
        if !c.locale.starts_with("en") { return tool_text((c.now / 1000).to_string(), crate::stamp_text(c.now, c)) }
        let (y, mo, d, h, mi, sec) = parts(c.now, (c.zone_offset)("", c.now).unwrap_or(0));
        return tool_text((c.now / 1000).to_string(), format!("{mo}/{d}/{y}, {}", hms(h, mi, sec, &c.locale)));
    }
    if ["pick", "color", "colour", "لون"].contains(&name.as_str()) { return Some(Answer::Pick) }
    if let Some(m) = re!(r"(?is)^(?:ask|اسأل)\s+(.+)$").captures(s) { return Some(Answer::Ai { how: How::Ask, text: m[1].trim().into() }) }
    let work = match name.as_str() {
        "explain" | "اشرح" => Some(How::Explain),
        "summarize" | "summarise" | "summary" | "لخص" | "لخّص" => Some(How::Summarize),
        _ => None,
    };
    if let (Some(how), true) = (work, c.copy_to_ai) {
        return Some(if c.clip.as_deref().is_some_and(|t| !t.is_empty()) { Answer::Ai { how, text: String::new() } } else { Answer::Clip });
    }
    if name == "timer" || name == "timers" || name == "مؤقت" { return Some(Answer::Timers) }
    if let Some(m) = re!(r"(?i)^(?:timer|مؤقت)\s+([0-9]+(?:\.[0-9]+)?)\s*(s|sec|secs|seconds?|m|min|mins|minutes?|h|hr|hrs|hours?)?(?-u:\b)\s*(.*)$").captures(s) {
        let mult = match m.get(2).map_or('m', |u| u.as_str().to_lowercase().chars().next().unwrap_or('m')) { 's' => 1.0, 'h' => 3600.0, _ => 60.0 };
        let seconds = (m[1].parse::<f64>().ok()? * mult + 0.5).floor();
        if (1.0..=7.0 * 86400.0).contains(&seconds) { return Some(Answer::Timer { seconds: seconds as u64, name: m[3].trim().chars().take(60).collect() }) }
    }
    let hash = match name.as_str() { "sha1" => Some(Algo::Sha1), "sha256" => Some(Algo::Sha256), "sha512" => Some(Algo::Sha512), _ => None };
    if (hash.is_none() && run(&name, "", "en").is_none()) || !c.tools { return None }
    let Some(clip) = c.clip.as_deref().filter(|t| !t.is_empty()) else { return Some(Answer::Clip) };
    if let Some(algo) = hash { return Some(Answer::Hash { algo, text: clip.into() }) }
    match run(&name, clip, &c.locale)? {
        Ok(text) => tool_text(text, format!("{name} · {}", preview(clip))),
        Err(()) => tool_text(String::new(), format!("{name}: {}", t_in(&c.locale, if name == "json" || name == "minify" { "x.quick.notJson" } else { "x.quick.notForm" }, &[]))),
    }
}
