// tests/hub.test.ts, tests/relay-mcp.test.ts and the commands' part of tests/hook-scripts.test.ts, against a real hub
// on a free port, over HTTP.
use crate::cli::testing;
use crate::*;
use pebble_state::{Choice, Status};
use std::collections::BTreeMap;
use std::io::Write;
use std::sync::mpsc::Receiver;
use std::thread::{self, JoinHandle};

const TOKEN: &str = "cccccccccccccccccccccccccccccccccccccccccccccccc";
const SECOND: Duration = Duration::from_secs(1);

/// Nothing listens here (a free port could be taken by another test's hub meanwhile, with the same token).
const DEAD_PORT: u16 = 1;
fn free_port() -> u16 { TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port() }

struct T { hub: Hub, port: u16, events: Receiver<Event> }

impl Drop for T { fn drop(&mut self) { self.hub.close(); } }

fn start(answer_permissions: bool) -> T {
    let port = free_port();
    let (tx, events) = mpsc::channel();
    let tx = Mutex::new(tx);
    let hub = Hub::start(port, TOKEN.into(), Options { answer_permissions: Box::new(move || answer_permissions) }, move |e| { let _ = tx.lock().unwrap().send(e); }).unwrap();
    T { hub, port, events }
}

impl T {
    fn post(&self, path: &str, body: Value) -> (u16, String) { http::call(self.port, TOKEN, "POST", path, &body.to_string(), 5 * SECOND).unwrap() }
    fn post_later(&self, path: &str, body: Value) -> JoinHandle<(u16, String)> {
        let (port, path) = (self.port, path.to_string());
        thread::spawn(move || http::call(port, TOKEN, "POST", &path, &body.to_string(), 20 * SECOND).unwrap())
    }
    fn wait_later(&self, id: &str) -> JoinHandle<(u16, String)> {
        let (port, path) = (self.port, format!("/wait?session={id}"));
        thread::spawn(move || http::call(port, TOKEN, "GET", &path, "", 20 * SECOND).unwrap())
    }
    fn asked(&self) -> String {
        loop {
            if let Event::Question(id) = self.events.recv_timeout(5 * SECOND).expect("a question") { return id; }
        }
    }
    fn until(&self, what: impl Fn(&Hub) -> bool) {
        for _ in 0..200 { if what(&self.hub) { return; } thread::sleep(Duration::from_millis(25)); }
        panic!("timed out");
    }
    fn s(&self, id: &str) -> Session { self.hub.session(id).unwrap_or_else(|| panic!("no session {id}")) }
}

fn json_of(r: (u16, String)) -> Value { assert_eq!(r.0, 200); serde_json::from_str(&r.1).unwrap() }

fn raw(port: u16, request: &str) -> String {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.write_all(request.as_bytes()).unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out
}

#[test]
fn rejects_a_wrong_token_and_bad_bodies() {
    let t = start(true);
    let wrong = http::call(t.port, &"d".repeat(48), "POST", "/hook", r#"{"session_id":"x","hook_event_name":"Stop"}"#, SECOND).unwrap();
    assert_eq!(wrong.0, 403);
    assert_eq!(raw(t.port, "GET /wait?session=x HTTP/1.1\r\n\r\n").split(' ').nth(1), Some("403"));
    assert_eq!(t.post("/hook", json!({ "nope": 1 })).0, 400);
    assert_eq!(t.post("/hook?agent=nobody", json!({ "session_id": "x", "hook_event_name": "Stop" })).0, 400);
    assert_eq!(http::call(t.port, TOKEN, "POST", "/hook", "not json", SECOND).unwrap().0, 400);
    assert_eq!(t.post("/nowhere", json!({})).0, 404);
    // malformed HTTP, a body over 8 MB, chunked: 400, and the server goes on
    for bad in ["garbage\r\n\r\n", "POST /hook HTTP/1.1\r\nContent-Length: 9000000\r\n\r\n", "POST /hook HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n", "POST /hook HTTP/1.1\r\nContent-Length: -1\r\n\r\n"] {
        assert!(raw(t.port, bad).starts_with("HTTP/1.1 400"), "{bad}");
    }
    assert!(raw(t.port, &format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(20_000))).starts_with("HTTP/1.1 400"));
    assert_eq!(t.post("/notify", json!({ "text": "still up" })).0, 200);
}

#[test]
fn a_permission_is_held_until_the_island_answers() {
    let t = start(true);
    let reply = t.post_later("/hook", json!({ "session_id": "s", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "ls" }, "permission_suggestions": [{ "type": "addRules" }] }));
    assert_eq!(t.asked(), "s");
    assert!(matches!(t.s("s").ask, Some(Ask::Permission { can_always: true, .. })));
    assert!(t.hub.answer("s", &Answer::Permission { choice: Choice::Always }));
    assert_eq!(json_of(reply.join().unwrap()), json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": { "behavior": "allow", "updatedPermissions": [{ "type": "addRules" }] } } }));
    assert_eq!(t.s("s").status, Status::Running);
    assert!(t.s("s").ask.is_none());
}

#[test]
fn ask_user_question_is_answered_with_the_questions_echoed_back_plus_the_answers() {
    let t = start(true);
    let input = json!({ "questions": [{ "question": "Which?", "header": "Pick", "options": [{ "label": "A" }, { "label": "B" }], "multiSelect": false }] });
    let reply = t.post_later("/hook", json!({ "session_id": "q", "hook_event_name": "PermissionRequest", "tool_name": "AskUserQuestion", "tool_input": input }));
    t.asked();
    assert!(matches!(t.s("q").ask, Some(Ask::Question { .. })));
    t.hub.answer("q", &Answer::Question { answers: BTreeMap::from([("Which?".into(), "B".into())]) });
    let mut expected = input.clone();
    expected["answers"] = json!({ "Which?": "B" });
    assert_eq!(json_of(reply.join().unwrap())["hookSpecificOutput"]["decision"], json!({ "behavior": "allow", "updatedInput": expected }));
}

#[test]
fn a_plan_sent_back_carries_your_feedback_approving_echoes_the_plan() {
    let t = start(true);
    let plan = json!({ "session_id": "p", "hook_event_name": "PermissionRequest", "tool_name": "ExitPlanMode", "tool_input": { "plan": "# Plan" } });
    let reply = t.post_later("/hook", plan.clone());
    t.asked();
    t.hub.answer("p", &Answer::Plan { approve: false, feedback: Some("use Mollie".into()) });
    assert_eq!(json_of(reply.join().unwrap())["hookSpecificOutput"]["decision"], json!({ "behavior": "deny", "message": "use Mollie" }));
    let reply = t.post_later("/hook", plan);
    t.asked();
    t.hub.answer("p", &Answer::Plan { approve: true, feedback: None });
    assert_eq!(json_of(reply.join().unwrap())["hookSpecificOutput"]["decision"], json!({ "behavior": "allow", "updatedInput": { "plan": "# Plan" } }));
}

#[test]
fn answered_in_the_terminal_the_next_event_releases_the_held_request_with_no_decision() {
    let t = start(true);
    let reply = t.post_later("/hook", json!({ "session_id": "t", "hook_event_name": "PermissionRequest", "tool_name": "Bash" }));
    t.asked();
    t.post("/hook", json!({ "session_id": "t", "hook_event_name": "PostToolUse", "tool_name": "Bash" }));
    assert_eq!(json_of(reply.join().unwrap()), json!({}));
    assert!(!t.hub.answer("t", &Answer::Permission { choice: Choice::Allow }));
}

#[test]
fn the_terminal_closing_the_hook_clears_the_ask() {
    let t = start(true);
    let body = json!({ "session_id": "k", "hook_event_name": "PermissionRequest", "tool_name": "Bash" }).to_string();
    let mut s = TcpStream::connect(("127.0.0.1", t.port)).unwrap();
    write!(s, "POST /hook HTTP/1.1\r\n{TOKEN_HEADER}: {TOKEN}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    t.asked();
    assert!(t.s("k").ask.is_some());
    drop(s); // the agent killed its hook process
    t.until(|h| h.session("k").is_some_and(|s| s.ask.is_none()));
    assert!(!t.hub.answer("k", &Answer::Permission { choice: Choice::Allow }));
}

#[test]
fn with_answering_off_a_permission_gets_no_decision_right_away() {
    let t = start(false);
    assert_eq!(json_of(t.post("/hook", json!({ "session_id": "s", "hook_event_name": "PermissionRequest", "tool_name": "Bash" }))), json!({}));
    assert_eq!(t.s("s").status, Status::Question);
}

#[test]
fn reply_the_stop_hook_waits_your_text_wakes_it_typing_in_the_terminal_ends_the_wait() {
    let t = start(true);
    t.post("/hook", json!({ "session_id": "r", "hook_event_name": "Stop", "last_assistant_message": "All done." }));
    assert_eq!(t.s("r").message.as_deref(), Some("All done."));
    let wait = t.wait_later("r");
    t.until(|h| h.session("r").is_some_and(|s| s.replyable));
    assert!(t.hub.reply("r", "now add tests", false));
    assert_eq!(json_of(wait.join().unwrap()), json!({ "reply": "now add tests" }));
    assert_eq!(t.s("r").status, Status::Running);

    let wait = t.wait_later("r");
    t.until(|h| h.waiting("r"));
    t.post("/hook", json!({ "session_id": "r", "hook_event_name": "UserPromptSubmit", "prompt": "typed here" }));
    assert_eq!(json_of(wait.join().unwrap()), json!({}));
    assert!(!t.s("r").replyable);
}

#[test]
fn reply_typed_into_the_terminal_by_pebble_the_stop_hook_lets_go_with_nothing() {
    let t = start(true);
    t.post("/hook", json!({ "session_id": "y", "hook_event_name": "Stop", "last_assistant_message": "Shall I start?" }));
    let wait = t.wait_later("y");
    t.until(|h| h.waiting("y"));
    assert!(t.hub.reply("y", "yes, start it", true));
    assert_eq!(json_of(wait.join().unwrap()), json!({ "reply": "" }));
    let s = t.s("y");
    assert_eq!((s.status, s.prompt.as_deref()), (Status::Running, Some("yes, start it")));
    assert!(!t.hub.waiting("y"));
}

#[test]
fn status_line_usage_for_the_ring_model_and_context_per_session_and_the_line_to_print() {
    let t = start(true);
    t.post("/hook", json!({ "session_id": "u", "hook_event_name": "UserPromptSubmit", "prompt": "x" }));
    let r = t.post("/status", json!({ "session_id": "u", "model": { "display_name": "Opus" }, "context_window": { "used_percentage": 41.6 }, "cost": { "total_cost_usd": 1.5 }, "rate_limits": { "five_hour": { "used_percentage": 23, "resets_at": 1800000000 }, "seven_day": { "used_percentage": 61, "resets_at": 1800500000 } } }));
    assert_eq!(r.1, "Opus · ctx 42% · 5h 23%");
    let usage = t.hub.usage().into_iter().find(|(a, _)| *a == Agent::Claude).unwrap().1;
    assert_eq!(usage.five_hour, Some(Window { used: 23.0, resets_at: 1800000000000 }));
    let s = t.s("u");
    assert_eq!((s.model.as_deref(), s.context), (Some("Opus"), Some(41.6)));
    assert!(t.events.try_iter().any(|e| matches!(e, Event::Cost(Agent::Claude, id, usd) if id == "u" && usd == 1.5)));
}

#[test]
fn ask_waits_for_your_answer_notify_shows_a_message() {
    let t = start(true);
    let reply = t.post_later("/ask", json!({ "question": "Ship it?", "options": ["Yes", "No"], "title": "Deploy" }));
    let id = t.asked();
    let s = t.s(&id);
    assert_eq!((s.agent, s.project.as_str(), s.status), (Agent::Cli, "Deploy", Status::Question));
    t.hub.answer(&id, &Answer::Question { answers: BTreeMap::from([("Ship it?".into(), "Yes".into())]) });
    assert_eq!(json_of(reply.join().unwrap()), json!({ "answer": "Yes" }));
    assert!(t.hub.session(&id).is_none());

    assert_eq!(t.post("/notify", json!({ "text": "Build done", "title": "CI" })).0, 200);
    let notified = t.events.try_iter().find_map(|e| match e { Event::Notify { title, body, .. } => Some((title, body)), _ => None });
    assert_eq!(notified, Some(("CI".into(), "Build done".into())));
    let s = t.s("cli:CI");
    assert_eq!((s.status, s.detail.as_str()), (Status::Done, "Build done"));
}

#[test]
fn the_window_that_runs_a_session_is_remembered_for_jump_to_terminal() {
    let t = start(true);
    t.post("/window", json!({ "session_id": "w", "pid": 4242 }));
    assert_eq!(t.s("w").window_pid, Some(4242));
    t.post("/hook", json!({ "session_id": "w", "hook_event_name": "UserPromptSubmit", "prompt": "hi", "cwd": "C:\\code\\app" }));
    let s = t.s("w");
    assert_eq!((s.window_pid, s.project.as_str()), (Some(4242), "app"));
}

#[test]
fn close_releases_what_is_held() {
    let t = start(true);
    let reply = t.post_later("/hook", json!({ "session_id": "c", "hook_event_name": "PermissionRequest", "tool_name": "Bash" }));
    t.asked();
    t.hub.close();
    assert_eq!(json_of(reply.join().unwrap()), json!({}));
}

#[test]
fn load_token_makes_one_and_keeps_it() {
    let dir = temp("token");
    let a = load_token(&dir);
    assert!(a.len() == 48 && a.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(load_token(&dir), a);
    assert_ne!(hex(&random::<24>()), a);
}

#[test]
fn find_line_finds_the_diff() {
    let dir = temp("findline");
    let f = dir.join("a.txt");
    std::fs::write(&f, "one\r\ntwo\r\nthree\r\n").unwrap();
    let f = f.to_str().unwrap();
    assert_eq!((find_line(f, "three"), find_line(f, "two\nthree"), find_line(f, "nope"), find_line("C:\\no\\such", "x")), (3, 2, 1, 1));
}

// ---------- the commands (relay-mcp.test.ts, hook-scripts.test.ts) ----------

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pebble-hub-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A data folder as Pebble Native leaves it: the token and settings.json's server.port.
fn data_dir(t: &T, name: &str) -> std::path::PathBuf {
    let dir = temp(name);
    std::fs::write(dir.join("hook-token"), TOKEN).unwrap();
    std::fs::write(dir.join("settings.json"), json!({ "server": { "port": t.port } }).to_string()).unwrap();
    dir
}

fn args(t: &T, kind: &str, extra: &[&str]) -> Vec<String> {
    let mut a = vec![kind.to_string(), "--hub".into(), t.port.to_string(), "--key".into(), TOKEN.into()];
    a.extend(extra.iter().map(|s| s.to_string()));
    a
}

fn hook(a: &[String], input: Value) -> (i32, String, String) {
    testing::hook(&a.iter().map(String::as_str).collect::<Vec<_>>(), &input.to_string())
}

#[test]
fn relay_a_gemini_event_reaches_the_hub_with_the_agents_pid_and_prints_braces() {
    let t = start(true);
    let r = hook(&args(&t, "relay", &["--agent", "gemini"]), json!({ "session_id": "gem", "cwd": "C:/code/site", "hook_event_name": "BeforeAgent", "prompt": "build the page" }));
    assert_eq!((r.0, r.1.as_str()), (0, "{}"));
    let s = t.s("gem");
    assert_eq!((s.agent, s.status, s.prompt.as_deref(), s.project.as_str()), (Agent::Gemini, Status::Running, Some("build the page"), "site"));
    let pid = t.events.try_iter().find_map(|e| match e { Event::Pid(id, p) => Some((id, p)), _ => None }).unwrap();
    assert_eq!(pid.0, "gem");
    assert!(pid.1 > 0);
}

#[test]
fn relay_cursor_always_gets_continue_also_with_pebble_off() {
    let t = start(true);
    let body = json!({ "conversation_id": "cur", "hook_event_name": "beforeSubmitPrompt", "prompt": "hi", "workspace_roots": ["C:/code/app"] });
    assert_eq!(hook(&args(&t, "relay", &["--agent", "cursor", "--reply", "continue"]), body.clone()).1, r#"{"continue":true}"#);
    let s = t.s("cur");
    assert_eq!((s.agent, s.project.as_str()), (Agent::Cursor, "app"));
    // the installers write --agent after --hub/--key; any order works
    let off = ["relay", "--agent", "cursor", "--hub", &DEAD_PORT.to_string(), "--key", TOKEN, "--reply", "continue"].map(String::from);
    let started = Instant::now();
    assert_eq!(hook(&off, body), (0, r#"{"continue":true}"#.into(), String::new()));
    assert!(started.elapsed() < 5 * SECOND);
}

#[test]
fn mcp_initialize_list_tools_notify_and_ask_user() {
    let t = start(true);
    let dir = data_dir(&t, "mcp");
    let lines = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "notify", "arguments": { "text": "Migration done", "title": "db" } } }),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "ask_user", "arguments": { "question": "Drop the old table?", "options": ["Yes", "No"] } } }),
        json!({ "jsonrpc": "2.0", "id": 5, "method": "nope" }),
    ].map(|l| l.to_string()).join("\n") + "\nnot json\n";
    let run = thread::spawn(move || testing::mcp(&lines, &dir));
    let id = t.asked();
    // notify and ask_user run side by side: the notification may land just after the question
    t.until(|h| h.session("cli:db").is_some());
    assert_eq!(t.s("cli:db").detail, "Migration done");
    t.hub.answer(&id, &Answer::Question { answers: BTreeMap::from([("Drop the old table?".into(), "No".into())]) });
    let out = run.join().unwrap();
    let replies: HashMap<String, Value> = out.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()).map(|r| (r["id"].to_string(), r)).collect();
    assert_eq!(replies["1"]["result"]["serverInfo"]["name"], "pebble");
    assert_eq!(replies["2"]["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect::<Vec<_>>(), ["notify", "ask_user"]);
    assert_eq!(replies["3"]["result"], json!({ "isError": false, "content": [{ "type": "text", "text": "Shown to the user." }] }));
    assert_eq!(replies["4"]["result"]["content"][0]["text"], "No");
    assert_eq!(replies["5"]["error"]["code"], -32601);
    assert_eq!(replies["null"]["error"]["code"], -32700);
}

#[test]
fn mcp_a_cancelled_ask_user_stops_waiting() {
    let t = start(true);
    let dir = data_dir(&t, "mcp-cancel");
    let lines = [
        json!({ "jsonrpc": "2.0", "id": "c1", "method": "tools/call", "params": { "name": "ask_user", "arguments": { "question": "Still there?" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": "c1" } }),
    ].map(|l| l.to_string()).join("\n");
    // without the cancel this waits the full 10 minutes for an answer nobody gives
    let out = testing::mcp(&lines, &dir);
    assert!(!out.contains("\"text\":\"No\""));
}

#[test]
fn hook_reply_your_reply_comes_out_on_stderr_with_exit_2() {
    let t = start(true);
    let a = args(&t, "reply", &[]);
    let r = thread::spawn(move || hook(&a, json!({ "session_id": "rp", "hook_event_name": "Stop" })));
    t.until(|h| h.waiting("rp"));
    assert!(t.hub.reply("rp", "add tests — and ünïcode ✓", false));
    assert_eq!(r.join().unwrap(), (2, String::new(), "add tests — and ünïcode ✓".into()));
}

#[test]
fn hook_reply_exit_0_when_you_typed_in_the_terminal_instead() {
    let t = start(true);
    let a = args(&t, "reply", &[]);
    let r = thread::spawn(move || hook(&a, json!({ "session_id": "rt", "hook_event_name": "Stop" })));
    t.until(|h| h.waiting("rt"));
    t.post("/hook", json!({ "session_id": "rt", "hook_event_name": "UserPromptSubmit", "prompt": "x" }));
    assert_eq!(r.join().unwrap().0, 0);
}

#[test]
fn hook_reply_exit_0_straight_away_when_pebble_is_not_running() {
    let started = Instant::now();
    let a = ["reply", "--hub", &DEAD_PORT.to_string(), "--key", TOKEN].map(String::from);
    assert_eq!(hook(&a, json!({ "session_id": "x" })).0, 0);
    assert!(started.elapsed() < 5 * SECOND);
    // no flags, no JSON: still a quiet 0
    assert_eq!(testing::hook(&["reply"], "not json").0, 0);
    assert_eq!(testing::hook(&["window"], "").0, 0);
}

#[test]
fn hook_window_reports_a_live_parent_process_that_has_a_window() {
    let t = start(true);
    let started = Instant::now();
    assert_eq!(hook(&args(&t, "window", &[]), json!({ "session_id": "win", "hook_event_name": "UserPromptSubmit" })).0, 0);
    assert!(started.elapsed() < 3 * SECOND);
    // headless CI may have no window among the parents
    if let Some(pid) = t.hub.session("win").and_then(|s| s.window_pid) { assert!(pebble_win::process::name_of(pid).is_some()); }
}

#[test]
fn the_status_line_command_prints_the_line_and_feeds_the_usage_ring() {
    let t = start(true);
    let r = hook(&args(&t, "status", &[]), json!({ "model": { "display_name": "Opus" }, "rate_limits": { "five_hour": { "used_percentage": 12, "resets_at": 1 } } }));
    assert_eq!(r.1, "Opus · 5h 12%");
    assert_eq!(t.hub.usage().into_iter().find(|(a, _)| *a == Agent::Claude).unwrap().1.five_hour.map(|w| w.used), Some(12.0));
    // with your own status line (base64 of `echo mine`), that is what shows
    assert_eq!(testing::base64("ZWNobyBtaW5l").as_deref(), Some(&b"echo mine"[..]));
    assert_eq!(hook(&args(&t, "status", &["--then-b64", "ZWNobyBtaW5l"]), json!({})).1, "mine");
    // not running and no own line: an empty line, exit 0
    assert_eq!(hook(&["status", "--hub", &DEAD_PORT.to_string(), "--key", TOKEN].map(String::from), json!({})), (0, String::new(), String::new()));
}

#[test]
fn cli_notify_and_ask_waits_for_the_answer() {
    let t = start(true);
    let dir = data_dir(&t, "cli");
    assert_eq!(testing::cli(&["notify", "Build done", "--title", "CI"], &dir).0, 0);
    assert_eq!(t.s("cli:CI").detail, "Build done");

    let d = dir.clone();
    let r = thread::spawn(move || testing::cli(&["ask", "Ship it?", "-Options", "Yes,No"], &d));
    let id = t.asked();
    match t.s(&id).ask {
        Some(Ask::Question { questions, .. }) => {
            assert_eq!(questions[0].question, "Ship it?");
            assert_eq!(questions[0].options.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(), ["Yes", "No"]);
        }
        other => panic!("{other:?}"),
    }
    t.hub.answer(&id, &Answer::Question { answers: BTreeMap::from([("Ship it?".into(), "Yes".into())]) });
    assert_eq!(r.join().unwrap(), (0, "Yes".into(), String::new()));

    // not set up, not running, no arguments
    assert_eq!(testing::cli(&["notify", "x"], &temp("cli-empty")).0, 2);
    std::fs::write(dir.join("settings.json"), json!({ "server": { "port": DEAD_PORT } }).to_string()).unwrap();
    assert_eq!(testing::cli(&["notify", "x"], &dir), (2, String::new(), "Pebble Native is not running.".into()));
    assert_eq!(testing::cli(&["notify"], &dir).0, 64);
}

#[test]
fn another_tool_that_ends_meanwhile_leaves_the_question_open_the_asked_one_closes_it() {
    let t = start(true);
    let hook = |name: &str, tool: &str, input: Value| json!({ "session_id": "s", "hook_event_name": name, "tool_name": tool, "tool_input": input });
    let input = json!({ "questions": [{ "question": "Which?", "options": [{ "label": "A" }] }] });
    let reply = t.post_later("/hook", hook("PermissionRequest", "AskUserQuestion", input.clone()));
    t.asked();
    t.post("/hook", hook("PreToolUse", "Read", json!({ "file_path": "a" })));
    t.post("/hook", hook("PostToolUse", "Read", json!({ "file_path": "a" })));
    assert!(t.s("s").ask.is_some() && t.s("s").status == Status::Question && t.s("s").detail.contains("AskUserQuestion"));
    let mut answered = input;
    answered["answers"] = json!({ "Which?": "A" });
    t.post("/hook", hook("PostToolUse", "AskUserQuestion", answered));
    assert_eq!(json_of(reply.join().unwrap()), json!({}));
    assert!(t.s("s").ask.is_none());
    // a permission: the same tool with another input is not the one that was asked
    let reply = t.post_later("/hook", hook("PermissionRequest", "Bash", json!({ "command": "b" })));
    t.asked();
    t.post("/hook", hook("PostToolUse", "Bash", json!({ "command": "a" })));
    assert!(t.s("s").ask.is_some());
    t.post("/hook", hook("PostToolUse", "Bash", json!({ "command": "b" })));
    assert_eq!(json_of(reply.join().unwrap()), json!({}));
}

#[test]
fn a_script_question_nobody_answered_goes_away_with_its_wait() {
    let t = start(true);
    let Reply::Hold(p) = t.hub.inner.ask(json!({ "question": "Ship?" }).as_object().unwrap()) else { panic!("held") };
    assert!(t.hub.inner.gone(&p));
    assert!(t.hub.sessions().is_empty());
}
