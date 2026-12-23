// The agents' hub (app/main/agents/hub.ts) and the commands agents and scripts run (native/Hooks.cs, Mcp.cs).
// The public API below is fixed: the app uses it as it is.
//
// A local server for agent hooks (127.0.0.1 only, token required). Keeps the sessions and holds open:
//  - PermissionRequest responses (also AskUserQuestion and ExitPlanMode) until you answer in the island, the terminal
//    answers (the hook process is killed, so its connection closes), or the wait runs out (no decision: the agent's own
//    prompt decides);
//  - reply waits from the Stop hook (`hook reply`), answered with the text you type after the agent stopped;
//  - `ask` from scripts.
// Threads: one accepts, one per connection (a held one also has a watcher that notices the client leaving), one cleans
// up quiet sessions. All state is behind one lock; events go out after it is released.
use pebble_core::time::now_ms;
use pebble_state::{Agent, Answer, Ask, Choice, HookEvent, Json, QOption, Question, Session, Spend, Status, Usage, Window, apply, ask_of, normalize, provider_of};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::Read;
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

pub mod cli;
pub mod http;
#[cfg(test)]
mod tests;

/// The header Native's hooks carry (Electron Pebble's is X-Pebble-Token: each app ignores the other's hooks).
pub const TOKEN_HEADER: &str = "X-Pebble-Native-Token";

const PERMISSION_WAIT_S: u64 = 300;
const REPLY_WAIT_S: u64 = 1800;
const CLI_ASK_WAIT_S: u64 = 600;
/// Agents that post to /hook (?agent=…).
const HOOK_AGENTS: [Agent; 5] = [Agent::Claude, Agent::Codex, Agent::Gemini, Agent::Cursor, Agent::Opencode];
// the charset matters: some clients (Windows PowerShell 5.1, scripts people write) read JSON without it as Latin-1
const JSON_TYPE: &str = "application/json; charset=utf-8";

/// What happened, for the app (called on the hub's threads: the app posts it to the UI thread).
#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)] // a few events a second: boxing the session buys nothing
pub enum Event {
    /// sessions or usage changed: read them again
    Change,
    /// a session asks you something (a held permission, a plan, a question, `ask` from a script)
    Question(String),
    /// a turn finished (Stop)
    Finished(Session),
    /// `notify` from a script or MCP: { id, title, body }
    Notify { id: String, title: String, body: String },
    /// the process that runs an agent (relay hooks): the app finds its window and calls attach_window
    Pid(String, u32),
    /// an agent's usage changed: before and now (alerts follow it)
    Usage(Agent, Option<Usage>, Usage),
    /// what a session has cost so far, in US dollars (Claude Code's own estimate, at list prices)
    Cost(Agent, String, f64),
}

/// The window that runs a session (from the window hook, or found for a pid).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WindowInfo { pub pid: u32, pub hwnd: i64, pub process: Option<String>, pub chain: Vec<u32> }

pub struct Options {
    /// Settings → Agents → answer Claude Code's permissions from the island
    pub answer_permissions: Box<dyn Fn() -> bool + Send + Sync>,
}

/// Cheap to clone; every clone is the same hub.
#[derive(Clone)]
pub struct Hub { inner: Arc<Inner> }

struct Inner {
    state: Mutex<State>,
    token: String,
    options: Options,
    on_event: Box<dyn Fn(Event) + Send + Sync>,
    addr: SocketAddr,
    closed: AtomicBool,
}

/// What a held connection hears: the response to send, or that its client went away.
enum Msg { Reply(String), Closed }

/// A held request (a permission, a script's ask) or a reply wait; serial tells it from a newer one for the same id.
struct Held { serial: u64, tx: Sender<Msg>, agent: Agent, asked: Asked }
/// What was asked: the tool call, and the rules "Always" would add.
#[derive(Default)]
struct Asked { tool: Option<String>, input: Option<Json>, suggestions: Option<Vec<Value>> }

impl Asked {
    /// The tool call that ended is this one. A question or plan comes back with your answers added to its input.
    fn is(&self, e: &HookEvent) -> bool {
        self.tool == e.tool_name && (matches!(self.tool.as_deref(), Some("AskUserQuestion" | "ExitPlanMode")) || self.input == e.tool_input)
    }
}
struct Wait { serial: u64, tx: Sender<Msg> }

/// What a connection thread waits on for a held request.
struct Pending { id: String, serial: u64, wait: bool, tx: Sender<Msg>, rx: Receiver<Msg>, until: Instant }

enum Reply { Now(u16, Option<&'static str>, String), Hold(Pending) }

fn ok(body: &str) -> Reply { Reply::Now(200, Some(JSON_TYPE), body.into()) }
fn status(code: u16) -> Reply { Reply::Now(code, None, String::new()) }

#[derive(Default)]
struct State {
    sessions: HashMap<String, Session>,
    usage: HashMap<Agent, Usage>,
    held: HashMap<String, Held>,
    waits: HashMap<String, Wait>,
    /// Cursor: its final text arrives before stop
    last_text: HashMap<String, String>,
    serial: u64,
}

impl State {
    fn patch(&mut self, id: &str, ev: &mut Vec<Event>, f: impl FnOnce(&mut Session)) {
        if let Some(s) = self.sessions.get_mut(id) { f(s); }
        ev.push(Event::Change);
    }

    fn release(&mut self, id: &str, body: Value) {
        if let Some(h) = self.held.remove(id) { let _ = h.tx.send(Msg::Reply(body.to_string())); }
    }

    fn end_wait(&mut self, id: &str) {
        if let Some(w) = self.waits.remove(id) { let _ = w.tx.send(Msg::Reply("{}".into())); }
    }

    fn pending(&mut self, id: &str, wait: bool, seconds: u64) -> (Sender<Msg>, Pending) {
        let (tx, rx) = mpsc::channel();
        self.serial += 1;
        (tx.clone(), Pending { id: id.into(), serial: self.serial, wait, tx, rx, until: Instant::now() + Duration::from_secs(seconds - 5) })
    }

    fn hold(&mut self, id: &str, agent: Agent, seconds: u64, asked: Asked) -> Pending {
        self.release(id, json!({})); // an older question for this session was answered elsewhere
        let (tx, p) = self.pending(id, false, seconds);
        self.held.insert(id.into(), Held { serial: p.serial, tx, agent, asked });
        p
    }

    /// Emits Usage (agent, before, now): alerts and the day's summary follow it.
    fn note_usage(&mut self, agent: Agent, u: &Usage, ev: &mut Vec<Event>) {
        let prev = self.usage.get(&agent).cloned();
        let mut next = prev.clone().unwrap_or_default().merged(u);
        next.at = Some(now_ms());
        self.usage.insert(agent, next.clone());
        ev.push(Event::Usage(agent, prev, next));
    }
}

/// Line where text starts in file (1-based); 1 when the file is big, missing or does not contain it.
fn find_line(file: &str, text: &str) -> u32 {
    if std::fs::metadata(file).map_or(true, |m| m.len() > 1024 * 1024) { return 1; }
    let Ok(bytes) = std::fs::read(file) else { return 1 };
    let body = String::from_utf8_lossy(&bytes).replace("\r\n", "\n");
    match body.find(&text.replace("\r\n", "\n")) {
        Some(i) => body[..i].matches('\n').count() as u32 + 1,
        None => 1,
    }
}

/// Constant-time comparison, so the token cannot be guessed a byte at a time.
pub fn same(a: &[u8], b: &[u8]) -> bool { a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0 }

fn cut(s: &str, n: usize) -> String { s.chars().take(n).collect() }

impl Inner {
    fn lock(&self) -> MutexGuard<'_, State> { self.state.lock().unwrap_or_else(|e| e.into_inner()) }

    /// Runs f under the lock, then sends the events it collected (never while locked).
    fn with<R>(&self, f: impl FnOnce(&mut State, &mut Vec<Event>) -> R) -> R {
        let mut ev = Vec::new();
        let r = f(&mut self.lock(), &mut ev);
        for e in ev { (self.on_event)(e); }
        r
    }

    fn serve(&self, mut stream: TcpStream) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
        // the token is checked from the head: a request without it is refused before its body is read
        let reply = match http::read_request_if(&mut stream, |r| same(r.header(TOKEN_HEADER).unwrap_or("").as_bytes(), self.token.as_bytes())) {
            Some(req) => self.route(&req),
            None => status(400),
        };
        match reply {
            Reply::Now(code, ctype, body) => { let _ = http::respond(&mut stream, code, ctype, &body); }
            Reply::Hold(p) => {
                if let Some(body) = self.held(&stream, p) { let _ = http::respond(&mut stream, 200, Some(JSON_TYPE), &body); }
            }
        }
        // ends the response; the client then closes, which also ends a watcher's read
        let _ = stream.shutdown(Shutdown::Write);
    }

    /// Waits for a held request's answer; None when the client went away first.
    fn held(&self, stream: &TcpStream, p: Pending) -> Option<String> {
        let _ = stream.set_read_timeout(None);
        // answered in the terminal: the agent kills its hook process and the connection closes
        if let Ok(mut watch) = stream.try_clone() {
            let tx = p.tx.clone();
            let _ = std::thread::Builder::new().name("hub-watch".into()).spawn(move || {
                let mut b = [0u8; 256];
                loop {
                    match watch.read(&mut b) {
                        Ok(0) => break,
                        Ok(_) => {}
                        Err(e) if matches!(e.kind(), std::io::ErrorKind::Interrupted | std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
                        Err(_) => break,
                    }
                }
                let _ = tx.send(Msg::Closed);
            });
        }
        loop {
            match p.rx.recv_timeout(p.until.saturating_duration_since(Instant::now())) {
                Ok(Msg::Reply(body)) => return Some(body),
                Ok(Msg::Closed) => { if self.gone(&p) { return None; } }
                Err(RecvTimeoutError::Timeout) => { if self.gone(&p) { return Some("{}".into()); } }
                Err(RecvTimeoutError::Disconnected) => return None,
            }
            // not ours any more: it was released, and its reply is already in the channel
        }
    }

    /// The client left or the wait ran out (res.on('close') and the timers in hub.ts). false: it was released already.
    fn gone(&self, p: &Pending) -> bool {
        self.with(|st, ev| {
            let id = p.id.as_str();
            if p.wait {
                if st.waits.get(id).is_none_or(|w| w.serial != p.serial) { return false; }
                st.waits.remove(id);
                st.patch(id, ev, |s| s.replyable = false);
            } else {
                if st.held.get(id).is_none_or(|h| h.serial != p.serial) { return false; }
                let h = st.held.remove(id).expect("checked above");
                if h.agent == Agent::Cli { st.sessions.remove(id); }
                st.patch(id, ev, |s| s.ask = None);
            }
            true
        })
    }

    fn route(&self, req: &http::Request) -> Reply {
        // the chat apps' browser extension (/ext) and the connectors' webhook inbox (/in/…) go here (later milestones)
        if !same(req.header(TOKEN_HEADER).unwrap_or("").as_bytes(), self.token.as_bytes()) { return status(403); }
        if req.method == "GET" && req.path == "/wait" { return self.wait(req.param("session").unwrap_or("")); }
        if req.method != "POST" { return status(404); }
        let Ok(Value::Object(data)) = serde_json::from_slice::<Value>(&req.body) else { return status(400) };
        match req.path.as_str() {
            "/hook" => match Agent::from_id(req.param("agent").unwrap_or("claude")).filter(|a| HOOK_AGENTS.contains(a)) {
                Some(agent) => self.hook(agent, data),
                None => status(400),
            },
            "/status" => self.status(&data),
            "/window" => {
                if let Some(id) = data.get("session_id").and_then(Value::as_str) { self.attach_window(id, window_info(&data)); }
                ok("{}")
            }
            "/notify" => self.notify(&data),
            "/ask" => self.ask(&data),
            _ => status(404),
        }
    }

    fn hook(&self, agent: Agent, data: Json) -> Reply {
        // the relay hook and the OpenCode plugin say which process runs the agent: the app finds its window
        let sid = data.get(if agent == Agent::Cursor { "conversation_id" } else { "session_id" }).and_then(Value::as_str);
        let pid = data.get("_pid").and_then(Value::as_u64).and_then(|p| u32::try_from(p).ok()).filter(|p| *p > 0);
        if let (Some(sid), Some(pid)) = (sid, pid) { (self.on_event)(Event::Pid(sid.into(), pid)); }
        let model = data.get("_model").and_then(Value::as_str).map(|m| cut(m, 80));
        let e = match agent {
            Agent::Gemini => normalize::gemini(&data),
            Agent::Cursor => normalize::cursor(&data, &mut self.lock().last_text),
            _ => match serde_json::from_value::<HookEvent>(Value::Object(data)) { Ok(e) => Some(e), Err(_) => return status(400) },
        };
        let Some(e) = e else { return ok("{}") };
        if e.session_id.is_empty() || e.hook_event_name.is_empty() { return status(400); }
        let name = e.hook_event_name.as_str();
        // asked before locking: the app's callback must not run under the hub's lock
        let answering = agent == Agent::Claude && name == "PermissionRequest" && (self.options.answer_permissions)();
        let now = now_ms();
        self.with(|st, ev| {
            let id = e.session_id.as_str();
            let before = st.sessions.get(id).cloned();
            let mut next = apply(before.as_ref(), &e, agent, now, &find_line);
            // a finished tool means the permission was answered elsewhere, if it is the tool that was asked about: helper agents
            // and parallel tools end meanwhile. New words from you, or the end of the turn, always do.
            if let Some(h) = st.held.get(id) {
                if matches!(name, "UserPromptSubmit" | "Stop" | "StopFailure" | "SessionEnd") || (matches!(name, "PostToolUse" | "PostToolUseFailure") && h.asked.is(&e)) {
                    st.release(id, json!({}));
                } else if name != "PermissionRequest" && let (Some(n), Some(b)) = (next.as_mut(), before.filter(|b| b.ask.is_some())) {
                    (n.status, n.detail, n.ask) = (b.status, b.detail, b.ask); // still waiting for you
                }
            }
            match &next { Some(s) => { st.sessions.insert(id.into(), s.clone()); } None => { st.sessions.remove(id); } }
            // you typed in the terminal, or the session ended: the island's reply box is no longer needed
            if matches!(name, "UserPromptSubmit" | "SessionEnd") { st.end_wait(id); }
            if let (Some(s), "Stop") = (&next, name) { ev.push(Event::Finished(s.clone())); }
            let reply = if next.is_some() && name == "PermissionRequest" && answering {
                if let Some(s) = st.sessions.get_mut(id) { s.ask = Some(ask_of(&e)); }
                let suggestions = e.permission_suggestions.clone().filter(|v| !v.is_empty());
                let p = st.hold(id, agent, PERMISSION_WAIT_S, Asked { tool: e.tool_name.clone(), input: e.tool_input.clone(), suggestions });
                ev.push(Event::Question(id.into()));
                Reply::Hold(p)
            } else {
                // Gemini, OpenCode…: they ask in their own UI; Pebble tells you that they wait
                if next.is_some() && name == "PermissionRequest" && agent != Agent::Claude { ev.push(Event::Question(id.into())); }
                ok("{}")
            };
            ev.push(Event::Change);
            if let Some(m) = model && st.sessions.contains_key(id) {
                let provider = provider_of(Some(&m));
                st.patch(id, ev, |s| { s.model = Some(m); s.provider = provider; });
            }
            reply
        })
    }

    /// Claude Code's status line: usage for the ring, context and model per session; answers with the line to print.
    fn status(&self, d: &Json) -> Reply {
        let num = |v: Option<&Value>| v.and_then(Value::as_f64).filter(|x| x.is_finite());
        let obj = |v: Option<&Value>| v.and_then(Value::as_object).cloned().unwrap_or_default();
        let rl = obj(d.get("rate_limits"));
        let (five, week, spend) = (obj(rl.get("five_hour")), obj(rl.get("seven_day")), obj(rl.get("spend_limit")));
        let window = |w: &Json| num(w.get("used_percentage")).map(|used| Window { used, resets_at: (num(w.get("resets_at")).unwrap_or(0.0) * 1000.0) as i64 });
        let truthy = |k: &str| rl.get(k).is_some_and(|v| !matches!(v, Value::Null | Value::Bool(false)));
        let usage = (truthy("five_hour") || truthy("seven_day") || truthy("spend_limit")).then(|| Usage {
            five_hour: window(&five),
            seven_day: window(&week),
            spend: window(&spend).map(|w| Spend { used: w.used, resets_at: w.resets_at, usd: num(spend.get("used_usd")), limit_usd: num(spend.get("limit_usd")) }),
            ..Usage::default()
        });
        let model = obj(d.get("model")).get("display_name").and_then(Value::as_str).map(String::from);
        let context = num(obj(d.get("context_window")).get("used_percentage"));
        let line = self.with(|st, ev| {
            if let Some(u) = &usage { st.note_usage(Agent::Claude, u, ev); }
            if let (Some(id), Some(usd)) = (d.get("session_id").and_then(Value::as_str), num(obj(d.get("cost")).get("total_cost_usd"))) { ev.push(Event::Cost(Agent::Claude, id.into(), usd)); }
            match d.get("session_id").and_then(Value::as_str) {
                Some(id) if st.sessions.contains_key(id) => {
                    let (model, provider) = (model.clone(), provider_of(model.as_deref()));
                    st.patch(id, ev, |s| { s.model = model; s.context = context; s.provider = provider; });
                }
                _ => ev.push(Event::Change),
            }
            let five = st.usage.get(&Agent::Claude).and_then(|u| u.five_hour).map(|w| format!("5h {}%", w.used.round()));
            [model.clone(), context.map(|c| format!("ctx {}%", c.round())), five].into_iter().flatten().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · ")
        });
        Reply::Now(200, Some("text/plain; charset=utf-8"), line)
    }

    fn wait(&self, id: &str) -> Reply {
        if id.is_empty() { return status(400); }
        self.with(|st, ev| {
            st.end_wait(id); // a newer Stop replaces the older wait
            let (tx, p) = st.pending(id, true, REPLY_WAIT_S);
            st.waits.insert(id.into(), Wait { serial: p.serial, tx });
            st.patch(id, ev, |s| s.replyable = true);
            Reply::Hold(p)
        })
    }

    /// `notify "Build done" --kind done|error|running --title CI`
    fn notify(&self, d: &Json) -> Reply {
        let text = d.get("text").and_then(Value::as_str).map(|t| cut(t, 300)).unwrap_or_default();
        if text.is_empty() { return status(400); }
        let title = d.get("title").and_then(Value::as_str).filter(|t| !t.is_empty()).map_or("Pebble".into(), |t| cut(t, 60));
        let kind = match d.get("kind").and_then(Value::as_str) { Some("error") => Status::Error, Some("running") => Status::Running, _ => Status::Done };
        let id = format!("cli:{title}");
        self.with(|st, ev| {
            st.sessions.insert(id.clone(), Session {
                id: id.clone(), agent: Agent::Cli, project: title.clone(), status: kind, detail: text.clone(), message: Some(text.clone()), at: now_ms(), ..Session::default()
            });
            ev.push(Event::Notify { id, title, body: text });
            ev.push(Event::Change);
        });
        ok("{}")
    }

    /// `ask "Ship it?" --options Yes,No`: waits for your answer and returns it.
    fn ask(&self, d: &Json) -> Reply {
        let question = d.get("question").and_then(Value::as_str).map(|q| cut(q, 500)).unwrap_or_default();
        if question.is_empty() { return status(400); }
        let options: Vec<String> = d.get("options").and_then(Value::as_array).into_iter().flatten()
            .filter_map(Value::as_str).filter(|o| !o.is_empty()).take(6).map(String::from).collect();
        let title = d.get("title").and_then(Value::as_str).filter(|t| !t.is_empty()).map_or("Script".into(), |t| cut(t, 60));
        let id = format!("cli-ask:{}", hex(&random::<4>()));
        let mut input = Json::new();
        input.insert("questions".into(), json!([{ "question": question, "options": options.iter().map(|l| json!({ "label": l })).collect::<Vec<_>>() }]));
        let questions = vec![Question { question: question.clone(), header: None, options: options.into_iter().map(|label| QOption { label, description: None }).collect(), multi_select: false }];
        self.with(|st, ev| {
            st.sessions.insert(id.clone(), Session {
                id: id.clone(), agent: Agent::Cli, project: title, status: Status::Question, detail: question, at: now_ms(),
                ask: Some(Ask::Question { input, questions }), ..Session::default()
            });
            let p = st.hold(&id, Agent::Cli, CLI_ASK_WAIT_S, Asked::default());
            ev.push(Event::Question(id.clone()));
            ev.push(Event::Change);
            Reply::Hold(p)
        })
    }

    fn attach_window(&self, id: &str, w: WindowInfo) {
        if w.pid == 0 { return; }
        self.with(|st, ev| {
            let set = |s: &mut Session| {
                s.window_pid = Some(w.pid);
                s.window_handle = (w.hwnd > 0).then_some(w.hwnd);
                s.window_process = w.process.clone();
                s.pid_chain = (!w.chain.is_empty()).then(|| w.chain.iter().copied().take(32).collect());
            };
            if st.sessions.contains_key(id) { return st.patch(id, ev, set); }
            let mut s = Session { id: id.into(), agent: Agent::Claude, project: "Claude Code".into(), status: Status::Ready, at: now_ms(), ..Session::default() };
            set(&mut s);
            st.sessions.insert(id.into(), s);
            ev.push(Event::Change);
        });
    }
}

/// /window's body: { pid, hwnd, process, chain }; anything not a positive integer is left out.
fn window_info(d: &Json) -> WindowInfo {
    let int = |v: Option<&Value>| v.and_then(Value::as_u64).filter(|x| *x > 0);
    WindowInfo {
        pid: int(d.get("pid")).and_then(|p| u32::try_from(p).ok()).unwrap_or(0),
        hwnd: int(d.get("hwnd")).and_then(|h| i64::try_from(h).ok()).unwrap_or(0),
        process: d.get("process").and_then(Value::as_str).map(String::from),
        chain: d.get("chain").and_then(Value::as_array).into_iter().flatten().filter_map(|v| int(Some(v)).and_then(|p| u32::try_from(p).ok())).take(32).collect(),
    }
}

pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

/// N bytes from the system's CSPRNG.
pub fn random<const N: usize>() -> [u8; N] {
    use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    let mut b = [0u8; N];
    // cannot fail with the system RNG and a valid buffer; a predictable token would be worse than stopping
    assert!(unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok(), "BCryptGenRandom failed");
    b
}

impl Hub {
    /// Listens on 127.0.0.1:port and serves on its own threads until close().
    pub fn start(port: u16, token: String, options: Options, on_event: impl Fn(Event) + Send + Sync + 'static) -> std::io::Result<Hub> {
        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], port)))?;
        let inner = Arc::new(Inner {
            state: Mutex::new(State::default()), token, options, on_event: Box::new(on_event), addr: listener.local_addr()?, closed: AtomicBool::new(false),
        });
        let weak = Arc::downgrade(&inner);
        std::thread::Builder::new().name("hub".into()).spawn(move || {
            for stream in listener.incoming() {
                let Some(inner) = weak.upgrade() else { break };
                if inner.closed.load(Ordering::SeqCst) { break; }
                let Ok(stream) = stream else { continue };
                let _ = std::thread::Builder::new().name("hub-conn".into()).spawn(move || inner.serve(stream));
            }
        })?;
        let weak = Arc::downgrade(&inner);
        std::thread::Builder::new().name("hub-cleanup".into()).spawn(move || cleanup(weak))?;
        pebble_core::info!("hub", "listening on 127.0.0.1:{port}");
        Ok(Hub { inner })
    }

    pub fn sessions(&self) -> Vec<Session> { self.inner.lock().sessions.values().cloned().collect() }
    pub fn session(&self, id: &str) -> Option<Session> { self.inner.lock().sessions.get(id).cloned() }
    pub fn usage(&self) -> Vec<(Agent, Usage)> { self.inner.lock().usage.iter().map(|(a, u)| (*a, u.clone())).collect() }

    /// Sends your decision to the waiting agent; false when nothing waits any more (answered in the terminal).
    pub fn answer(&self, id: &str, answer: &Answer) -> bool {
        self.inner.with(|st, ev| {
            let (Some(h), Some(ask)) = (st.held.get(id), st.sessions.get(id).and_then(|s| s.ask.clone())) else { return false };
            if h.agent == Agent::Cli {
                let text = match answer { Answer::Question { answers } => answers.values().cloned().collect::<Vec<_>>().join(", "), _ => String::new() };
                st.release(id, json!({ "answer": text }));
                st.sessions.remove(id);
                ev.push(Event::Change);
                return true;
            }
            let (Ask::Permission { input, .. } | Ask::Question { input, .. } | Ask::Plan { input, .. }) = ask;
            let decision = match answer {
                Answer::Permission { choice: Choice::Deny } => json!({ "behavior": "deny", "message": "Denied from Pebble." }),
                Answer::Permission { choice: Choice::Always } if h.asked.suggestions.is_some() => json!({ "behavior": "allow", "updatedPermissions": h.asked.suggestions }),
                Answer::Permission { .. } => json!({ "behavior": "allow" }),
                Answer::Question { answers } => {
                    let mut input = input;
                    input.insert("answers".into(), json!(answers));
                    json!({ "behavior": "allow", "updatedInput": input })
                }
                Answer::Plan { approve: true, .. } => json!({ "behavior": "allow", "updatedInput": input }),
                Answer::Plan { feedback, .. } => {
                    let message = feedback.as_deref().map(str::trim).filter(|f| !f.is_empty()).unwrap_or("Not yet: keep planning.");
                    json!({ "behavior": "deny", "message": message })
                }
            };
            st.release(id, json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }));
            st.patch(id, ev, |s| { s.status = Status::Running; s.ask = None; });
            true
        })
    }

    /// Wakes a stopped agent with your text through its waiting Stop hook. typed: the app already typed it into the
    /// agent's terminal, so the hook lets go with nothing.
    pub fn reply(&self, id: &str, text: &str, typed: bool) -> bool {
        // chat apps: the reply goes into the app's tab or window instead (a later milestone)
        let text = text.trim();
        if text.is_empty() { return false; }
        self.inner.with(|st, ev| {
            let Some(w) = st.waits.remove(id) else { return false };
            let _ = w.tx.send(Msg::Reply(json!({ "reply": if typed { "" } else { text } }).to_string()));
            st.patch(id, ev, |s| {
                s.replyable = false; s.status = Status::Running; s.prompt = Some(text.into()); s.detail = cut(text, 140);
                s.started_at = Some(now_ms()); s.steps.clear(); s.files.clear(); s.diff = None; s.message = None; s.seen_at = None;
            });
            if let Some(s) = st.sessions.get(id) { pebble_core::info!("hub", "reply sent to {}", s.project); }
            true
        })
    }

    /// A stopped agent waits for your reply (its Stop hook is open).
    pub fn waiting(&self, id: &str) -> bool { self.inner.lock().waits.contains_key(id) }

    pub fn seen(&self, ids: &[String]) {
        let now = now_ms();
        self.inner.with(|st, ev| {
            let mut changed = false;
            for id in ids {
                if let Some(s) = st.sessions.get_mut(id) && s.seen_at.is_none() && s.status != Status::Running { s.seen_at = Some(now); changed = true; }
            }
            if changed { ev.push(Event::Change); }
        });
    }

    pub fn dismiss(&self, id: &str) {
        self.inner.with(|st, ev| {
            if st.sessions.get(id).is_some_and(|s| s.ask.is_none()) { st.sessions.remove(id); ev.push(Event::Change); }
        });
    }

    /// A Claude Code background session (it runs with no terminal).
    pub fn mark_background(&self, id: &str) {
        self.inner.with(|st, ev| {
            if st.sessions.get(id).is_some_and(|s| !s.background) { st.patch(id, ev, |s| s.background = true); }
        });
    }

    /// The window (and process chain) that runs a session: from Claude's window hook, or looked up by the app for a pid.
    pub fn attach_window(&self, id: &str, w: WindowInfo) { self.inner.attach_window(id, w) }

    /// Events the app reads itself (DeepSeek Harness's logs) instead of receiving them on /hook.
    pub fn ingest(&self, e: &HookEvent, agent: Agent) {
        let now = now_ms();
        self.inner.with(|st, ev| {
            let next = apply(st.sessions.get(&e.session_id), e, agent, now, &find_line);
            match &next { Some(s) => { st.sessions.insert(e.session_id.clone(), s.clone()); } None => { st.sessions.remove(&e.session_id); } }
            if let Some(s) = &next {
                if e.hook_event_name == "Stop" { ev.push(Event::Finished(s.clone())); }
                if e.hook_event_name == "PermissionRequest" { ev.push(Event::Question(e.session_id.clone())); } // it asks in its own window
            }
            ev.push(Event::Change);
        });
    }

    /// A CLI's usage changed (Codex's session files, DeepSeek Harness's token counts).
    pub fn set_usage(&self, agent: Agent, u: Usage) {
        self.inner.with(|st, ev| { st.note_usage(agent, &u, ev); ev.push(Event::Change); });
    }

    /// On quit: releases every held request so no agent waits for nothing.
    pub fn close(&self) {
        if self.inner.closed.swap(true, Ordering::SeqCst) { return; }
        {
            let mut st = self.inner.lock();
            let ids: Vec<String> = st.held.keys().cloned().collect();
            for id in ids { st.release(&id, json!({})); }
            for (_, w) in st.waits.drain() { let _ = w.tx.send(Msg::Reply("{}".into())); }
        }
        // wakes the accept loop so it sees `closed` and drops the listener
        let _ = TcpStream::connect_timeout(&self.inner.addr, Duration::from_secs(1));
    }
}

/// A closed terminal sends no SessionEnd: forget sessions that went quiet for 30 min.
fn cleanup(hub: Weak<Inner>) {
    loop {
        std::thread::sleep(Duration::from_secs(60));
        let Some(inner) = hub.upgrade() else { return };
        if inner.closed.load(Ordering::SeqCst) { return; }
        let old = now_ms() - 30 * 60_000;
        inner.with(|st, ev| {
            let State { sessions, held, waits, .. } = st;
            let before = sessions.len();
            sessions.retain(|id, s| s.at >= old || held.contains_key(id) || waits.contains_key(id));
            if sessions.len() != before { ev.push(Event::Change); }
        });
    }
}

/// The hub's token (48 hex characters) in dir/hook-token, made on first use.
pub fn load_token(dir: &Path) -> String {
    let file = dir.join("hook-token");
    if let Ok(t) = std::fs::read_to_string(&file) {
        let t = t.trim();
        if t.len() == 48 && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) { return t.into(); }
    }
    let fresh = hex(&random::<24>());
    if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&file, &fresh)) {
        pebble_core::warn!("hub", "could not save the hook token: {e}");
    }
    fresh
}
