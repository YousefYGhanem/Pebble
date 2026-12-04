// DeepSeek Harness has no hooks to install: it writes every session as a log, ~/.dsh/sessions/<project>/<session>/
// session.v4.jsonl.zstd (JSON lines, appended as separate zstd frames; app/main/agents/dsh.ts). Native reads what is
// added and turns its events into the same events as the other agents. Nothing is written there.
use pebble_state::{HookEvent, Json, Tokens, Usage};
use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

const MAGIC: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];
const WEEK_MS: i64 = 7 * 24 * 3600 * 1000;
const POLL: Duration = Duration::from_millis(700);

pub fn sessions_dir() -> PathBuf { crate::config::home().join(".dsh").join("sessions") }
pub fn available() -> bool { sessions_dir().parent().is_some_and(Path::exists) }

fn find(buf: &[u8], from: usize) -> Option<usize> {
    buf.get(from..)?.windows(4).position(|w| w == MAGIC).map(|i| i + from)
}

/// One whole frame at the start of `input`: its text and its length, or None (incomplete or not a frame).
fn frame(input: &[u8]) -> Option<(Vec<u8>, usize)> {
    let mut rest = input;
    let mut d = FrameDecoder::new();
    d.init(&mut rest).ok()?;
    d.decode_blocks(&mut rest, BlockDecodingStrategy::All).ok()?;
    if !d.is_finished() { return None; }
    let mut out = Vec::new();
    d.read_to_end(&mut out).ok()?;
    Some((out, input.len() - rest.len()))
}

/// The JSON events in a stretch of the log, and how far they reach (a frame still being written waits for next time).
pub fn read_frames(buf: &[u8], from: usize) -> (Vec<Value>, usize) {
    let mut events = Vec::new();
    let mut at = find(buf, from);
    while let Some(a) = at {
        let Some((text, len)) = frame(&buf[a..]) else { return (events, a.max(from)) };
        for line in String::from_utf8_lossy(&text).lines() {
            if let Ok(v) = serde_json::from_str::<Value>(line) { events.push(v); }
        }
        at = find(buf, a + len);
    }
    (events, buf.len().max(from))
}

/// One session log: how far it was read, and what its events left to remember.
#[derive(Default, Debug)]
pub struct Log { pub offset: usize, pub id: String, pub cwd: Option<String>, pub answer: String, pub tokens: Vec<(i64, u64)> }

fn text_of(content: &Value) -> String {
    content.as_array().map_or(String::new(), |a| a.iter()
        .filter(|c| c["type"] == "text").filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n").trim().to_string())
}
fn obj(v: &Value) -> Json { v.as_object().cloned().unwrap_or_default() }
fn str_of(v: &Value) -> Option<String> { v.as_str().map(str::to_string) }
fn truthy(v: &Value) -> bool { !matches!(v, Value::Null | Value::Bool(false)) }

/// One session log's events → hook events (the shape the reducer takes), and tokens used.
pub fn to_hook_events(events: &[Value], s: &mut Log) -> Vec<HookEvent> {
    let mut out = Vec::new();
    for ev in events {
        let d = &ev["data"];
        let e = |s: &Log, name: &str| HookEvent { session_id: s.id.clone(), hook_event_name: name.into(), cwd: s.cwd.clone(), ..Default::default() };
        match ev["type"].as_str().unwrap_or("") {
            "session" => {
                if let Some(id) = ev["id"].as_str() { s.id = id.into(); }
                s.cwd = str_of(&ev["cwd"]);
                out.push(e(s, "SessionStart"));
            }
            "user/message" if d["source"]["kind"] == "user" => {
                let prompt = text_of(&d["content"]);
                if !prompt.is_empty() { out.push(HookEvent { prompt: Some(prompt), ..e(s, "UserPromptSubmit") }); }
            }
            "tool/ptc-dispatch-start" => out.push(HookEvent { tool_name: str_of(&d["name"]), tool_input: Some(obj(&d["arguments"])), ..e(s, "PreToolUse") }),
            "tool/call" if d["name"] != "run_code" => {
                let input = match &d["arguments"] { Value::String(t) => serde_json::from_str(t).map(|v| obj(&v)).unwrap_or_default(), v => obj(v) };
                out.push(HookEvent { tool_name: str_of(&d["name"]), tool_input: Some(input), ..e(s, "PreToolUse") });
            }
            "tool/ptc-dispatch" | "tool/result" => {
                let failed = if d["isError"].is_null() { truthy(&d["message"]["isError"]) } else { truthy(&d["isError"]) };
                out.push(e(s, if failed { "PostToolUseFailure" } else { "PostToolUse" }));
            }
            "approval/asked" => out.push(HookEvent { tool_name: str_of(&d["toolName"]), tool_input: Some(Json::new()), ..e(s, "PermissionRequest") }),
            "approval/decided" => out.push(e(s, "PostToolUse")),
            "assistant/message" => {
                let text = text_of(&d["message"]["content"]);
                if !text.is_empty() { s.answer = text; }
                if let Some(n) = d["usage"]["totalTokens"].as_f64() {
                    s.tokens.push((ev["time"].as_f64().map_or_else(pebble_core::time::now_ms, |t| t as i64), n as u64));
                }
            }
            "turn/end" => out.push(if d["reason"]["kind"] == "error" {
                let msg = d["reason"]["error"]["message"].as_str().map_or("Stopped with an error".to_string(), str::to_string);
                HookEvent { error: Some(msg.chars().take(200).collect()), ..e(s, "StopFailure") }
            } else {
                HookEvent { last_assistant_message: Some(s.answer.clone()), ..e(s, "Stop") }
            }),
            _ => {}
        }
    }
    out
}

/// Follows DeepSeek Harness's session logs on a thread until stopped.
pub struct Follower { stop: Arc<AtomicBool>, thread: Option<JoinHandle<()>> }

impl Follower {
    pub fn stop(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

pub fn follow(on_event: impl Fn(HookEvent) + Send + 'static, on_usage: impl Fn(Usage) + Send + 'static) -> Follower {
    follow_dir(sessions_dir(), on_event, on_usage)
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let recent = std::time::SystemTime::now() - Duration::from_millis(WEEK_MS as u64);
    let sub = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    sub(dir).iter().flat_map(|p| sub(p)).map(|s| s.join("session.v4.jsonl.zstd"))
        .filter(|f| std::fs::metadata(f).and_then(|m| m.modified()).is_ok_and(|t| t > recent)).collect()
}

/// What was added to `file` since `log.offset` (from the start when the log was rewritten).
fn read_new(file: &Path, log: &mut Log) -> std::io::Result<Vec<Value>> {
    let mut f = std::fs::File::open(file)?;
    let size = f.metadata()?.len() as usize;
    if size < log.offset { log.offset = 0; }
    f.seek(SeekFrom::Start(log.offset as u64))?;
    let mut buf = Vec::with_capacity(size - log.offset);
    f.take((size - log.offset) as u64).read_to_end(&mut buf)?;
    let (events, next) = read_frames(&buf, 0);
    log.offset += next;
    Ok(events)
}

/// Tokens of the session used last, and of the last 7 days.
fn report(logs: &HashMap<PathBuf, Log>) -> Option<Usage> {
    let since = pebble_core::time::now_ms() - WEEK_MS;
    let week = logs.values().flat_map(|l| &l.tokens).filter(|t| t.0 > since).map(|t| t.1).sum();
    let latest = logs.values().filter(|l| !l.tokens.is_empty()).max_by_key(|l| l.tokens.last().map_or(0, |t| t.0))?;
    Some(Usage { tokens: Some(Tokens { session: latest.tokens.iter().map(|t| t.1).sum(), week }), ..Default::default() })
}

fn follow_dir(dir: PathBuf, on_event: impl Fn(HookEvent) + Send + 'static, on_usage: impl Fn(Usage) + Send + 'static) -> Follower {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let thread = std::thread::spawn(move || {
        let mut logs: HashMap<PathBuf, Log> = HashMap::new();
        let open = |file: &Path| Log { id: format!("dsh-{}", file.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy()), ..Default::default() };
        // what is there already counts for the week's tokens, but is not replayed as live sessions
        for file in files(&dir) {
            let mut log = open(&file);
            if let Ok(events) = read_new(&file, &mut log) { to_hook_events(&events, &mut log); }
            logs.insert(file, log);
        }
        if let Some(u) = report(&logs) { on_usage(u); }
        let mut sizes: HashMap<PathBuf, u64> = HashMap::new();
        while !flag.load(Ordering::Relaxed) {
            std::thread::sleep(POLL);
            let mut changed = false;
            for file in files(&dir) {
                let size = std::fs::metadata(&file).map_or(0, |m| m.len());
                if sizes.insert(file.clone(), size) == Some(size) && logs.contains_key(&file) { continue; }
                let log = logs.entry(file.clone()).or_insert_with(|| open(&file));
                if size as usize == log.offset { continue; }
                match read_new(&file, log) {
                    Ok(events) => { for e in to_hook_events(&events, log) { on_event(e); } changed = true; }
                    Err(e) => pebble_core::log::write("warn", "dsh", &format!("{}: {e}", log.id)),
                }
            }
            if changed && let Some(u) = report(&logs) { on_usage(u); }
        }
    });
    Follower { stop, thread: Some(thread) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use ruzstd::encoding::{CompressionLevel, compress_to_vec};

    /// A DeepSeek Harness log: JSON lines appended as separate zstd frames.
    fn frames(groups: &[Vec<Value>]) -> Vec<u8> {
        groups.iter().flat_map(|g| {
            let text = g.iter().map(|o| o.to_string() + "\n").collect::<String>();
            compress_to_vec(text.as_bytes(), CompressionLevel::Fastest)
        }).collect()
    }

    fn sample() -> Vec<u8> {
        frames(&[
            vec![json!({ "type": "session", "id": "abc", "cwd": "C:\\work\\shop" })],
            vec![json!({ "type": "user/message", "data": { "source": { "kind": "user" }, "content": [{ "type": "text", "text": "fix the cart" }] } }), json!({ "type": "turn/start", "data": { "turn": 1 } })],
            vec![json!({ "type": "tool/call", "data": { "name": "run_code", "arguments": "{}" } }), json!({ "type": "tool/ptc-dispatch-start", "data": { "name": "read", "arguments": { "path": "C:\\work\\shop\\cart.js" } } })],
            vec![json!({ "type": "tool/ptc-dispatch", "data": { "name": "read", "isError": false } }), json!({ "type": "approval/asked", "data": { "toolName": "write" } })],
            vec![json!({ "type": "approval/decided", "data": { "outcome": "allowed-once" } }), json!({ "type": "assistant/message", "time": pebble_core::time::now_ms(), "data": { "message": { "content": [{ "type": "reasoning", "text": "hm" }, { "type": "text", "text": "Fixed the total." }] }, "usage": { "totalTokens": 1200 } } })],
            vec![json!({ "type": "turn/end", "data": { "reason": { "kind": "completed" } } })],
        ])
    }

    #[test]
    fn its_session_log_becomes_hook_events_with_tokens() {
        let log = sample();
        let (events, next) = read_frames(&log, 0);
        assert_eq!(next, log.len());
        let mut s = Log::default();
        let out = to_hook_events(&events, &mut s);
        let names: Vec<_> = out.iter().map(|e| e.hook_event_name.as_str()).collect();
        assert_eq!(names, ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PermissionRequest", "PostToolUse", "Stop"]);
        assert!(out.iter().all(|e| e.session_id == "abc" && e.cwd.as_deref() == Some("C:\\work\\shop")));
        assert_eq!(out[1].prompt.as_deref(), Some("fix the cart"));
        assert_eq!(out[2].tool_name.as_deref(), Some("read"));
        assert_eq!(out[2].tool_input.as_ref().unwrap()["path"], "C:\\work\\shop\\cart.js");
        assert_eq!(out[4].tool_name.as_deref(), Some("write"));
        assert_eq!(out[6].last_assistant_message.as_deref(), Some("Fixed the total."));
        assert_eq!(s.tokens.iter().map(|t| t.1).collect::<Vec<_>>(), [1200]);

        // a frame still being written is left for next time; nothing is read twice
        let (_, cut) = read_frames(&log[..log.len() - 5], 0);
        assert!(cut < log.len());
        let (rest, _) = read_frames(&log, cut);
        assert_eq!(rest.iter().map(|e| e["type"].as_str().unwrap()).collect::<Vec<_>>(), ["turn/end"]);
        // a turn that fails ends the session with its reason
        let (ev, _) = read_frames(&frames(&[vec![json!({ "type": "turn/end", "data": { "reason": { "kind": "error", "error": { "message": "Insufficient Balance" } } } })]]), 0);
        let failed = to_hook_events(&ev, &mut s);
        assert_eq!((failed[0].hook_event_name.as_str(), failed[0].error.as_deref()), ("StopFailure", Some("Insufficient Balance")));
    }

    #[test]
    fn follows_what_is_appended_but_does_not_replay_what_was_there() {
        use std::io::Write;
        use std::sync::mpsc;
        let d = tempfile::tempdir().unwrap();
        let old = d.path().join("shop").join("s1").join("session.v4.jsonl.zstd");
        std::fs::create_dir_all(old.parent().unwrap()).unwrap();
        std::fs::write(&old, sample()).unwrap();
        let (ev_tx, ev_rx) = mpsc::channel();
        let (u_tx, u_rx) = mpsc::channel();
        let f = follow_dir(d.path().to_path_buf(), move |e| { let _ = ev_tx.send(e); }, move |u| { let _ = u_tx.send(u); });
        let u = u_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(u.tokens, Some(Tokens { session: 1200, week: 1200 }));
        // appended: a new turn
        let more = frames(&[vec![json!({ "type": "user/message", "data": { "source": { "kind": "user" }, "content": [{ "type": "text", "text": "and the tax" }] } })]]);
        std::fs::OpenOptions::new().append(true).open(&old).unwrap().write_all(&more).unwrap();
        let e = ev_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((e.hook_event_name.as_str(), e.prompt.as_deref(), e.session_id.as_str()), ("UserPromptSubmit", Some("and the tax"), "abc"));
        // a new session is read from its start
        let new = d.path().join("shop").join("s2").join("session.v4.jsonl.zstd");
        std::fs::create_dir_all(new.parent().unwrap()).unwrap();
        std::fs::write(&new, frames(&[vec![json!({ "type": "session", "id": "new", "cwd": "C:\\x" })]])).unwrap();
        let e = ev_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((e.hook_event_name.as_str(), e.session_id.as_str()), ("SessionStart", "new"));
        f.stop();
        assert!(ev_rx.try_recv().is_err());
    }
}
