// `PebbleNative.exe hook …`, `notify`, `ask` and `mcp` (native/Hooks.cs, Mcp.cs, how native/Program.cs dispatches).
// Hooks are run by agents (JSON on stdin); notify and ask by scripts; mcp by any agent that speaks MCP. They talk to
// the hub with its token, and never block an agent when Pebble Native is not running: every hook failure is a quiet
// exit 0. Native's flags are --hub/--key (Electron's are --port/--token), so neither app's installer takes the other's
// entries for its own.
//
//   hook window --hub P --key T                       SessionStart, UserPromptSubmit: the window that runs this session
//   hook reply --hub P --key T                        Stop: waits for your reply; it goes to stderr with exit 2 (wakes Claude)
//   hook relay --agent A --hub P --key T [--reply continue]   Gemini CLI, Cursor: passes the event on with the agent's pid
//   hook status --hub P --key T [--then-b64 B]        Claude Code's status line (B: your own status line command, base64)
//   [cli] notify "text" [--kind done|error|running] [--title T]
//   [cli] ask "question" [--options A,B] [--title T]  prints your answer (exit 1 when unanswered, 2 when not running)
//   mcp                                               MCP server (stdio, JSON-RPC 2.0): notify, ask_user
use crate::http;
use pebble_win::process;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Runs a command-line command; None when args are not one (the app starts normally).
/// args: the process arguments without the program name.
pub fn run(args: &[String]) -> Option<i32> {
    // a GUI-subsystem exe still has the pipes an agent gives it; with none (a plain console), reads see EOF and
    // writes go nowhere, which is what a hook wants
    let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
    Some(match args.first()?.as_str() {
        "hook" => {
            let mut input = Vec::new();
            let _ = std::io::stdin().read_to_end(&mut input);
            let kind = args.get(1).map_or("", String::as_str);
            hook(kind, &options(args.get(2..).unwrap_or_default()), &String::from_utf8_lossy(&input), &mut out, &mut err)
        }
        "cli" => cli(&args[1..], &pebble_core::store::data_dir(), &mut out, &mut err),
        "notify" | "ask" => cli(args, &pebble_core::store::data_dir(), &mut out, &mut err),
        "mcp" => mcp(std::io::stdin().lock(), out, &pebble_core::store::data_dir()),
        _ => return None,
    })
}

/// "--hub 1 -Title x" → {hub: 1, title: x} (keys lower-case; -X and --x both work).
fn options(args: &[String]) -> HashMap<String, String> {
    let mut o = HashMap::new();
    let mut i = 0;
    while i < args.len() {
        if args[i].starts_with('-') && i + 1 < args.len() {
            o.insert(args[i].trim_start_matches('-').to_lowercase(), args[i + 1].clone());
            i += 1;
        }
        i += 1;
    }
    o
}

fn hook(kind: &str, o: &HashMap<String, String>, input: &str, out: &mut impl Write, err: &mut impl Write) -> i32 {
    let hub = o.get("hub").and_then(|p| p.parse::<u16>().ok()).zip(o.get("key").map(String::as_str));
    match kind {
        "status" => status(input, o, hub, out),
        "relay" => {
            relay(input, o, hub);
            // always what the agent expects back, also when Pebble Native is not running
            let _ = out.write_all(if o.get("reply").is_some_and(|r| r == "continue") { b"{\"continue\":true}\n" } else { b"{}\n" });
            let _ = out.flush();
            0
        }
        "window" | "reply" => {
            let Some((port, key)) = hub else { return 0 };
            let sid = serde_json::from_str::<Value>(input).ok().and_then(|v| v.get("session_id")?.as_str().map(String::from)).filter(|s| !s.is_empty());
            let Some(sid) = sid else { return 0 };
            if kind == "window" { window(port, key, &sid); return 0; }
            // Pebble Native closed, timed out, or you answered in the terminal: nothing to send
            let Ok((200, body)) = http::call(port, key, "GET", &format!("/wait?session={}", http::encode(&sid)), "", Duration::from_secs(1800)) else { return 0 };
            let answer = serde_json::from_str::<Value>(&body).ok().and_then(|v| v.get("reply")?.as_str().map(String::from)).unwrap_or_default();
            if answer.trim().is_empty() { return 0; }
            let _ = writeln!(err, "{answer}");
            let _ = err.flush();
            2
        }
        _ => 0,
    }
}

/// The terminal or editor among this hook's parents, for "jump to terminal".
fn window(port: u16, key: &str, sid: &str) {
    let me = std::process::id();
    let Some((pid, hwnd)) = process::window_of_tree(me, true) else { return };
    let chain: Vec<u32> = process::ancestors(me).into_iter().skip(1).collect();
    let body = json!({ "session_id": sid, "pid": pid, "hwnd": hwnd as i64, "process": process::name_of(pid), "chain": chain });
    let _ = http::call(port, key, "POST", "/window", &body.to_string(), Duration::from_secs(3));
}

fn relay(input: &str, o: &HashMap<String, String>, hub: Option<(u16, &str)>) {
    let (Some((port, key)), Some(agent)) = (hub, o.get("agent")) else { return };
    let Ok(Value::Object(mut body)) = serde_json::from_str::<Value>(input) else { return };
    // the agent (or the shell it started us from)
    if let Some(p) = process::parent_of(std::process::id()) { body.insert("_pid".into(), p.into()); }
    let _ = http::call(port, key, "POST", &format!("/hook?agent={}", http::encode(agent)), &Value::Object(body).to_string(), Duration::from_secs(3));
}

fn status(input: &str, o: &HashMap<String, String>, hub: Option<(u16, &str)>, out: &mut impl Write) -> i32 {
    // your own status line runs at the same time as the report to the hub: the line stays as quick as it was
    let own = o.get("then-b64").and_then(|b| base64(b)).and_then(|c| String::from_utf8(c).ok()).map(|cmd| {
        let input = input.to_string();
        std::thread::spawn(move || run_own(&cmd, &input))
    });
    let mut line = match hub.map(|(p, k)| http::call(p, k, "POST", "/status", input, Duration::from_secs(2))) {
        Some(Ok((200, body))) => body,
        _ => String::new(), // not running: your own line still shows
    };
    if let Some(t) = own { line = t.join().ok().flatten().unwrap_or_default(); }
    let _ = writeln!(out, "{}", line.trim_end());
    let _ = out.flush();
    0
}

/// Your own status line command, given the same JSON on stdin; what it prints.
fn run_own(command: &str, input: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // commands written for bash (~, $VAR, .sh) run in Git Bash, the way Claude Code runs them; others in cmd
    let mut c = if command.contains('~') || command.contains('$') || command.contains(".sh") {
        let mut c = Command::new("bash.exe");
        c.arg("-c").arg(command);
        c
    } else {
        let mut c = Command::new("cmd.exe");
        c.raw_arg(format!("/d /s /c \"{command}\""));
        c
    };
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).creation_flags(CREATE_NO_WINDOW).spawn().ok()?;
    let mut stdin = child.stdin.take()?;
    let input = input.to_string();
    // written on its own thread: a command that prints before it reads must not deadlock with us
    let writer = std::thread::spawn(move || { let _ = stdin.write_all(input.as_bytes()); });
    let output = child.wait_with_output().ok()?;
    let _ = writer.join();
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn base64(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for c in s.trim().trim_end_matches('=').bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => return None };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Pebble Native's port and token (dir: %APPDATA%\Pebble Native); None when it was never started.
fn config(dir: &Path) -> Option<(u16, String)> {
    let token = std::fs::read_to_string(dir.join("hook-token")).ok()?.trim().to_string();
    let port = std::fs::read_to_string(dir.join("settings.json")).ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v["server"]["port"].as_u64())
        .and_then(|p| u16::try_from(p).ok())
        .unwrap_or(pebble_core::settings::DEFAULT_PORT);
    Some((port, token))
}

/// Why a script's call did not go through.
enum Fail { Down, Refused(u16) }

/// The /ask connections of MCP calls still waiting, by request id, and the ids cancelled so far: a cancelled request
/// shuts its connection (even one that opens after the cancel came), so the island takes the question away.
type Waiting = (Vec<(String, std::net::TcpStream)>, Vec<String>);
static WAITING: Mutex<Waiting> = Mutex::new((Vec::new(), Vec::new()));
thread_local! { static REQUEST: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) }; }

fn give_up(key: &str) {
    let mut w = WAITING.lock().unwrap_or_else(|e| e.into_inner());
    for (_, s) in w.0.iter().filter(|(k, _)| k == key) { let _ = s.shutdown(std::net::Shutdown::Both); }
    w.0.retain(|(k, _)| k != key);
    w.1.push(key.to_string());
}

fn post(port: u16, token: &str, path: &str, body: &Value, timeout: Duration) -> Result<String, Fail> {
    let key = REQUEST.with(|r| r.borrow().clone());
    let opened = |s: &std::net::TcpStream| if let (Some(k), Ok(c)) = (&key, s.try_clone()) {
        let mut w = WAITING.lock().unwrap_or_else(|e| e.into_inner());
        if w.1.contains(k) { let _ = c.shutdown(std::net::Shutdown::Both); } else { w.0.push((k.clone(), c)); }
    };
    let r = http::call_with(port, token, "POST", path, &body.to_string(), timeout, opened);
    if let Some(k) = &key { WAITING.lock().unwrap_or_else(|e| e.into_inner()).0.retain(|(x, _)| x != k); }
    match r {
        Ok((200, body)) => Ok(body),
        Ok((code, _)) => Err(Fail::Refused(code)),
        Err(_) => Err(Fail::Down),
    }
}

fn notify(port: u16, token: &str, text: &str, kind: &str, title: &str) -> Result<(), Fail> {
    post(port, token, "/notify", &json!({ "text": text, "kind": kind, "title": title }), Duration::from_secs(5)).map(|_| ())
}

/// Asks in the island and waits up to 10 minutes; None when nobody answered.
fn ask(port: u16, token: &str, question: &str, options: &[String], title: &str) -> Result<Option<String>, Fail> {
    let body = post(port, token, "/ask", &json!({ "question": question, "options": options, "title": title }), Duration::from_secs(600))?;
    Ok(serde_json::from_str::<Value>(&body).ok().and_then(|v| v.get("answer")?.as_str().map(String::from)).filter(|a| !a.is_empty()))
}

fn or<'a>(s: &'a str, default: &'a str) -> &'a str { if s.is_empty() { default } else { s } }

fn cli(args: &[String], dir: &Path, out: &mut impl Write, err: &mut impl Write) -> i32 {
    let (Some(cmd @ ("notify" | "ask")), Some(text)) = (args.first().map(String::as_str), args.get(1)) else {
        let _ = writeln!(out, "usage: PebbleNative notify \"text\" [--kind done|error|running] [--title T]\n       PebbleNative ask \"question\" [--options A,B] [--title T]");
        return 64;
    };
    let o = options(&args[2..]);
    let get = |k: &str| o.get(k).map_or("", String::as_str);
    let Some((port, token)) = config(dir) else {
        let _ = writeln!(err, "Pebble Native is not set up on this PC (start it once).");
        return 2;
    };
    let result = if cmd == "notify" {
        notify(port, &token, text, or(get("kind"), "done"), get("title")).map(|_| 0)
    } else {
        let options: Vec<String> = get("options").split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
        ask(port, &token, text, &options, get("title")).map(|a| match a {
            Some(a) => { let _ = writeln!(out, "{a}"); 0 }
            None => 1,
        })
    };
    match result {
        Ok(code) => code,
        Err(Fail::Down) => { let _ = writeln!(err, "Pebble Native is not running."); 2 }
        Err(Fail::Refused(code)) => { let _ = writeln!(err, "Pebble Native refused it (HTTP {code})."); 1 }
    }
}

// ---------- MCP ----------

const NOT_ANSWERED: &str = "The user did not answer (they may be away). Continue with your best judgement or ask again later.";

fn tools() -> Value {
    json!({ "tools": [
        {
            "name": "notify",
            "description": "Show the user a short message in the Pebble island on their screen (and a Windows notification). Use it when a long task finished or something needs their attention.",
            "inputSchema": { "type": "object", "properties": {
                "text": { "type": "string", "description": "The message, one short sentence" },
                "title": { "type": "string", "description": "Who it is from, e.g. the project name" },
                "kind": { "type": "string", "enum": ["done", "error", "running"] }
            }, "required": ["text"] }
        },
        {
            "name": "ask_user",
            "description": "Ask the user a question in the Pebble island and wait for the answer (up to 10 minutes). Offer options when the answer is a choice.",
            "inputSchema": { "type": "object", "properties": {
                "question": { "type": "string" },
                "options": { "type": "array", "items": { "type": "string" }, "description": "Up to 6 answers to pick from (the user may also type their own)" },
                "title": { "type": "string" }
            }, "required": ["question"] }
        }
    ] })
}

fn send(out: &Mutex<dyn Write + Send>, msg: &Value) {
    let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
    let _ = writeln!(o, "{msg}");
    let _ = o.flush();
}

/// The MCP server: one JSON-RPC message per line on stdin, answers on stdout. Each call runs on its own thread, so a
/// waiting ask_user does not hold up the others.
fn mcp(input: impl BufRead, out: impl Write + Send + 'static, dir: &Path) -> i32 {
    let out: Arc<Mutex<dyn Write + Send>> = Arc::new(Mutex::new(out));
    let mut pending: Vec<std::thread::JoinHandle<()>> = Vec::new();
    for line in input.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() { continue; }
        let Ok(req) = serde_json::from_str::<Value>(&line) else { send(&out, &error(Value::Null, -32700, "parse error")); continue };
        // a notification (e.g. notifications/initialized): no answer; notifications/cancelled stops that call waiting
        let Some(id) = req.get("id").filter(|i| !i.is_null()).cloned() else {
            if req["method"] == "notifications/cancelled" { give_up(&req["params"]["requestId"].to_string()); }
            continue;
        };
        pending.retain(|t| !t.is_finished()); // a long session must not keep every finished call
        let (out, dir) = (out.clone(), dir.to_path_buf());
        pending.push(std::thread::spawn(move || {
            REQUEST.with(|r| *r.borrow_mut() = Some(id.to_string()));
            send(&out, &handle(&req, id, &dir));
        }));
    }
    // the client closed stdin: finish what it asked for first
    for t in pending { let _ = t.join(); }
    0
}

fn handle(req: &Value, id: Value, dir: &Path) -> Value {
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let p = req.get("params").and_then(Value::as_object).cloned().unwrap_or_default();
    match method {
        "initialize" => result(id, json!({
            // a version it speaks, or its newest: never one it does not know
            "protocolVersion": p.get("protocolVersion").and_then(Value::as_str).filter(|v| ["2024-11-05", "2025-03-26", "2025-06-18"].contains(v)).unwrap_or("2025-06-18"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "pebble", "version": env!("CARGO_PKG_VERSION") }
        })),
        "ping" => result(id, json!({})),
        "tools/list" => result(id, tools()),
        "tools/call" => {
            let args = p.get("arguments").and_then(Value::as_object).cloned().unwrap_or_default();
            let (text, is_error) = match call(p.get("name").and_then(Value::as_str).unwrap_or(""), &args, dir) { Ok(t) => (t, false), Err(e) => (e, true) };
            result(id, json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }))
        }
        _ => error(id, -32601, &format!("method not found: {method}")),
    }
}

fn call(tool: &str, a: &Map<String, Value>, dir: &Path) -> Result<String, String> {
    let (port, token) = config(dir).ok_or("Pebble Native is not set up on this PC.")?;
    let s = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("");
    let fail = |f: Fail| match f {
        Fail::Down => "Pebble Native is not running, so the user cannot see this.".to_string(),
        Fail::Refused(code) => format!("Pebble Native refused it (HTTP {code})."),
    };
    match tool {
        "notify" => {
            if s("text").is_empty() { return Err("text is required".into()); }
            notify(port, &token, s("text"), or(s("kind"), "done"), or(s("title"), "Agent")).map_err(fail)?;
            Ok("Shown to the user.".into())
        }
        "ask_user" => {
            if s("question").is_empty() { return Err("question is required".into()); }
            let options: Vec<String> = a.get("options").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).filter(|o| !o.is_empty()).map(String::from).collect();
            Ok(ask(port, &token, s("question"), &options, or(s("title"), "Agent")).map_err(fail)?.unwrap_or_else(|| NOT_ANSWERED.into()))
        }
        _ => Err(format!("unknown tool {tool}")),
    }
}

fn result(id: Value, result: Value) -> Value { json!({ "jsonrpc": "2.0", "id": id, "result": result }) }
fn error(id: Value, code: i32, message: &str) -> Value { json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }) }

/// The commands with their stdin, stdout, stderr and data folder given, for tests.rs.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    pub fn hook(args: &[&str], input: &str) -> (i32, String, String) {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = super::hook(&args[0], &options(&args[1..]), input, &mut out, &mut err);
        (code, String::from_utf8(out).unwrap().trim().into(), String::from_utf8(err).unwrap().trim().into())
    }

    pub fn cli(args: &[&str], dir: &Path) -> (i32, String, String) {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = super::cli(&args, dir, &mut out, &mut err);
        (code, String::from_utf8(out).unwrap().trim().into(), String::from_utf8(err).unwrap().trim().into())
    }

    #[derive(Clone)]
    struct Buf(Arc<Mutex<Vec<u8>>>);
    impl Write for Buf {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.0.lock().unwrap().extend_from_slice(b); Ok(b.len()) }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    pub fn mcp(input: &str, dir: &Path) -> String {
        let buf = Buf(Arc::default());
        super::mcp(input.as_bytes(), buf.clone(), dir);
        String::from_utf8(buf.0.lock().unwrap().clone()).unwrap()
    }

    pub fn base64(s: &str) -> Option<Vec<u8>> { super::base64(s) }
}
