// The chat apps bridge (app/main/chatapps.ts): chats in the browser (Pebble's extension, extensions/chat/, unchanged)
// and in the Claude and ChatGPT desktop apps (UI Automation, beta) as island sessions. You see when an answer is done
// or asks something and can reply from the island. A tab's reply rides back once, on the extension's next report, and
// the extension types it only into an empty message box; a desktop reply is typed only into an empty box too (ChatGPT),
// or copied for you to paste (Claude). Everything is off until the caller switches it on (listen, follow_desktop).
//
// The extension's protocol: POST http://127.0.0.1:<port>/ext, header X-Pebble-Ext: <pairing key>, JSON body
// { tab: "<digits>", site: "claude"|"chatgpt"|"gemini"|"deepseek", title?, streaming?, answer?, problem?, closed? };
// answers 403 (wrong key), 400 (not JSON) or 200 with {} or { reply }.
// Threads: one accepts, one per connection, one forgets quiet tabs, one follows the desktop apps (while on), one per
// desktop send. All state is behind one lock; events go out after it is released.
use pebble_core::time::now_ms;
use pebble_state::Session;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

pub mod chat;
mod uia;
#[cfg(test)]
mod tests;

pub use chat::{ChatUpdate, Item, Kind, apply_chat, asks_you, read_chat};

/// Electron Pebble serves the extension on its hub port (47901); Native listens on its own so both can run. The
/// extension's popup has a port field: you type this one there.
pub const DEFAULT_PORT: u16 = 47931;
/// The header the extension carries its pairing key in.
pub const KEY_HEADER: &str = "X-Pebble-Ext";
/// Sites the extension reads: its id for them, and how the island names them.
pub const SITES: [(&str, &str); 4] = [("claude", "claude.ai"), ("chatgpt", "ChatGPT"), ("gemini", "Gemini"), ("deepseek", "DeepSeek")];
/// Desktop apps followed through UI Automation: process name (settings chatApps.desktop), how the island names them.
pub const DESKTOP_APPS: [(&str, &str); 2] = [("claude", "Claude (desktop)"), ("chatgpt", "ChatGPT (desktop)")];

const MAX_BODY: usize = 1_000_000;
const MAX_HEAD: usize = 16 * 1024;
/// The extension reports every 20 s; a closed tab sends nothing, so one quiet for a minute is gone.
const TAB_QUIET_MS: i64 = 60_000;
const DESKTOP_POLL: Duration = Duration::from_secs(2);

/// What happened, for the app (called on the bridge's threads: the app posts it to the UI thread).
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum Event {
    /// chats started, changed or ended: read sessions() again
    Change,
    /// an answer is done
    Finished(Session),
    /// that answer ends by asking you something (after Finished)
    Question(String),
    /// a chat could not do something (the site's page changed, a desktop reply not sent): a notification
    Problem { title: String, body: String },
}

/// What reply() did.
#[derive(Clone, Debug, PartialEq)]
pub enum Sent {
    /// a tab's: it rides back on the extension's next report (within a second while the tab is open)
    Queued,
    /// a desktop app's: being typed (a Problem event follows if it could not be)
    Typing,
    /// the Claude app shows other programs too little to type into the right chat: copy `text` to the clipboard and
    /// tell the user to paste it (m.replyCopied / m.replyCopiedBody with `project`); its window is brought to the front
    Paste { text: String, project: String },
}

/// The pairing key you paste into the extension once: 16 characters, as Electron's (extension-key in its userData).
pub fn new_key() -> String {
    use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    let mut b = [0u8; 12];
    // a predictable key would be worse than stopping
    assert!(unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok(), "BCryptGenRandom failed");
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    b.chunks(3).flat_map(|c| {
        let n = u32::from(c[0]) << 16 | u32::from(c[1]) << 8 | u32::from(c[2]);
        [18, 12, 6, 0].map(|s| A[(n >> s & 63) as usize] as char)
    }).collect()
}

/// A key Electron would keep (so one imported from Electron Pebble works as it is).
pub fn valid_key(k: &str) -> bool { k.len() == 16 && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') }

/// A session id of this bridge (route the island's replies for it to reply()).
pub fn is_chat(id: &str) -> bool { id.starts_with("tab:") || id.starts_with("desk:") }

/// Constant time: how long it takes says nothing about how much of the key was right.
fn same(a: &[u8], b: &[u8]) -> bool { a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0 }

/// A report from the extension, checked. None: not one (answered with {}).
#[derive(Debug, PartialEq)]
pub struct Report { pub tab: String, pub site: &'static str, pub closed: bool, pub problem: Option<String>, pub update: ChatUpdate }

pub fn parse_report(v: &Value) -> Option<Report> {
    let tab = v.get("tab")?.as_str()?;
    if tab.is_empty() || tab.len() > 12 || !tab.bytes().all(|b| b.is_ascii_digit()) { return None }
    let (_, site) = SITES.iter().find(|(id, _)| Some(*id) == v.get("site").and_then(Value::as_str))?;
    let text = |k: &str| v.get(k).and_then(Value::as_str);
    Some(Report {
        tab: tab.into(),
        site,
        closed: v.get("closed") == Some(&Value::Bool(true)),
        problem: text("problem").map(|p| chat::first_chars(p, 200)),
        update: ChatUpdate {
            app: (*site).into(),
            title: text("title").map(|t| chat::first_chars(t, 200)).unwrap_or_default(),
            streaming: v.get("streaming") == Some(&Value::Bool(true)),
            answer: text("answer").map(|a| chat::last_chars(a, 8000)).unwrap_or_default(),
        },
    })
}

enum Target {
    /// your reply waits for the extension's next report, once
    Tab { reply: Option<String> },
    Desktop { hwnd: isize, pid: u32, process: &'static str },
}

struct Chat { session: Session, seen: i64, to: Target }

#[derive(Default)]
struct State { chats: HashMap<String, Chat>, last_heard: Option<i64>, server: Option<(SocketAddr, Arc<AtomicBool>)>, desktop: Vec<&'static str>, watching: bool }

struct Inner { key: String, state: Mutex<State>, on_event: Box<dyn Fn(Event) + Send + Sync>, resting: AtomicBool }

/// Cheap to clone; every clone is the same bridge.
#[derive(Clone)]
pub struct Bridge { inner: Arc<Inner> }

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> { self.state.lock().unwrap_or_else(|e| e.into_inner()) }

    /// Changes the state, then sends the events it made (outside the lock: a handler may call back in).
    fn with<R>(&self, f: impl FnOnce(&mut State, &mut Vec<Event>) -> R) -> R {
        let mut ev = Vec::new();
        let r = f(&mut self.lock(), &mut ev);
        for e in ev { (self.on_event)(e) }
        r
    }
}

impl State {
    fn update(&mut self, ev: &mut Vec<Event>, id: &str, u: &ChatUpdate, now: i64, to: Target) {
        let prev = self.chats.get(id);
        let (session, finished) = apply_chat(prev.map(|c| &c.session), id, u, now);
        // only `at` moved: nothing to redraw
        let changed = prev.is_none_or(|c| Session { at: session.at, ..c.session.clone() } != session);
        let to = match (to, self.chats.remove(id)) {
            (Target::Tab { .. }, Some(Chat { to: Target::Tab { reply }, .. })) => Target::Tab { reply },
            (to, _) => to,
        };
        if finished {
            ev.push(Event::Finished(session.clone()));
            if asks_you(session.message.as_deref().unwrap_or("")) { ev.push(Event::Question(id.into())) }
        }
        self.chats.insert(id.into(), Chat { session, seen: now, to });
        if changed { ev.push(Event::Change) }
    }

    fn end(&mut self, ev: &mut Vec<Event>, keep: impl Fn(&str, &Chat) -> bool) {
        let before = self.chats.len();
        self.chats.retain(|id, c| keep(id, c));
        if self.chats.len() != before { ev.push(Event::Change) }
    }
}

impl Bridge {
    /// Nothing runs yet. key: the pairing key (new_key(), stored by the caller); events come on the bridge's threads.
    pub fn new(key: String, on_event: impl Fn(Event) + Send + Sync + 'static) -> Bridge {
        Bridge { inner: Arc::new(Inner { key, state: Mutex::default(), on_event: Box::new(on_event), resting: AtomicBool::new(false) }) }
    }

    /// The chats, as sessions for the Agents page and the island (agent Web, ids "tab:…" and "desk:…").
    pub fn sessions(&self) -> Vec<Session> { self.inner.lock().chats.values().map(|c| c.session.clone()).collect() }

    /// When the extension last reported with the right key (ms since 1970), for the Diagnostics line.
    pub fn last_heard(&self) -> Option<i64> { self.inner.lock().last_heard }

    /// Away, in a game or tucked: nobody reads the chats, so the desktop apps are not read.
    pub fn set_resting(&self, resting: bool) { self.inner.resting.store(resting, Ordering::SeqCst) }

    /// Serves the extension on 127.0.0.1:port (0: any free port) until stop_listening(); returns the port.
    pub fn listen(&self, port: u16) -> std::io::Result<u16> {
        self.stop_listening();
        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port)))?;
        let addr = listener.local_addr()?;
        let stop = Arc::new(AtomicBool::new(false));
        let (weak, flag) = (Arc::downgrade(&self.inner), stop.clone());
        std::thread::Builder::new().name("chatapps".into()).spawn(move || {
            for stream in listener.incoming() {
                let Some(inner) = weak.upgrade() else { break };
                if flag.load(Ordering::SeqCst) { break }
                let Ok(stream) = stream else { continue };
                let _ = std::thread::Builder::new().name("chatapps-conn".into()).spawn(move || serve(&Bridge { inner }, stream));
            }
        })?;
        let (weak, flag) = (Arc::downgrade(&self.inner), stop.clone());
        std::thread::Builder::new().name("chatapps-quiet".into()).spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_secs(1));
                let Some(inner) = weak.upgrade() else { break };
                Bridge { inner }.forget_quiet(now_ms());
            }
        })?;
        self.inner.lock().server = Some((addr, stop));
        pebble_core::info!("chatapps", "extension server on 127.0.0.1:{}", addr.port());
        Ok(addr.port())
    }

    /// Stops serving the extension; its tabs leave the island.
    pub fn stop_listening(&self) {
        let Some((addr, stop)) = self.inner.lock().server.take() else { return };
        stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(500)); // wakes the accept loop
        self.inner.with(|st, ev| st.end(ev, |_, c| !matches!(c.to, Target::Tab { .. })));
    }

    /// Tabs quiet for a minute are closed ones.
    fn forget_quiet(&self, now: i64) {
        self.inner.with(|st, ev| st.end(ev, |_, c| !matches!(c.to, Target::Tab { .. }) || now - c.seen <= TAB_QUIET_MS));
    }

    /// One request from the extension: (status, body). The socket server calls it; it is public for tests and for a
    /// caller that already has an HTTP server.
    pub fn handle_ext(&self, key: &str, body: &[u8]) -> (u16, String) {
        if !valid_key(&self.inner.key) || !same(key.as_bytes(), self.inner.key.as_bytes()) { return (403, String::new()) }
        let now = now_ms();
        self.inner.lock().last_heard = Some(now);
        let Ok(v) = serde_json::from_slice::<Value>(body) else { return (400, String::new()) };
        let Some(r) = parse_report(&v) else { return (200, "{}".into()) };
        let id = format!("tab:{}", r.tab);
        let reply = self.inner.with(|st, ev| {
            if r.closed { st.end(ev, |k, _| k != id); return None }
            if let Some(body) = r.problem { ev.push(Event::Problem { title: r.site.into(), body }) }
            st.update(ev, &id, &r.update, now, Target::Tab { reply: None });
            // your reply rides back once: taken here, so it is never handed out twice
            match &mut st.chats.get_mut(&id)?.to { Target::Tab { reply } => reply.take(), Target::Desktop { .. } => None }
        });
        (200, reply.map_or_else(|| "{}".into(), |r| json!({ "reply": r }).to_string()))
    }

    /// Your reply from the island to a chat. A second reply before the extension picked up the first replaces it.
    pub fn reply(&self, id: &str, text: &str) -> Result<Sent, String> {
        let text = text.trim();
        if text.is_empty() { return Err("nothing to send".into()) }
        let (sent, desktop) = self.inner.with(|st, ev| {
            let c = st.chats.get_mut(id).ok_or("that chat is gone")?;
            let (sent, desktop) = match &mut c.to {
                Target::Tab { reply } => { *reply = Some(text.into()); (Sent::Queued, None) }
                Target::Desktop { hwnd, pid, process: "claude" } => (Sent::Paste { text: text.into(), project: c.session.project.clone() }, Some((*hwnd, *pid, false))),
                Target::Desktop { hwnd, pid, .. } => (Sent::Typing, Some((*hwnd, *pid, true))),
            };
            if !matches!(sent, Sent::Paste { .. }) {
                c.session.prompt = Some(text.into());
                c.session.detail = format!("Sent: {}", chat::first_chars(text, 130)); // running once the app streams
                ev.push(Event::Change);
            }
            Ok::<_, String>((sent, desktop))
        })?;
        match desktop {
            Some((hwnd, pid, false)) => { pebble_win::window::focus(hwnd, pid); }
            Some((hwnd, pid, true)) => {
                let (weak, text, app) = (Arc::downgrade(&self.inner), text.to_string(), DESKTOP_APPS[1].1);
                std::thread::Builder::new().name("chatapps-send".into()).spawn(move || {
                    uia::init_thread();
                    // checked again right before typing: still that window, still that program, an empty box
                    if let Err(e) = uia::send(hwnd, pid, &text) {
                        pebble_core::warn!("chatapps", "send: {e}");
                        if let Some(inner) = weak.upgrade() { (inner.on_event)(Event::Problem { title: app.into(), body: format!("Not sent: {e}") }) }
                    }
                }).map_err(|e| e.to_string())?;
            }
            None => {}
        }
        Ok(sent)
    }

    /// Follows these desktop apps ("claude", "chatgpt"; others are ignored); empty stops, and their chats leave.
    pub fn follow_desktop(&self, apps: &[impl AsRef<str>]) {
        let wanted: Vec<&'static str> = DESKTOP_APPS.iter().map(|(p, _)| *p).filter(|p| apps.iter().any(|a| a.as_ref().eq_ignore_ascii_case(p))).collect();
        let start = self.inner.with(|st, ev| {
            st.desktop = wanted.clone();
            st.end(ev, |_, c| !matches!(c.to, Target::Desktop { process, .. } if !wanted.contains(&process)));
            !wanted.is_empty() && !std::mem::replace(&mut st.watching, true)
        });
        if start {
            let weak = Arc::downgrade(&self.inner);
            if std::thread::Builder::new().name("chatapps-desktop".into()).spawn(move || watch(weak)).is_err() { self.inner.lock().watching = false }
        }
    }
}

/// The desktop watcher: every 2 s, the followed apps' windows, read through UI Automation. Ends when nothing is followed.
/// Reading a whole UI tree costs both apps: a window is read every 2 s only while it's in front or answering, else every
/// 10 s, and not at all while minimised.
fn watch(weak: Weak<Inner>) {
    uia::init_thread();
    let mut seen: HashMap<isize, (std::time::Instant, bool)> = HashMap::new();
    loop {
        std::thread::sleep(DESKTOP_POLL);
        let Some(inner) = weak.upgrade() else { return };
        let wanted = {
            let mut st = inner.lock();
            if st.desktop.is_empty() { st.watching = false; return }
            st.desktop.clone()
        };
        if inner.resting.load(Ordering::SeqCst) { continue }
        let mut live = Vec::new();
        for w in pebble_win::window::list() {
            let Some((process, app)) = DESKTOP_APPS.iter().find(|(p, _)| w.process.eq_ignore_ascii_case(p) && wanted.contains(p)) else { continue };
            let id = format!("desk:{}", w.hwnd);
            live.push(id.clone());
            let (front, min) = uia::shown(w.hwnd);
            let quiet = seen.get(&w.hwnd).is_some_and(|(at, streaming)| !streaming && at.elapsed() < Duration::from_secs(10));
            if min || (!front && quiet) { continue }
            let Ok(items) = uia::read(w.hwnd) else { continue };
            let (streaming, answer) = read_chat(&items);
            seen.insert(w.hwnd, (std::time::Instant::now(), streaming));
            let u = ChatUpdate { app: (*app).into(), title: w.title.clone(), streaming, answer };
            inner.with(|st, ev| if st.desktop.contains(process) { st.update(ev, &id, &u, now_ms(), Target::Desktop { hwnd: w.hwnd, pid: w.pid, process }) });
        }
        seen.retain(|h, _| live.contains(&format!("desk:{h}")));
        inner.with(|st, ev| st.end(ev, |id, c| !matches!(c.to, Target::Desktop { .. }) || live.iter().any(|l| l == id)));
    }
}

/// One request per connection (Connection: close). Only POST /ext; bodies up to 1 MB, no chunked ones.
fn serve(b: &Bridge, mut s: TcpStream) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(5)));
    let (status, body) = match read_request(&mut s) {
        Some((method, path, key, body)) if method == "POST" && path == "/ext" => b.handle_ext(&key, &body),
        Some(_) => (404, String::new()),
        None => (400, String::new()),
    };
    let reason = match status { 200 => "OK", 400 => "Bad Request", 403 => "Forbidden", _ => "Not Found" };
    let ctype = if status == 200 { "Content-Type: application/json; charset=utf-8\r\n" } else { "" };
    let _ = write!(s, "HTTP/1.1 {status} {reason}\r\n{ctype}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    let _ = s.flush();
    let _ = s.shutdown(Shutdown::Both);
}

/// (method, path, the key header, body); None when malformed or too big.
fn read_request(r: &mut impl Read) -> Option<(String, String, String, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") { break i }
        if buf.len() > MAX_HEAD { return None }
        let n = r.read(&mut chunk).ok()?;
        if n == 0 { return None }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = std::str::from_utf8(&buf[..end]).ok()?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_string(), first.next()?);
    let path = target.split('?').next().unwrap_or("").to_string();
    let (mut key, mut len) = (String::new(), None);
    for line in lines {
        let (k, v) = line.split_once(':')?;
        let v = v.trim();
        if k.eq_ignore_ascii_case(KEY_HEADER) { key = v.into() }
        if k.eq_ignore_ascii_case("transfer-encoding") { return None } // not something the extension sends
        if k.eq_ignore_ascii_case("content-length") {
            if len.is_some() || v.is_empty() || !v.bytes().all(|b| b.is_ascii_digit()) { return None }
            len = Some(v.parse::<usize>().ok()?);
        }
    }
    let len = len.unwrap_or(0);
    if len > MAX_BODY { return None }
    let mut body = buf[end + 4..].to_vec();
    if body.len() < len { r.take((len - body.len()) as u64).read_to_end(&mut body).ok()?; }
    if body.len() < len { return None }
    body.truncate(len);
    Some((method, path, key, body))
}
