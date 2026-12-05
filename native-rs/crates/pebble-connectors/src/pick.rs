// "Find values" for a connector setting (Watch a value): everything that looks like a value at an address, as a list
// to pick from (app/main/connectors/pick.ts). The pick is saved in the form the watch connector reads: a dotted path
// for JSON, a regular expression with one group for a web page.
use regex::Regex;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Found { pub label: String, pub value: String, pub path: String }

const MAX: usize = 300;

/// The value at a dotted path of a JSON value ("items.0.status").
fn at_path<'a>(json: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.').try_fold(json, |o, k| match o {
        Value::Object(m) => m.get(k),
        Value::Array(a) => a.get(k.parse::<usize>().ok()?),
        _ => None,
    })
}

/// The watch connector's reading: a dotted path into JSON, else a regular expression (its first group, or the match).
pub fn read_value(text: &str, path: &str) -> Option<String> {
    if let Ok(json) = serde_json::from_str::<Value>(text)
        && let Some(v) = at_path(&json, path) {
        return Some(match v { Value::String(s) => s.clone(), v => v.to_string() });
    }
    let re = Regex::new(path).ok()?;
    let c = re.captures(text)?;
    Some(c.get(1).or_else(|| c.get(0))?.as_str().trim().to_string())
}

fn from_json(json: &Value) -> Vec<Found> {
    fn walk(v: &Value, path: &mut Vec<String>, out: &mut Vec<Found>) {
        if out.len() >= MAX { return }
        match v {
            Value::Object(m) => for (k, x) in m { path.push(k.clone()); walk(x, path, out); path.pop(); },
            Value::Array(a) => for (i, x) in a.iter().enumerate() { path.push(i.to_string()); walk(x, path, out); path.pop(); },
            Value::Null => {}
            _ if path.is_empty() => {}
            v => {
                let s = match v { Value::String(s) => s.clone(), v => v.to_string() };
                if s.chars().count() <= 120 { out.push(Found { label: path.join(" › "), value: s, path: path.join(".") }) }
            }
        }
    }
    let mut out = vec![];
    walk(json, &mut vec![], &mut out);
    out
}

const NUMBER: &str = r"(\d[\d.,]*\d|\d)";

static SCRIPT: LazyLock<[Regex; 3]> = LazyLock::new(|| ["script", "style", "noscript"].map(|t| Regex::new(&format!(r"(?is)<{t}\b.*?</{t}>")).unwrap()));
static BREAK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)<(br|/p|/div|/li|/h\d|/tr|/td|/th)[^>]*>").unwrap());
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").unwrap());
static NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[0-9][0-9.,]*[0-9]|[0-9]").unwrap());
static SPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());

/// Numbers on a web page, each with the words just before it ("Price: 1,234.50" → "Price:(…)(\d[\d.,]*\d|\d)").
fn from_page(html: &str) -> Vec<Found> {
    let mut text = html.to_string();
    for re in SCRIPT.iter() { text = re.replace_all(&text, " ").into_owned(); }
    let text = BREAK.replace_all(&text, "\n");
    let text = TAG.replace_all(&text, " ");
    // &amp; last: "&amp;lt;" is the text "&lt;"
    let text = text.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&#39;", "'").replace("&apos;", "'").replace("&quot;", "\"").replace("&amp;", "&");
    let (mut out, mut seen) = (vec![], HashSet::new());
    let mut prev = String::new();
    for raw in text.split('\n') {
        let line = SPACE.replace_all(raw, " ").trim().to_string();
        if line.is_empty() { continue }
        if line.chars().count() <= 160 {
            for m in NUM.find_iter(&line) {
                if out.len() >= MAX { return out }
                // the words before the number; a number alone in its table cell takes the cell before it ("Euro" | "0.86")
                let own = line[..m.start()].trim();
                let before: Vec<&str> = (if own.is_empty() { prev.as_str() } else { own }).split(' ').filter(|w| !w.is_empty()).collect();
                let label = if own.is_empty() { format!("{prev} {line}") } else { line.clone() };
                // the longest run of words before the number that still finds this value in the page itself
                for words in (1..=before.len().min(4)).rev() {
                    let path = format!(r"{}(?:\s|&nbsp;|<[^>]*>)*{NUMBER}", regex::escape(&before[before.len() - words..].join(" ")));
                    let key = format!("{label}{}", m.as_str());
                    if seen.contains(&path) || seen.contains(&key) || read_value(html, &path).as_deref() != Some(m.as_str()) { continue }
                    seen.insert(path.clone());
                    seen.insert(key);
                    out.push(Found { label, value: m.as_str().into(), path });
                    break;
                }
            }
        }
        let n = line.chars().count();
        prev = line.chars().skip(n.saturating_sub(80)).collect();
    }
    out
}

/// The values found in a response: its JSON leaves, or the numbers on its page.
pub fn find_values(text: &str) -> Vec<Found> {
    match serde_json::from_str::<Value>(text) { Ok(json) => from_json(&json), Err(_) => from_page(text) }
}

pub fn find_values_at(url: &str, fetch: &crate::api::Fetch) -> Result<Vec<Found>, String> {
    let lower = url.trim().to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) { return Err("enter the address first (starting with https://)".into()) }
    let r = fetch(url.trim(), &[("User-Agent", "Pebble (watch a value)")])?;
    if !(200..300).contains(&r.status) { return Err(format!("{}", r.status)) }
    let text: String = r.text.chars().take(3_000_000).collect();
    let found = find_values(&text);
    if found.is_empty() { return Err("no values found there (a page that builds itself with scripts shows nothing until it runs)".into()) }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectors::watch::pick;

    #[test]
    fn json_every_value_with_its_path_read_back_the_same() {
        let api = r#"{"data":{"amount":"67012.5","currency":"USD"},"items":[{"status":"open"}],"ok":true}"#;
        let found = find_values(api);
        let got: Vec<(&str, &str)> = found.iter().map(|f| (f.path.as_str(), f.value.as_str())).collect();
        assert_eq!(got, [("data.amount", "67012.5"), ("data.currency", "USD"), ("items.0.status", "open"), ("ok", "true")]);
        for f in &found { assert_eq!(pick(api, &f.path).as_deref(), Some(f.value.as_str())) }
    }

    #[test]
    fn a_web_page_each_number_with_the_words_before_it() {
        let html = r#"<html><script>var x = 99</script><body><h1>Shop</h1><div class="p">Price: <span>1,299.00</span> EUR</div><p>In stock: 14 left</p><p>Price: 5</p></body></html>"#;
        let found = find_values(html);
        let got: Vec<(&str, &str)> = found.iter().map(|f| (f.label.as_str(), f.value.as_str())).collect();
        assert_eq!(got, [("Price: 1,299.00 EUR", "1,299.00"), ("In stock: 14 left", "14")]);
        for f in &found {
            assert_eq!(pick(html, &f.path).as_deref(), Some(f.value.as_str()));
            assert_eq!(read_value(html, &f.path).as_deref(), Some(f.value.as_str()));
        }
        assert!(!found.iter().any(|f| f.value == "99"), "script text is not part of the page");
    }

    #[test]
    fn a_number_alone_in_its_cell_takes_the_cell_before() {
        let found = find_values("<table><tr><td>Euro</td><td>0.86</td></tr></table>");
        assert_eq!(found.iter().map(|f| (f.label.as_str(), f.value.as_str())).collect::<Vec<_>>(), [("Euro 0.86", "0.86")]);
    }

    #[test]
    fn find_values_at_needs_an_address() {
        let (f, _) = crate::api::test::fake(vec![("https://x.io/", 200, "{\"a\":1}")]);
        assert!(find_values_at("x.io", &f).unwrap_err().contains("enter the address"));
        assert_eq!(find_values_at("https://x.io/", &f).unwrap()[0].path, "a");
    }

    #[test]
    #[ignore = "network"]
    fn find_values_live() {
        let f: crate::api::Fetch = std::sync::Arc::new(crate::api::http);
        assert!(!find_values_at("https://api.github.com/", &f).unwrap().is_empty());
    }
}
