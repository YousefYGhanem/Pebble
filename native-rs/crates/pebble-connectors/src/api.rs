// What a connector can do (app/main/connectors/runner.ts's `pebble` API): read its settings and secrets, fetch,
// show and remove widgets, notify, keep a small store, and ask to run again sooner. A run only collects what it wants
// shown (`out`); the host applies it, so a connector can be tested without a host or the network.
use crate::{Context, Item, Kind, Net, Notice, Row, Tone, Widget};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub struct Resp { pub status: u16, pub text: String }

/// GET url with headers. The app's is ureq; tests pass a fake.
pub type Fetch = Arc<dyn Fn(&str, &[(&str, &str)]) -> Result<Resp, String> + Send + Sync>;
/// Changes something: (POST or PUT, url, headers, a JSON body).
pub type Change = Arc<dyn Fn(&str, &str, &[(&str, &str)], &str) -> Result<Resp, String> + Send + Sync>;
/// Ends the server that listens on a port of this PC.
pub type StopPort = Arc<dyn Fn(u16) -> Result<(), String> + Send + Sync>;
/// Open windows as (program, title), topmost first.
pub type Windows = Arc<dyn Fn() -> Vec<(String, String)> + Send + Sync>;

pub(crate) trait Connector: Send {
    /// How often it runs (None: only when something arrives, the webhook inbox).
    fn every(&self, cx: &Cx) -> Option<Duration>;
    fn run(&mut self, cx: &mut Cx) -> Result<(), String>;
    fn webhook(&mut self, _cx: &mut Cx, _body: &Value) {}
    /// A row's button was pressed. Then it runs again, so the card is right.
    fn act(&mut self, _cx: &mut Cx, _row: &str, _button: &str) -> Result<(), String> { Err("this one has no buttons".into()) }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Out { Show(Widget), Remove(String), Notify(Notice) }

pub(crate) struct Cx {
    pub id: &'static str,
    pub name: &'static str,
    pub settings: Map<String, Value>,
    pub secrets: BTreeMap<String, String>,
    pub store: Map<String, Value>,
    pub store_dirty: bool,
    pub context: Context,
    pub now: i64,
    pub net: Net,
    pub windows: Windows,
    pub out: Vec<Out>,
    /// run again in this many ms (sooner than the schedule)
    pub wake: Option<i64>,
}

const MAX_BODY: u64 = 5 * 1024 * 1024;

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        ureq::Agent::config_builder()
            .user_agent("PebbleNative")
            .timeout_global(Some(Duration::from_secs(15)))
            .http_status_as_error(false)
            .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
            .build().into()
    })
}

/// The real fetch. ureq does not carry Authorization to another host on a redirect.
pub fn http(url: &str, headers: &[(&str, &str)]) -> Result<Resp, String> {
    let mut req = agent().get(url);
    for (k, v) in headers { req = req.header(*k, *v); }
    answer(req.call())
}

/// The real change (POST or PUT).
pub fn send(method: &str, url: &str, headers: &[(&str, &str)], body: &str) -> Result<Resp, String> {
    let mut req = if method == "PUT" { agent().put(url) } else { agent().post(url) }.header("Content-Type", "application/json");
    for (k, v) in headers { req = req.header(*k, *v); }
    answer(req.send(body))
}

fn answer(res: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Resp, String> {
    let mut res = res.map_err(|e| e.to_string())?;
    let status = res.status().as_u16();
    let text = res.body_mut().with_config().limit(MAX_BODY).read_to_string().map_err(|e| e.to_string())?;
    Ok(Resp { status, text })
}

pub fn real_windows() -> Vec<(String, String)> {
    pebble_win::window::list().into_iter().map(|w| (w.process, w.title)).collect()
}

/// A setting value as text: strings as they are, numbers and booleans written out, anything else "".
pub(crate) fn text_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

/// JS Number(x) of a JSON value: numbers, numeric strings ("" is 0), else NaN.
pub(crate) fn number(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) if s.trim().is_empty() => 0.0,
        Value::String(s) => s.trim().parse().unwrap_or(f64::NAN),
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Null => 0.0,
        _ => f64::NAN,
    }
}

/// JS Math.round (halves go up, also below zero).
pub(crate) fn js_round(x: f64) -> i64 { (x + 0.5).floor() as i64 }

/// The first n characters.
pub(crate) fn cut(s: &str, n: usize) -> String { s.chars().take(n).collect() }

fn web_link(l: Option<String>) -> Option<String> {
    l.filter(|l| l.starts_with("http://") || l.starts_with("https://"))
}

/// encodeURIComponent
pub(crate) fn enc(s: &str) -> String {
    s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    }).collect()
}

fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

/// "30s", "2m", "1h" or "500ms" → at least 15 s (connectors poll, they do not hammer).
pub fn interval(v: &str) -> Result<Duration, String> {
    let bad = || format!("bad interval \"{v}\" (use 30s, 2m, 1h)");
    let t = v.trim();
    let split = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).ok_or_else(bad)?;
    let (n, unit) = t.split_at(split);
    let n: f64 = n.parse().map_err(|_| bad())?;
    let ms = n * match unit.trim() { "ms" => 1.0, "s" => 1000.0, "m" => 60_000.0, "h" => 3_600_000.0, _ => return Err(bad()) };
    Ok(Duration::from_millis(ms.max(15_000.0) as u64))
}

impl Cx {
    pub fn str(&self, key: &str) -> String { text_of(self.settings.get(key)) }
    pub fn num(&self, key: &str, default: f64) -> f64 {
        match self.settings.get(key) { None | Some(Value::Null) => default, Some(v) => number(v) }
    }
    pub fn flag(&self, key: &str, default: bool) -> bool { self.settings.get(key).and_then(Value::as_bool).unwrap_or(default) }
    pub fn list(&self, key: &str) -> Vec<String> {
        match self.settings.get(key) {
            Some(Value::Array(a)) => a.iter().map(|v| text_of(Some(v))).collect(),
            // a list typed into connectors.json as one text: one per line
            Some(Value::String(s)) => s.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect(),
            _ => vec![],
        }
    }
    pub fn secret(&self, key: &str) -> Result<&str, String> {
        self.secrets.get(key).map(String::as_str).filter(|s| !s.is_empty()).ok_or_else(|| pebble_core::t("x.host.noSecret", &[("name", key)]))
    }

    pub fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Resp, String> {
        let ua = format!("Pebble-connector/{}", self.id);
        let mut all = vec![("User-Agent", ua.as_str())];
        all.extend_from_slice(headers);
        (self.net.fetch)(url, &all)
    }
    pub fn send(&self, method: &str, url: &str, headers: &[(&str, &str)], body: &Value) -> Result<Resp, String> {
        let ua = format!("Pebble-connector/{}", self.id);
        let mut all = vec![("User-Agent", ua.as_str())];
        all.extend_from_slice(headers);
        (self.net.send)(method, url, &all, &body.to_string())
    }
    pub fn text(&self, url: &str, headers: &[(&str, &str)]) -> Result<String, String> {
        let r = self.get(url, headers)?;
        if !(200..300).contains(&r.status) { return Err(pebble_core::t("x.host.answered", &[("host", host_of(url)), ("n", &r.status.to_string())])) }
        Ok(r.text)
    }
    pub fn json(&self, url: &str, headers: &[(&str, &str)]) -> Result<Value, String> {
        serde_json::from_str(&self.text(url, headers)?).map_err(|e| format!("{} sent something that is not JSON ({e})", host_of(url)))
    }

    /// Shows (or updates) widget `id`, trimmed as runner.ts does.
    pub fn show(&mut self, id: &str, w: Widget) {
        let w = Widget {
            connector: self.id.into(), id: id.into(),
            title: cut(&w.title, 80), text: cut(&w.text, 200), icon: cut(&w.icon, 20),
            items: w.items.into_iter().take(6).map(|i| Item { text: cut(&i.text, 200), link: web_link(i.link) }).collect(),
            rows: w.rows.into_iter().take(8).map(|r| Row { text: cut(&r.text, 120), sub: cut(&r.sub, 120), link: web_link(r.link), ..r }).collect(),
            events: w.events.into_iter().take(12).map(|(title, at)| (cut(&title, 80), at)).collect(),
            progress: w.progress.map(|p| p.clamp(0.0, 100.0)),
            started_ms: w.started_ms.filter(|s| *s > 0),
            link: web_link(w.link),
            updated_ms: self.now,
            ..w
        };
        self.out.push(Out::Show(w));
    }
    pub fn remove(&mut self, id: &str) { self.out.push(Out::Remove(id.into())) }
    pub fn notify(&mut self, title: &str, text: &str, link: Option<String>) {
        let title = if title.is_empty() { self.name } else { title };
        self.out.push(Out::Notify(Notice { connector: self.id.into(), title: cut(title, 80), text: cut(text, 300), link: web_link(link) }));
    }
    pub fn stored(&self, key: &str) -> Option<&Value> { self.store.get(key) }
    pub fn set_stored(&mut self, key: &str, v: Value) {
        if self.store.get(key) != Some(&v) { self.store.insert(key.into(), v); self.store_dirty = true; }
    }
    pub fn wake_in(&mut self, ms: i64) {
        let ms = ms.max(0);
        self.wake = Some(self.wake.map_or(ms, |w| w.min(ms)));
    }
}

/// A widget with the common fields; the rest default.
pub(crate) fn widget(kind: Kind, title: &str, text: impl Into<String>, icon: &str, tone: Tone) -> Widget {
    Widget { kind, title: title.into(), text: text.into(), icon: icon.into(), tone, ..Default::default() }
}

pub(crate) fn lines(v: impl IntoIterator<Item = String>) -> Vec<Item> { v.into_iter().map(|text| Item { text, link: None }).collect() }

// ---------- local time (calendar and countdown dates are this PC's wall time) ----------

pub(crate) use pebble_core::time::local_to_utc;

/// (local day number since 1970, ms into that local day)
pub(crate) fn local_day(ms: i64) -> (i64, i64) {
    let wall = ms + i64::from(pebble_core::time::utc_offset_minutes(ms)) * 60_000;
    (wall.div_euclid(86_400_000), wall.rem_euclid(86_400_000))
}

#[cfg(test)]
pub(crate) mod test {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;

    /// A fetch that answers from a table of url → (status, body) and records what it was asked.
    pub fn fake(routes: Vec<(&str, u16, &str)>) -> (Fetch, Arc<Mutex<Vec<String>>>) {
        let routes: Vec<(String, u16, String)> = routes.into_iter().map(|(u, s, b)| (u.to_string(), s, b.to_string())).collect();
        let asked = Arc::new(Mutex::new(vec![]));
        let log = asked.clone();
        let f: Fetch = Arc::new(move |url: &str, headers: &[(&str, &str)]| {
            let auth = headers.iter().find(|(k, _)| *k == "Authorization").map_or("-", |(_, v)| *v);
            log.lock().unwrap().push(format!("{url} {auth}"));
            routes.iter().find(|(u, ..)| u == url).map(|(_, s, b)| Resp { status: *s, text: b.clone() }).ok_or_else(|| "connection refused".to_string())
        });
        (f, asked)
    }

    /// Reads with this; changes nothing, ends every server it is asked to.
    pub fn net(fetch: Fetch) -> Net {
        Net { fetch, send: Arc::new(|_, _, _, _| Err("connection refused".into())), stop_port: Arc::new(|_| Ok(())) }
    }

    pub fn cx(id: &'static str, settings: Value, fetch: Fetch) -> Cx {
        Cx {
            id, name: id, settings: settings.as_object().cloned().unwrap_or_default(), secrets: BTreeMap::new(), store: Map::new(), store_dirty: false,
            context: Context::default(), now: 1_796_385_600_000, net: net(fetch), windows: Arc::new(Vec::new), out: vec![], wake: None,
        }
    }

    pub fn shown(cx: &Cx, id: &str) -> Option<Widget> {
        cx.out.iter().rev().find_map(|o| match o { Out::Show(w) if w.id == id => Some(w.clone()), _ => None })
    }
    pub fn notices(cx: &Cx) -> Vec<(String, String)> {
        cx.out.iter().filter_map(|o| match o { Out::Notify(n) => Some((n.title.clone(), n.text.clone())), _ => None }).collect()
    }

    #[test]
    fn intervals_words_and_never_faster_than_15s() {
        assert_eq!(interval("2m").unwrap(), Duration::from_secs(120));
        assert_eq!(interval("1h").unwrap(), Duration::from_secs(3600));
        assert_eq!(interval("1s").unwrap(), Duration::from_secs(15));
        assert_eq!(interval(" 30s ").unwrap(), Duration::from_secs(30));
        assert!(interval("soon").unwrap_err().contains("bad interval"));
    }

    #[test]
    fn widgets_are_trimmed_and_links_only_web() {
        let mut c = cx("t", json!({}), fake(vec![]).0);
        c.show("w1", Widget { kind: Kind::Chip, text: "x".repeat(500), link: Some("javascript:alert(1)".into()), progress: Some(140.0), ..Default::default() });
        let w = shown(&c, "w1").unwrap();
        assert_eq!((w.text.len(), w.link, w.progress, w.connector.as_str()), (200, None, Some(100.0), "t"));
        c.set_stored("a", json!(1));
        assert!(c.store_dirty);
        c.store_dirty = false;
        c.set_stored("a", json!(1));
        assert!(!c.store_dirty, "an unchanged store is not written again");
    }

    #[test]
    fn requests_name_the_connector_and_errors_name_the_host() {
        let (f, asked) = fake(vec![("https://api.ok.io/x", 200, "{\"a\":1}"), ("https://api.ok.io/gone", 404, "")]);
        let c = cx("t", json!({}), f);
        assert_eq!(c.json("https://api.ok.io/x", &[]).unwrap(), json!({ "a": 1 }));
        assert_eq!(c.text("https://api.ok.io/gone", &[]).unwrap_err(), "api.ok.io answered 404");
        assert_eq!(asked.lock().unwrap().len(), 2);
        assert!(c.secret("token").unwrap_err().contains("not set"));
    }

    #[test]
    fn local_time_round_trips() {
        let at = local_to_utc(2026, 11, 17, 15, 30, 0);
        let (day, ms) = local_day(at);
        assert_eq!(day, pebble_core::time::days_from_civil(2026, 11, 17));
        assert_eq!(ms, (15 * 60 + 30) * 60_000);
        assert_eq!(enc("is:open @me"), "is%3Aopen%20%40me");
    }
}
