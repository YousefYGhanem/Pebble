//! Pebble Native's connectors (app/main/connectors/host.ts and plugins/*): GitHub, weather, calendar, scores, feeds,
//! a watched value, countdowns, local servers, DeepSeek balance, a webhook inbox and Windows apps, each on its own
//! worker thread. Their config is `connectors.json` in the data folder: `{ "<id>": { "enabled": true, "settings": {…} } }`.
//! A secret (a token, the calendar address) typed into that file moves into `connectors.secrets` (DPAPI-encrypted) on
//! the next load, and the file then says `(saved encrypted)`.
mod api;
mod connectors;
mod pick;

pub use api::{Change, Fetch, Resp, StopPort, Windows, http, interval};
pub use pick::{Found, find_values, read_value};

use api::{Connector, Cx, Out};
use connectors::Def;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

const SECRET_SAVED: &str = "(saved encrypted)";
/// Electron Pebble's inbox is on its hub port (47901, /in/webhook); Native listens on its own so both can run.
pub const WEBHOOK_PORT: u16 = 47921;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum Kind { #[default] Card, Chip, Activity }

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub enum Tone { #[default] Plain, Ok, Warn, Info, Error }

/// A card's extra line (Electron's `lines`), with its own link where it has one (a feed item).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Item { pub text: String, pub link: Option<String> }

/// What you can do with a card's row. sure: a second press confirms it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Button { pub id: String, pub label: String, pub sure: bool }

/// One thing on a card (a pull request, a server), with what you can do about it.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Row {
    pub id: String,
    pub text: String,
    pub sub: String,
    pub tone: Tone,
    pub link: Option<String>,
    pub buttons: Vec<Button>,
    /// the button being carried out (the host says so)
    pub busy: Option<String>,
    /// why the last one did not work
    pub note: Option<String>,
}

/// What a connector shows. chip: beside Pip; activity: the island while it is live; card: Home and the Widgets page.
/// `connector/id` is stable (e.g. `github/count`), as in Electron, so a chip setting `widget:github/count` keeps working.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Widget {
    pub connector: String,
    pub id: String,
    pub kind: Kind,
    pub title: String,
    pub text: String,
    /// an icon name (focus, agents, web, notes, run, jump) or a single emoji
    pub icon: String,
    pub tone: Tone,
    /// opened in the browser on a click (http/https only); a card without one is not clickable
    pub link: Option<String>,
    /// the bare value, where there is one (a price, a temperature, a balance)
    pub value: Option<String>,
    /// 0–100, a progress line under an activity
    pub progress: Option<f32>,
    /// since when: the island counts the time next to an activity (a call, a meeting)
    pub started_ms: Option<i64>,
    pub ends_ms: Option<i64>,
    pub rows: Vec<Row>,
    pub items: Vec<Item>,
    /// what happens at a time (title, ms): Home's day line shows it
    pub events: Vec<(String, i64)>,
    pub updated_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Notice { pub connector: String, pub title: String, pub text: String, pub link: Option<String> }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Status { Off, Starting, On, NeedsAttention }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum FieldKind { Text, List, Number, Bool, Choice(Vec<String>) }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub kind: FieldKind,
    /// "needed"
    pub required: bool,
    /// kept encrypted; `value` is then always "" and `set` says whether it is saved
    pub secret: bool,
    pub value: Value,
    pub set: bool,
    /// filled by "Find values" at the address in this other field
    pub pick: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    pub enabled: bool,
    pub status: Status,
    pub fields: Vec<Field>,
    /// what is missing or went wrong, in words (status NeedsAttention)
    pub error: Option<String>,
    /// how often it looks (None: the webhook inbox, which waits)
    pub schedule_secs: Option<u64>,
}

/// What the app knows that connectors use: your prayer city stands in for a blank weather city.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Context { pub city: Option<String>, pub lat_lon: Option<(f64, f64)>, pub locale: Option<String> }

enum Msg { Stop, Refresh, Pause(bool), Webhook(Value), Act { widget: String, row: String, button: String } }

struct Worker { generation: u64, tx: Sender<Msg> }

#[derive(Default)]
struct State {
    config: Map<String, Value>,
    secrets: BTreeMap<String, BTreeMap<String, String>>,
    widgets: BTreeMap<String, Widget>,
    problems: HashMap<String, String>,
    /// has finished a first run since it started
    ready: HashSet<String>,
    workers: HashMap<String, Worker>,
    generation: u64,
    notices: Vec<Notice>,
    /// a row's button being carried out: ("connector/widget", row) → the button. A new card keeps showing it.
    acting: HashMap<(String, String), String>,
    paused: bool,
    context: Context,
}

struct Shared {
    dir: PathBuf,
    defs: Vec<Def>,
    on_change: Arc<dyn Fn() + Send + Sync>,
    net: Net,
    windows: Windows,
    port: u16,
    st: Mutex<State>,
}

/// How connectors reach out: read, change, and end a server on this PC. Tests pass fakes.
#[derive(Clone)]
struct Net { fetch: Fetch, send: Change, stop_port: StopPort }

/// The connector host. Send + Sync; share it in an Arc.
pub struct Host { sh: Arc<Shared> }

fn lock(sh: &Shared) -> MutexGuard<'_, State> { sh.st.lock().unwrap_or_else(|e| e.into_inner()) }

impl Host {
    /// Loads connectors.json (moving secrets typed into it into encrypted storage), starts the enabled connectors on
    /// their own threads, and listens for the webhook inbox on 127.0.0.1:47921 (another free port when that is taken).
    pub fn new(data_dir: PathBuf, on_change: Arc<dyn Fn() + Send + Sync>) -> Host {
        Host::build(data_dir, on_change, Net { fetch: Arc::new(api::http), send: Arc::new(api::send), stop_port: Arc::new(pebble_win::ports::stop_port) }, Arc::new(api::real_windows), WEBHOOK_PORT)
    }

    fn build(dir: PathBuf, on_change: Arc<dyn Fn() + Send + Sync>, net: Net, windows: Windows, port: u16) -> Host {
        let _ = std::fs::create_dir_all(dir.join("connector-data"));
        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port))).or_else(|_| TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0))));
        let bound = listener.as_ref().ok().and_then(|l| l.local_addr().ok()).map_or(0, |a| a.port());
        let sh = Arc::new(Shared { dir, defs: connectors::all(), on_change, net, windows, port: bound, st: Mutex::new(State::default()) });
        match listener {
            Ok(l) => { let weak = Arc::downgrade(&sh); std::thread::Builder::new().name("connectors-webhook".into()).spawn(move || listen(weak, l)).ok(); }
            Err(e) => pebble_core::warn!("connectors", "the webhook inbox could not listen: {e}"),
        }
        {
            let mut st = lock(&sh);
            load(&sh, &mut st);
            let ids: Vec<&'static str> = sh.defs.iter().map(|d| d.id).filter(|id| enabled(&st, id)).collect();
            for id in ids { start(&sh, &mut st, id) }
        }
        Host { sh }
    }

    /// Every connector, for Settings and the Widgets page.
    pub fn views(&self) -> Vec<View> {
        let st = lock(&self.sh);
        self.sh.defs.iter().map(|d| {
            let on = enabled(&st, d.id);
            let error = st.problems.get(d.id).cloned();
            let status = if !on { Status::Off } else if error.is_some() { Status::NeedsAttention } else if !st.ready.contains(d.id) { Status::Starting } else { Status::On };
            let probe = cx_for(&self.sh, &st, d);
            View {
                id: d.id.into(), name: d.name.into(), description: d.description.into(), icon: d.icon.into(), enabled: on, status,
                fields: fields(&st, d), error: if on { error } else { None },
                schedule_secs: (d.make)().every(&probe).map(|e| e.as_secs()),
            }
        }).collect()
    }

    /// All live widgets of enabled connectors, by connector then id.
    pub fn widgets(&self) -> Vec<Widget> { lock(&self.sh).widgets.values().cloned().collect() }

    pub fn set_enabled(&self, id: &str, on: bool) {
        let Some(id) = self.def_id(id) else { return };
        {
            let mut st = lock(&self.sh);
            ensure_entry(&self.sh, &mut st, id)["enabled"] = json!(on);
            save_config(&self.sh, &st);
            stop(&mut st, id);
            if on { start(&self.sh, &mut st, id) }
        }
        (self.sh.on_change)();
    }

    /// Saves one setting, checked by its kind. A secret goes into encrypted storage and the file says
    /// "(saved encrypted)"; an empty secret removes it. A running connector restarts with it.
    pub fn set_field(&self, id: &str, key: &str, value: Value) -> Result<(), String> {
        let def = self.sh.defs.iter().find(|d| d.id == id).ok_or("unknown connector")?;
        let field = def.fields().into_iter().find(|f| f.key == key).ok_or("unknown setting")?;
        let ok = match &field.kind {
            FieldKind::Number => value.as_f64().is_some_and(f64::is_finite),
            FieldKind::Bool => value.is_boolean(),
            FieldKind::List => value.as_array().is_some_and(|a| a.len() <= 100 && a.iter().all(|v| v.as_str().is_some_and(|s| s.len() < 2000))),
            FieldKind::Choice(options) => value.as_str().is_some_and(|s| s.is_empty() || options.iter().any(|o| o == s)),
            FieldKind::Text => value.as_str().is_some_and(|s| s.len() < 4000),
        };
        if !ok { return Err(pebble_core::t("x.host.invalid", &[("name", &label(def.id, &field))])) }
        {
            let mut st = lock(&self.sh);
            let id = def.id;
            if def.secrets.contains(&key) {
                let s = value.as_str().unwrap_or("").trim().to_string();
                let saved = if s.is_empty() { "" } else { SECRET_SAVED };
                if s.is_empty() { if let Some(m) = st.secrets.get_mut(id) { m.remove(key); } } else { st.secrets.entry(id.into()).or_default().insert(key.into(), s); }
                ensure_entry(&self.sh, &mut st, id)["settings"][key] = json!(saved);
                save_secrets(&self.sh, &st);
            } else {
                ensure_entry(&self.sh, &mut st, id)["settings"][key] = value;
            }
            save_config(&self.sh, &st);
            if enabled(&st, id) { stop(&mut st, id); start(&self.sh, &mut st, id) }
        }
        (self.sh.on_change)();
        Ok(())
    }

    /// Forgets a saved secret (Settings' Remove button).
    pub fn remove_secret(&self, id: &str, key: &str) { let _ = self.set_field(id, key, json!("")); }

    /// Resting (tucked, away, in a game, on battery): the regular looks wait; un-pausing runs each once.
    pub fn set_paused(&self, paused: bool) {
        let mut st = lock(&self.sh);
        if st.paused == paused { return }
        st.paused = paused;
        for w in st.workers.values() { let _ = w.tx.send(Msg::Pause(paused)); }
    }

    /// Runs it now.
    pub fn refresh(&self, id: &str) {
        if let Some(w) = lock(&self.sh).workers.get(id) { let _ = w.tx.send(Msg::Refresh); }
    }

    /// A row's button, pressed on the island: only one the card shows now, and one at a time for a row.
    pub fn act(&self, connector: &str, widget: &str, row: &str, button: &str) {
        {
            let mut st = lock(&self.sh);
            let key = (format!("{connector}/{widget}"), row.to_string());
            let shown = st.widgets.get(&key.0).and_then(|w| w.rows.iter().find(|r| r.id == row)).is_some_and(|r| r.buttons.iter().any(|b| b.id == button));
            if !shown || st.acting.contains_key(&key) { return }
            let msg = Msg::Act { widget: widget.into(), row: row.into(), button: button.into() };
            if !st.workers.get(connector).is_some_and(|w| w.tx.send(msg).is_ok()) { return }
            mark(&mut st, &key, Some(button.into()), None);
            st.acting.insert(key, button.into());
        }
        (self.sh.on_change)();
    }

    /// Your prayer city and place: a blank weather city uses them, so weather restarts when they change; another
    /// language restarts them all (they say everything again).
    pub fn set_context(&self, c: Context) {
        {
            let mut st = lock(&self.sh);
            if st.context == c { return }
            let was = std::mem::replace(&mut st.context, c.clone()).locale;
            let spoken = was.is_none() || was == c.locale; // None: the first one, as they start
            for d in self.sh.defs.iter().filter(|d| !spoken || d.id == "weather") {
                if enabled(&st, d.id) { stop(&mut st, d.id); start(&self.sh, &mut st, d.id) }
            }
        }
        (self.sh.on_change)();
    }

    /// Notifications to show since the last call (the app checks Settings → notify.connectors).
    pub fn take_notices(&self) -> Vec<Notice> { std::mem::take(&mut lock(&self.sh).notices) }

    /// "Find values": what looks like a value at the address, to pick from (Watch a value's path).
    pub fn find_values(url: &str) -> Result<Vec<Found>, String> {
        pick::find_values_at(url, &(Arc::new(api::http) as Fetch))
    }

    /// The webhook inbox's address with its key, for the Copy button ("" until the inbox has been switched on once).
    pub fn webhook_address(&self) -> String {
        let st = lock(&self.sh);
        match st.config.get("webhook").and_then(|e| e["webhookKey"].as_str()) {
            Some(key) if self.sh.port != 0 => format!("http://127.0.0.1:{}/in/webhook?k={key}", self.sh.port),
            _ => String::new(),
        }
    }

    /// connectors.json, for "Edit connectors.json".
    pub fn file(&self) -> PathBuf { self.sh.dir.join("connectors.json") }

    /// Re-reads connectors.json (after an edit by hand) and restarts the connectors whose settings changed.
    pub fn reload(&self) {
        let changed = {
            let mut st = lock(&self.sh);
            let of = |st: &State, id: &str| (st.config.get(id).cloned(), st.secrets.get(id).cloned());
            let before: Vec<_> = self.sh.defs.iter().map(|d| of(&st, d.id)).collect();
            load(&self.sh, &mut st);
            let mut changed = false;
            for (d, b) in self.sh.defs.iter().zip(before) {
                if of(&st, d.id) == b { continue }
                changed = true;
                stop(&mut st, d.id);
                if enabled(&st, d.id) { start(&self.sh, &mut st, d.id) }
            }
            changed
        };
        if changed { (self.sh.on_change)() }
    }

    fn def_id(&self, id: &str) -> Option<&'static str> { self.sh.defs.iter().find(|d| d.id == id).map(|d| d.id) }
}

impl Drop for Host {
    fn drop(&mut self) {
        let mut st = lock(&self.sh);
        for (_, w) in st.workers.drain() { let _ = w.tx.send(Msg::Stop); }
    }
}

// ---------- config and secrets ----------

fn enabled(st: &State, id: &str) -> bool { st.config.get(id).and_then(|e| e["enabled"].as_bool()).unwrap_or(false) }

fn load(sh: &Shared, st: &mut State) {
    let file = sh.dir.join("connectors.json");
    st.config = match std::fs::read_to_string(&file) {
        Err(_) => Map::new(),
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(m)) => m,
            _ => {
                // kept, so the next save does not overwrite what you typed
                let keep = file.with_extension("json.broken");
                let _ = std::fs::copy(&file, &keep);
                pebble_core::warn!("connectors", "connectors.json is not valid JSON; a copy is in {}; starting from empty", keep.display());
                Map::new()
            }
        },
    };
    st.secrets = std::fs::read_to_string(sh.dir.join("connectors.secrets")).ok()
        .and_then(|s| pebble_core::secrets::unprotect(s.trim()))
        .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let mut moved = false;
    for d in &sh.defs {
        let Some(settings) = st.config.get_mut(d.id).and_then(|e| e.get_mut("settings")).and_then(Value::as_object_mut) else { continue };
        for key in d.secrets {
            if let Some(Value::String(s)) = settings.get(*key) && !s.is_empty() && s != SECRET_SAVED {
                st.secrets.entry(d.id.into()).or_default().insert((*key).into(), s.trim().to_string());
                settings.insert((*key).into(), json!(SECRET_SAVED));
                moved = true;
            }
        }
    }
    if moved { save_secrets(sh, st); save_config(sh, st); pebble_core::info!("connectors", "secrets moved out of connectors.json into encrypted storage") }
}

fn save_config(sh: &Shared, st: &State) {
    if let Err(e) = pebble_core::store::write_json_atomic(&sh.dir.join("connectors.json"), &Value::Object(st.config.clone())) {
        pebble_core::warn!("connectors", "could not save connectors.json: {e}");
    }
}

fn save_secrets(sh: &Shared, st: &State) {
    let Some(sealed) = pebble_core::secrets::protect(&serde_json::to_string(&st.secrets).unwrap_or_default()) else {
        pebble_core::warn!("connectors", "could not encrypt the connectors' secrets");
        return;
    };
    let (file, tmp) = (sh.dir.join("connectors.secrets"), sh.dir.join("connectors.secrets.tmp"));
    if let Err(e) = std::fs::write(&tmp, sealed).and_then(|_| pebble_core::store::replace(&tmp, &file)) { pebble_core::warn!("connectors", "could not save connectors.secrets: {e}") }
}

/// A skeleton entry with every setting and its default, so connectors.json shows what can be filled in.
fn ensure_entry<'a>(sh: &Shared, st: &'a mut State, id: &str) -> &'a mut Value {
    let def = sh.defs.iter().find(|d| d.id == id).expect("a known connector");
    let e = st.config.entry(id.to_string()).or_insert_with(|| json!({}));
    if !e.is_object() { *e = json!({}) }
    if !e["settings"].is_object() { e["settings"] = json!({}) }
    for f in def.fields() {
        if e["settings"].get(f.key).is_none() {
            e["settings"][f.key] = if !f.default.is_null() { f.default } else { match f.kind { FieldKind::List => json!([]), FieldKind::Bool => json!(false), _ => json!("") } };
        }
    }
    e
}

fn empty(v: Option<&Value>) -> bool {
    match v { None | Some(Value::Null) => true, Some(Value::String(s)) => s.is_empty() || s == SECRET_SAVED, Some(Value::Array(a)) => a.is_empty(), _ => false }
}

/// A setting's name in the app's language.
fn label(id: &str, f: &connectors::FieldDef) -> String { pebble_core::t_or(&format!("c.{id}.{}", f.key)).unwrap_or(f.label).to_string() }

/// What is still missing to run it (its needed settings), or None.
fn missing(st: &State, d: &Def) -> Option<String> {
    let s = st.config.get(d.id).map(|e| &e["settings"]);
    let place = st.context.city.as_deref().is_some_and(|c| !c.is_empty()) || st.context.lat_lon.is_some();
    let need: Vec<String> = d.fields().into_iter().filter(|f| f.required && !(f.key == "city" && place))
        .filter(|f| if d.secrets.contains(&f.key) { !st.secrets.get(d.id).is_some_and(|m| m.contains_key(f.key)) } else { empty(s.and_then(|s| s.get(f.key))) })
        .map(|f| format!("\"{}\" ({})", f.key, label(d.id, &f))).collect();
    (!need.is_empty()).then(|| pebble_core::t("x.host.needs", &[("what", &need.join(", "))]))
}

fn fields(st: &State, d: &Def) -> Vec<Field> {
    let values = st.config.get(d.id).map(|e| &e["settings"]);
    d.fields().into_iter().map(|f| {
        let secret = d.secrets.contains(&f.key);
        let value = if secret { json!("") } else { values.and_then(|v| v.get(f.key)).filter(|v| !v.is_null()).cloned().unwrap_or(if f.default.is_null() { json!("") } else { f.default }) };
        let set = !secret || st.secrets.get(d.id).is_some_and(|m| m.contains_key(f.key));
        Field { key: f.key.into(), label: f.label.into(), kind: f.kind, required: f.required, secret, value, set, pick: f.pick.map(String::from) }
    }).collect()
}

// ---------- running ----------

/// The settings a connector runs with: yours, else the default (a blank city: your prayer city).
fn cx_for(sh: &Shared, st: &State, d: &Def) -> Cx {
    let entry = st.config.get(d.id).map(|e| &e["settings"]);
    let mut settings = Map::new();
    for f in d.fields() {
        if d.secrets.contains(&f.key) { continue }
        let mine = entry.and_then(|s| s.get(f.key)).filter(|v| !matches!(v, Value::Null) && v.as_str() != Some(""));
        let v = match mine {
            Some(v) => v.clone(),
            None if f.key == "city" && st.context.city.is_some() => json!(st.context.city.clone()),
            None => f.default,
        };
        settings.insert(f.key.into(), v);
    }
    Cx {
        id: d.id, name: d.name, settings, secrets: st.secrets.get(d.id).cloned().unwrap_or_default(), store: Map::new(), store_dirty: false,
        context: st.context.clone(), now: pebble_core::time::now_ms(), net: sh.net.clone(), windows: sh.windows.clone(), out: vec![], wake: None,
    }
}

fn store_file(dir: &Path, id: &str) -> PathBuf { dir.join("connector-data").join(format!("{id}.json")) }

fn stop(st: &mut State, id: &str) {
    if let Some(w) = st.workers.remove(id) { let _ = w.tx.send(Msg::Stop); }
    st.ready.remove(id);
    st.problems.remove(id);
    st.widgets.retain(|_, w| w.connector != id);
    let mine = format!("{id}/");
    st.acting.retain(|(w, _), _| !w.starts_with(&mine));
}

fn mark(st: &mut State, key: &(String, String), busy: Option<String>, note: Option<String>) {
    if let Some(r) = st.widgets.get_mut(&key.0).and_then(|w| w.rows.iter_mut().find(|r| r.id == key.1)) { (r.busy, r.note) = (busy, note); }
}

/// A row's button has done its work, or did not manage (then the row says why). False when this worker was stopped meanwhile.
fn acted(sh: &Shared, id: &str, generation: u64, key: &(String, String), error: Option<String>) -> bool {
    {
        let mut st = lock(sh);
        if st.workers.get(id).map(|w| w.generation) != Some(generation) { return false }
        st.acting.remove(key);
        mark(&mut st, key, None, error.map(|e| api::cut(&e, 200)));
    }
    (sh.on_change)();
    true
}

fn start(sh: &Arc<Shared>, st: &mut State, id: &str) {
    let Some(d) = sh.defs.iter().find(|d| d.id == id) else { return };
    if st.workers.contains_key(id) { return }
    ensure_entry(sh, st, id);
    if id == "webhook" && st.config[id]["webhookKey"].as_str().is_none() {
        st.config[id]["webhookKey"] = json!(random_key());
        save_config(sh, st);
    }
    if let Some(m) = missing(st, d) {
        pebble_core::info!("connectors", "{}: {m}", d.name);
        st.problems.insert(id.into(), m);
        return;
    }
    st.generation += 1;
    let generation = st.generation;
    let (tx, rx) = mpsc::channel();
    let mut cx = cx_for(sh, st, d);
    cx.store = std::fs::read_to_string(store_file(&sh.dir, id)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let conn = (d.make)();
    let (sh2, paused) = (sh.clone(), st.paused);
    let id: &'static str = d.id;
    let spawned = std::thread::Builder::new().name(format!("connector-{id}")).spawn(move || work(sh2, id, generation, conn, cx, rx, paused));
    match spawned {
        Ok(_) => { st.workers.insert(id.into(), Worker { generation, tx }); pebble_core::info!("connectors", "{} started", d.name) }
        Err(e) => { st.problems.insert(id.into(), format!("could not start: {e}")); }
    }
}

fn work(sh: Arc<Shared>, id: &'static str, generation: u64, mut conn: Box<dyn Connector>, mut cx: Cx, rx: mpsc::Receiver<Msg>, mut paused: bool) {
    let every = conn.every(&cx);
    let mut due = (!paused).then(Instant::now);
    let mut wake: Option<Instant> = None;
    loop {
        let next = if paused { None } else { [due, wake].into_iter().flatten().min() };
        let msg = match next {
            None => rx.recv().ok(),
            Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => Some(Msg::Refresh),
                Err(RecvTimeoutError::Disconnected) => None,
            },
        };
        let mut done = None; // the row whose button just did its work
        let run = match msg {
            None | Some(Msg::Stop) => return,
            Some(Msg::Pause(p)) => { let woke = paused && !p; paused = p; woke }
            Some(Msg::Refresh) => true,
            Some(Msg::Webhook(body)) => {
                prepare(&sh, &mut cx);
                conn.webhook(&mut cx, &body);
                if !apply(&sh, id, generation, &mut cx, None) { return }
                false
            }
            Some(Msg::Act { widget, row, button }) => {
                prepare(&sh, &mut cx);
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| conn.act(&mut cx, &row, &button))).unwrap_or_else(|_| Err(pebble_core::t("x.host.crashedOnce", &[])));
                let key = (format!("{id}/{widget}"), row);
                match r {
                    // look again first: the row shows its button working until the card is right
                    Ok(()) => { done = Some(key); true }
                    Err(e) => {
                        pebble_core::warn!("connectors", "{id}: {button}: {e}");
                        if !acted(&sh, id, generation, &key, Some(e)) { return }
                        false
                    }
                }
            }
        };
        if !run { continue }
        prepare(&sh, &mut cx);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| conn.run(&mut cx))).unwrap_or_else(|_| Err(pebble_core::t("x.host.crashedOnce", &[])));
        let wake_ms = cx.wake.take();
        if !apply(&sh, id, generation, &mut cx, Some(result)) { return }
        if let Some(key) = done && !acted(&sh, id, generation, &key, None) { return }
        due = every.map(|e| Instant::now() + e);
        wake = wake_ms.map(|ms| Instant::now() + Duration::from_millis(ms as u64));
    }
}

fn prepare(sh: &Shared, cx: &mut Cx) {
    cx.now = pebble_core::time::now_ms();
    cx.context = lock(sh).context.clone();
    cx.out.clear();
}

/// Applies a run's widgets, notices and store; false when this worker was stopped meanwhile.
fn apply(sh: &Shared, id: &str, generation: u64, cx: &mut Cx, result: Option<Result<(), String>>) -> bool {
    {
        let mut st = lock(sh);
        if st.workers.get(id).map(|w| w.generation) != Some(generation) { return false }
        for o in cx.out.drain(..) {
            match o {
                Out::Show(mut w) => {
                    let key = format!("{id}/{}", w.id);
                    for r in &mut w.rows { r.busy = st.acting.get(&(key.clone(), r.id.clone())).cloned(); }
                    st.widgets.insert(key, w);
                }
                Out::Remove(wid) => { st.widgets.remove(&format!("{id}/{wid}")); }
                Out::Notify(n) => st.notices.push(n),
            }
        }
        match result {
            Some(Ok(())) => { st.problems.remove(id); st.ready.insert(id.into()); }
            Some(Err(e)) => {
                pebble_core::warn!("connectors", "{id}: {e}");
                st.problems.insert(id.into(), api::cut(&e, 200));
            }
            None => {}
        }
    }
    if cx.store_dirty {
        cx.store_dirty = false;
        let _ = pebble_core::store::write_json_atomic(&store_file(&sh.dir, id), &Value::Object(cx.store.clone()));
    }
    (sh.on_change)();
    true
}

// ---------- the webhook inbox: POST http://127.0.0.1:47921/in/webhook?k=<key> ----------

fn random_key() -> String {
    use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    let mut b = [0u8; 12];
    let ok = unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok();
    assert!(ok, "Windows gave no random bytes");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The same length and every byte equal, without stopping at the first difference.
fn same(a: &str, b: &str) -> bool { a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0 }

fn deliver(sh: &Shared, key: &str, body: Value) -> bool {
    let st = lock(sh);
    let want = st.config.get("webhook").and_then(|e| e["webhookKey"].as_str());
    match (want, st.workers.get("webhook")) {
        (Some(want), Some(w)) if same(key, want) => w.tx.send(Msg::Webhook(body)).is_ok(),
        _ => false,
    }
}

const MAX_REQUEST: usize = 64 * 1024;

fn listen(sh: Weak<Shared>, listener: TcpListener) {
    for stream in listener.incoming() {
        let Some(sh) = sh.upgrade() else { return };
        let Ok(mut s) = stream else { continue };
        let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
        let code = answer(&sh, &mut s);
        let reason = match code { 200 => "OK", 400 => "Bad Request", 404 => "Not Found", 405 => "Method Not Allowed", _ => "Payload Too Large" };
        let _ = write!(s, "HTTP/1.1 {code} {reason}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    }
}

fn answer(sh: &Shared, s: &mut TcpStream) -> u16 {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") { break i + 4 }
        if buf.len() > MAX_REQUEST { return 413 }
        match s.read(&mut chunk) { Ok(0) | Err(_) => return 400, Ok(n) => buf.extend_from_slice(&chunk[..n]) }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut first = head.lines().next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/in/webhook" { return 404 }
    if method != "POST" { return 405 }
    let key = query.split('&').find_map(|p| p.strip_prefix("k=")).unwrap_or("");
    let length = head.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.trim().parse::<usize>().ok())).unwrap_or(0);
    if length > MAX_REQUEST { return 413 }
    while buf.len() < head_end + length {
        match s.read(&mut chunk) { Ok(0) | Err(_) => return 400, Ok(n) => buf.extend_from_slice(&chunk[..n]) }
    }
    let Ok(body) = serde_json::from_slice::<Value>(&buf[head_end..head_end + length]) else { return 400 };
    if deliver(sh, key, body) { 200 } else { 404 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn host(dir: &Path, fetch: Fetch) -> (Host, Arc<AtomicUsize>) {
        let changes = Arc::new(AtomicUsize::new(0));
        let c = changes.clone();
        (Host::build(dir.into(), Arc::new(move || { c.fetch_add(1, Ordering::Relaxed); }), api::test::net(fetch), Arc::new(Vec::new), 0), changes)
    }

    fn wait(what: impl Fn() -> bool) -> bool {
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(5) { if what() { return true } std::thread::sleep(Duration::from_millis(10)) }
        false
    }

    fn status(h: &Host, id: &str) -> (Status, Option<String>) {
        let v = h.views().into_iter().find(|v| v.id == id).unwrap();
        (v.status, v.error)
    }

    #[test]
    fn every_built_in_connector_is_listed_off_with_its_fields() {
        let dir = tempfile::tempdir().unwrap();
        let (h, _) = host(dir.path(), api::test::fake(vec![]).0);
        let views = h.views();
        assert_eq!(views.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["apps", "calendar", "countdowns", "deepseek", "github", "localhost", "rss", "scores", "watch", "weather", "webhook"]);
        assert!(views.iter().all(|v| v.status == Status::Off && !v.enabled));
        let gh = views.iter().find(|v| v.id == "github").unwrap();
        assert_eq!((gh.fields[0].secret, gh.fields[0].required, gh.fields[0].set, gh.schedule_secs), (true, true, false, Some(120)));
        let weather = views.iter().find(|v| v.id == "weather").unwrap();
        assert_eq!(weather.fields[1].kind, FieldKind::Choice(vec!["celsius".into(), "fahrenheit".into()]));
        assert_eq!(views.iter().find(|v| v.id == "watch").unwrap().fields[1].pick.as_deref(), Some("url"));
        assert_eq!(views.iter().find(|v| v.id == "webhook").unwrap().schedule_secs, None);
    }

    #[test]
    fn a_needed_setting_that_is_missing_keeps_it_off_with_the_reason() {
        let dir = tempfile::tempdir().unwrap();
        let (h, _) = host(dir.path(), api::test::fake(vec![]).0);
        h.set_enabled("weather", true);
        let (s, e) = status(&h, "weather");
        assert_eq!(s, Status::NeedsAttention);
        assert!(e.unwrap().contains("\"city\""));
        // and connectors.json now shows what to fill in
        let file: Value = serde_json::from_str(&std::fs::read_to_string(h.file()).unwrap()).unwrap();
        assert_eq!(file["weather"]["settings"], json!({ "city": "", "unit": "celsius", "rainAlert": true }));
        // your prayer city stands in for a blank one
        h.set_context(Context { city: Some("Amsterdam".into()), ..Default::default() });
        assert_ne!(status(&h, "weather").1.as_deref().map(|e| e.contains("Fill in")), Some(true));
    }

    #[test]
    fn secrets_leave_connectors_json_and_round_trip_encrypted() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("connectors.json"), r#"{ "deepseek": { "enabled": false, "settings": { "apiKey": "sk-top-secret", "lowBelow": 3 } } }"#).unwrap();
        let (h, _) = host(dir.path(), api::test::fake(vec![]).0);
        let file = std::fs::read_to_string(h.file()).unwrap();
        assert!(!file.contains("sk-top-secret") && file.contains(SECRET_SAVED));
        let sealed = std::fs::read_to_string(dir.path().join("connectors.secrets")).unwrap();
        assert!(!sealed.contains("sk-top-secret"));
        let f = |h: &Host| h.views().into_iter().find(|v| v.id == "deepseek").unwrap().fields;
        assert_eq!((f(&h)[0].set, f(&h)[0].value.clone(), f(&h)[1].value.clone()), (true, json!(""), json!(3)));
        drop(h);
        // a new host (the next start) reads it back
        let (h, _) = host(dir.path(), api::test::fake(vec![]).0);
        assert!(f(&h)[0].set);
        assert_eq!(lock(&h.sh).secrets["deepseek"]["apiKey"], "sk-top-secret");
        h.remove_secret("deepseek", "apiKey");
        assert!(!f(&h)[0].set);
        assert_eq!(serde_json::from_str::<Value>(&std::fs::read_to_string(h.file()).unwrap()).unwrap()["deepseek"]["settings"]["apiKey"], "");
    }

    #[test]
    fn settings_are_checked_by_kind() {
        let dir = tempfile::tempdir().unwrap();
        let (h, _) = host(dir.path(), api::test::fake(vec![]).0);
        assert!(h.set_field("calendar", "remindMinutes", json!("five")).unwrap_err().contains("not a valid value"));
        assert!(h.set_field("calendar", "nope", json!(1)).is_err());
        assert!(h.set_field("weather", "unit", json!("kelvin")).is_err());
        h.set_field("weather", "unit", json!("fahrenheit")).unwrap();
        h.set_field("calendar", "ics", json!("https://cal.io/secret.ics")).unwrap();
        assert!(!std::fs::read_to_string(h.file()).unwrap().contains("secret.ics"));
    }

    #[test]
    fn runs_shows_widgets_and_notices_and_a_failure_needs_attention() {
        let dir = tempfile::tempdir().unwrap();
        let (f, _) = api::test::fake(vec![("http://localhost:3000/", 200, "")]);
        let (h, changes) = host(dir.path(), f);
        h.set_field("localhost", "ports", json!(["3000"])).unwrap();
        h.set_enabled("localhost", true);
        assert!(wait(|| h.widgets().iter().any(|w| w.connector == "localhost" && w.id == "chip")));
        assert_eq!(status(&h, "localhost").0, Status::On);
        assert!(changes.load(Ordering::Relaxed) > 0);

        h.set_field("deepseek", "apiKey", json!("sk-1")).unwrap();
        h.set_enabled("deepseek", true);
        assert!(wait(|| status(&h, "deepseek").0 == Status::NeedsAttention), "no route: a failed run");
        h.set_enabled("localhost", false);
        assert!(h.widgets().iter().all(|w| w.connector != "localhost"), "its widgets go with it");
        assert_eq!(status(&h, "localhost").0, Status::Off);
    }

    #[test]
    fn a_rows_button_works_once_then_the_card_is_right_or_says_why_not() {
        let dir = tempfile::tempdir().unwrap();
        let up = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let (go, wait_for) = mpsc::channel::<Result<(), String>>();
        let (u, wait_for) = (up.clone(), Mutex::new(wait_for));
        let answers = up.clone();
        let mut net = api::test::net(Arc::new(move |_, _| if answers.load(Ordering::Relaxed) { Ok(Resp { status: 200, text: String::new() }) } else { Err("refused".into()) }));
        net.stop_port = Arc::new(move |_| { let r = wait_for.lock().unwrap().recv().unwrap(); if r.is_ok() { u.store(false, Ordering::Relaxed); } r });
        let h = Host::build(dir.path().into(), Arc::new(|| {}), net, Arc::new(Vec::new), 0);
        h.set_field("localhost", "ports", json!(["3000"])).unwrap();
        h.set_enabled("localhost", true);
        let row = || h.widgets().into_iter().find(|w| w.id == "card").and_then(|w| w.rows.first().cloned());
        assert!(wait(|| row().is_some()));
        h.act("localhost", "card", "3000", "format-disk"); // a button the card does not show
        assert_eq!(row().unwrap().busy, None);
        h.act("localhost", "card", "3000", "stop");
        h.act("localhost", "card", "3000", "stop"); // a second press changes nothing
        assert_eq!(row().unwrap().busy.as_deref(), Some("stop"));
        go.send(Err("node runs this one: stop it there".into())).unwrap();
        assert!(wait(|| row().unwrap().note.is_some()));
        assert_eq!((row().unwrap().busy, row().unwrap().note.as_deref()), (None, Some("node runs this one: stop it there")));
        h.act("localhost", "card", "3000", "stop");
        assert_eq!(row().unwrap().note, None);
        go.send(Ok(())).unwrap();
        assert!(wait(|| row().is_none()), "it stopped: gone from the card");
        assert!(wait(|| lock(&h.sh).acting.is_empty()));
        assert!(h.take_notices().is_empty(), "you stopped it yourself: no news");
    }

    #[test]
    fn paused_waits_and_waking_runs_once() {
        let dir = tempfile::tempdir().unwrap();
        let (f, asked) = api::test::fake(vec![("http://localhost:3000/", 200, "")]);
        let (h, _) = host(dir.path(), f);
        h.set_paused(true);
        h.set_field("localhost", "ports", json!(["3000"])).unwrap();
        h.set_enabled("localhost", true);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(asked.lock().unwrap().len(), 0);
        assert_eq!(status(&h, "localhost").0, Status::Starting);
        h.set_paused(false);
        assert!(wait(|| asked.lock().unwrap().len() == 1));
        h.refresh("localhost");
        assert!(wait(|| asked.lock().unwrap().len() == 2));
    }

    fn post(port: u16, path: &str, body: &str) -> String {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(s, "POST {path} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn the_webhook_inbox_needs_its_key() {
        let dir = tempfile::tempdir().unwrap();
        let (h, _) = host(dir.path(), api::test::fake(vec![]).0);
        assert_eq!(h.webhook_address(), "");
        h.set_enabled("webhook", true);
        let addr = h.webhook_address();
        let port: u16 = addr.split(':').nth(2).unwrap().split('/').next().unwrap().parse().unwrap();
        let path = addr.split_once(&format!(":{port}")).unwrap().1.to_string();
        assert!(post(port, "/in/webhook?k=wrong", "{}").starts_with("HTTP/1.1 404"));
        assert!(post(port, &path, "not json").starts_with("HTTP/1.1 400"));
        assert!(post(port, &path, r#"{"title":"Backup","progress":40}"#).starts_with("HTTP/1.1 200"));
        assert!(wait(|| h.widgets().iter().any(|w| w.id == "in-backup" && w.progress == Some(40.0))));
        assert!(post(port, &path, r#"{"title":"Deploy","text":"Done"}"#).starts_with("HTTP/1.1 200"));
        assert!(wait(|| !lock(&h.sh).notices.is_empty()));
        assert_eq!(h.take_notices()[0].title, "Deploy");
        assert!(h.take_notices().is_empty());
        assert!(same("abc", "abc") && !same("abc", "abd") && !same("ab", "abc"));
    }

    #[test]
    fn a_broken_connectors_json_is_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("connectors.json"), "{ broken").unwrap();
        let (h, _) = host(dir.path(), api::test::fake(vec![]).0);
        assert_eq!(std::fs::read_to_string(dir.path().join("connectors.json.broken")).unwrap(), "{ broken");
        std::fs::write(h.file(), r#"{ "localhost": { "enabled": true, "settings": { "ports": ["1"] } } }"#).unwrap();
        h.reload();
        assert!(h.views().iter().find(|v| v.id == "localhost").unwrap().enabled);
    }
}
