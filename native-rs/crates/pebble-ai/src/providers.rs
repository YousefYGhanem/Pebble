//! Asking each provider for one answer, streamed (app/main/ai/providers.ts). The APIs speak server-sent events; the
//! claude and codex commands run in an empty folder (they get no project to look at) with the prompt on stdin.
use crate::{AiError, Message, Role, text_of, transcript};
use base64::Engine;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

const FREE_URL: &str = "https://text.pollinations.ai/openai";

/// The free service said no: it is limited (one answer at a time, about one a minute per network) or down; with the way out.
fn free_error(status: u16) -> AiError {
    let what = if matches!(status, 402 | 429) { "The free AI gives about one answer a minute. Wait a minute and try again".to_string() }
        else { format!("The free AI has a problem on its side right now ({status}). Try again later") };
    AiError::Provider(format!("{what}, or pick your own Claude, ChatGPT or an API key in Settings → Pip's chat."))
}
const NO_WINDOW: u32 = 0x0800_0000;

/// One question. `key` is the chosen provider's own (never another's); `stop` ends the answer early (not an error).
pub struct Ask<'a> {
    pub provider: &'a str,
    pub model: &'a str,
    pub key: Option<&'a str>,
    pub system: &'a str,
    pub messages: &'a [Message],
    /// the chat folder: the CLIs run in it, and Look's screenshots are in it
    pub sandbox: &'a Path,
    pub stop: &'a AtomicBool,
}

/// Streams one answer into `on_text`; returns when it is complete or stopped. Blocking: call it from a worker.
pub fn ask(a: &Ask, on_text: &mut dyn FnMut(&str)) -> Result<(), AiError> {
    match a.provider {
        "anthropic" => anthropic(a, "https://api.anthropic.com", crate::models::anthropic_limits(a.model, a.key.unwrap_or("")), on_text),
        "openai" => openai_compatible(a, "https://api.openai.com/v1", true, on_text),
        "deepseek" => openai_compatible(a, "https://api.deepseek.com", false, on_text), // text only: it gets the OCR text
        "gemini" => gemini(a, "https://generativelanguage.googleapis.com", on_text),
        "claude-cli" => claude_cli(a, on_text),
        "codex-cli" => codex_cli(a, on_text),
        _ => openai_compatible(a, FREE_URL, false, on_text), // free; text only
    }
}

pub(crate) fn agent(timeout: Option<Duration>) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .user_agent("PebbleNative")
        .timeout_global(timeout)
        .timeout_connect(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .build().into()
}

pub(crate) fn net(e: impl std::fmt::Display) -> AiError { AiError::Network(e.to_string()) }

fn png(a: &Ask, image: &str) -> Result<String, AiError> {
    let bytes = std::fs::read(a.sandbox.join(image)).map_err(|e| AiError::Provider(format!("the screenshot is gone ({e})")))?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

fn role(m: &Message) -> &'static str { if m.role == Role::User { "user" } else { "assistant" } }

/// `limits`: the model's own max_tokens (at most 64k) and whether it takes effort: older models reject either.
pub(crate) fn anthropic_body(a: &Ask, (max_tokens, effort): (u64, bool)) -> Result<Value, AiError> {
    let messages = a.messages.iter().map(|m| Ok(json!({ "role": role(m), "content": match &m.look {
        Some(l) => json!([{ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": png(a, &l.image)? } }, { "type": "text", "text": text_of(m, "") }]),
        None => json!(m.text),
    } }))).collect::<Result<Vec<_>, AiError>>()?;
    let mut body = json!({ "model": a.model, "max_tokens": max_tokens, "system": a.system, "stream": true, "messages": messages });
    if effort { body["output_config"] = json!({ "effort": "low" }); } // chat: quick answers
    Ok(body)
}

pub(crate) fn openai_body(a: &Ask, vision: bool) -> Result<Value, AiError> {
    let mut messages = vec![json!({ "role": "system", "content": a.system })];
    for m in a.messages {
        let content = match &m.look {
            Some(l) if vision => json!([{ "type": "text", "text": text_of(m, "") }, { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{}", png(a, &l.image)?) } }]),
            _ => json!(text_of(m, "")),
        };
        messages.push(json!({ "role": role(m), "content": content }));
    }
    Ok(json!({ "model": a.model, "stream": true, "messages": messages }))
}

pub(crate) fn gemini_body(a: &Ask) -> Result<Value, AiError> {
    let contents = a.messages.iter().map(|m| Ok(json!({ "role": if m.role == Role::User { "user" } else { "model" }, "parts": match &m.look {
        Some(l) => json!([{ "inlineData": { "mimeType": "image/png", "data": png(a, &l.image)? } }, { "text": text_of(m, "") }]),
        None => json!([{ "text": m.text }]),
    } }))).collect::<Result<Vec<_>, AiError>>()?;
    Ok(json!({ "systemInstruction": { "parts": [{ "text": a.system }] }, "contents": contents }))
}

type Response = ureq::http::Response<ureq::Body>;

fn post(url: &str, headers: &[(&str, &str)], body: &Value) -> Result<Response, AiError> {
    let mut req = agent(None).post(url).header("content-type", "application/json");
    for (k, v) in headers { req = req.header(*k, *v); }
    req.send(body.to_string()).map_err(net)
}

/// Server-sent events: calls `on` with each `data:` payload that is JSON, until the end or `stop`.
fn sse(mut res: Response, stop: &AtomicBool, mut on: impl FnMut(Value) -> Result<(), AiError>) -> Result<(), AiError> {
    if !res.status().is_success() {
        let text = res.body_mut().read_to_string().unwrap_or_default();
        return Err(AiError::Provider(format!("{}: {}", res.status().as_u16(), text.chars().take(300).collect::<String>())));
    }
    // lines are read on their own thread, so Stop is seen within 150 ms even while the model thinks or the server is
    // quiet; once stopped, that thread ends with the connection (or at its next line)
    let reader = BufReader::new(res.into_body().into_reader());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new().name("ai-stream".into()).spawn(move || {
        for line in reader.lines() { if tx.send(line).is_err() { return } }
    }).map_err(net)?;
    loop {
        if stop.load(Ordering::Relaxed) { return Ok(()) }
        let line = match rx.recv_timeout(Duration::from_millis(150)) {
            Ok(line) => line.map_err(net)?,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };
        let Some(d) = line.strip_prefix("data:").map(str::trim) else { continue };
        if d.is_empty() || d == "[DONE]" { continue }
        if let Ok(v) = serde_json::from_str(d) { on(v)? }
    }
    Ok(())
}

pub(crate) fn anthropic(a: &Ask, base: &str, limits: (u64, bool), on_text: &mut dyn FnMut(&str)) -> Result<(), AiError> {
    let res = post(&format!("{base}/v1/messages"), &[("x-api-key", a.key.unwrap_or("")), ("anthropic-version", "2023-06-01")], &anthropic_body(a, limits)?)?;
    let mut refused = false;
    sse(res, a.stop, |e| {
        match e["type"].as_str() {
            Some("content_block_delta") => if let Some(t) = e["delta"]["text"].as_str() { on_text(t) },
            Some("message_delta") => refused |= e["delta"]["stop_reason"] == "refusal",
            Some("error") => return Err(AiError::Provider(e["error"]["message"].as_str().unwrap_or("Anthropic failed").into())),
            _ => {}
        }
        Ok(())
    })?;
    if refused { return Err(AiError::Provider("Claude declined to answer this one.".into())) }
    Ok(())
}

pub(crate) fn openai_compatible(a: &Ask, base: &str, vision: bool, on_text: &mut dyn FnMut(&str)) -> Result<(), AiError> {
    let auth = a.key.map(|k| format!("Bearer {k}"));
    let headers: Vec<(&str, &str)> = auth.as_deref().map(|v| ("authorization", v)).into_iter().collect();
    let res = post(&format!("{base}/chat/completions"), &headers, &openai_body(a, vision)?)?;
    if base == FREE_URL && !res.status().is_success() { return Err(free_error(res.status().as_u16())) }
    sse(res, a.stop, |e| { let t = openai_event(&e)?; if !t.is_empty() { on_text(&t) } Ok(()) })
}

/// An error sent inside a 200 stream (rate limits, quotas: the free AI, DeepSeek, OpenRouter), as the error it is.
fn openai_event(e: &Value) -> Result<String, AiError> {
    if !e["error"].is_null() {
        return Err(AiError::Provider(e["error"]["message"].as_str().or(e["error"].as_str()).map_or_else(|| e["error"].to_string(), str::to_string)))
    }
    Ok(e["choices"][0]["delta"]["content"].as_str().unwrap_or("").to_string())
}

/// Gemini's text in one event; a blocked question or answer is an error, not silence.
fn gemini_event(e: &Value) -> Result<String, AiError> {
    if let Some(m) = e["error"]["message"].as_str() { return Err(AiError::Provider(m.into())) }
    if let Some(r) = e["promptFeedback"]["blockReason"].as_str() { return Err(AiError::Provider(format!("Gemini would not answer this ({r})."))) }
    let c = &e["candidates"][0];
    if let Some(r) = c["finishReason"].as_str().filter(|r| ["SAFETY", "BLOCKLIST", "PROHIBITED_CONTENT", "SPII", "RECITATION"].contains(r)) {
        return Err(AiError::Provider(format!("Gemini stopped its answer ({r}).")))
    }
    Ok(c["content"]["parts"].as_array().into_iter().flatten().filter_map(|p| p["text"].as_str()).collect())
}

pub(crate) fn gemini(a: &Ask, base: &str, on_text: &mut dyn FnMut(&str)) -> Result<(), AiError> {
    let model: String = a.model.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let res = post(&format!("{base}/v1beta/models/{model}:streamGenerateContent?alt=sse"), &[("x-goog-api-key", a.key.unwrap_or(""))], &gemini_body(a)?)?;
    sse(res, a.stop, |e| { let t = gemini_event(&e)?; if !t.is_empty() { on_text(&t) } Ok(()) })
}

/// The model name goes on a command line: only what Settings allows.
fn safe_model(model: &str) -> Result<&str, AiError> {
    if model.chars().all(|c| c.is_ascii_alphanumeric() || "_.:/@-".contains(c)) { Ok(model) } else { Err(AiError::Provider("that model name is not allowed".into())) }
}

/// Runs a CLI (through cmd: they are often .cmd shims) in the sandbox with the conversation on stdin, handing each
/// stdout line to `on_line`. A stop kills its whole process tree.
fn run(a: &Ask, cmdline: &str, note: &str, mut on_line: impl FnMut(&str)) -> Result<(), AiError> {
    use std::os::windows::process::CommandExt;
    // shortcut: a `%NAME%` in the data folder's path would be expanded by cmd; Windows user folders rarely hold one
    let mut child = Command::new("cmd.exe").raw_arg(format!("/d /s /c \"{cmdline}\""))
        .current_dir(a.sandbox).env("PEBBLE_CHAT", "1").creation_flags(NO_WINDOW)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn().map_err(|e| AiError::Provider(format!("could not start it ({e})")))?;
    let (mut stdin, stdout, mut stderr) = (child.stdin.take().expect("piped"), child.stdout.take().expect("piped"), child.stderr.take().expect("piped"));
    let prompt = transcript(a.system, a.messages, note);
    let pid = child.id().to_string();
    let done = AtomicBool::new(false);
    let err = std::thread::scope(|s| {
        s.spawn(move || { let _ = stdin.write_all(prompt.as_bytes()); });
        let err = s.spawn(move || { let mut e = String::new(); let _ = stderr.read_to_string(&mut e); e });
        s.spawn(|| while !done.load(Ordering::Relaxed) {
            if a.stop.load(Ordering::Relaxed) {
                let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &pid]).creation_flags(NO_WINDOW).output();
                break
            }
            std::thread::sleep(Duration::from_millis(100));
        });
        for line in BufReader::new(stdout).lines() {
            let Ok(l) = line else { break };
            if !l.trim().is_empty() { on_line(&l) }
        }
        done.store(true, Ordering::Relaxed);
        err.join().unwrap_or_default()
    });
    let status = child.wait().map_err(|e| AiError::Provider(e.to_string()))?;
    if status.success() || a.stop.load(Ordering::Relaxed) { return Ok(()) }
    let cmd = cmdline.split(' ').next().unwrap_or("");
    Err(AiError::cli(cli_error(cmd, status.code(), &err)))
}

/// Why a CLI stopped: its last error line, or that it isn't installed (cmd's 9009, "…is not recognized as…").
fn cli_error(cmd: &str, code: Option<i32>, err: &str) -> String {
    if code == Some(9009) || err.contains("is not recognized as an internal or external command") {
        return format!("The {cmd} command was not found: install it, or pick another provider.")
    }
    err.trim().lines().last().map(str::to_string).unwrap_or_else(|| format!("{cmd} stopped ({})", code.unwrap_or(-1)))
}

fn claude_cli(a: &Ask, on_text: &mut dyn FnMut(&str)) -> Result<(), AiError> {
    // its own settings: Pebble's hooks stay off, or this chat would show up as an agent session
    let settings = a.sandbox.join("pebble-chat-settings.json");
    std::fs::write(&settings, json!({ "disableAllHooks": true, "permissions": { "deny": ["Bash", "Edit", "Write", "NotebookEdit", "WebFetch", "WebSearch"] } }).to_string())
        .map_err(|e| AiError::Provider(e.to_string()))?;
    let mut cmd = format!("claude -p --output-format stream-json --verbose --include-partial-messages --strict-mcp-config --settings \"{}\"", settings.display());
    if !a.model.is_empty() { cmd += &format!(" --model {}", safe_model(a.model)?) }
    let (mut streamed, mut failed) = (false, None);
    let ran = run(a, &cmd, " A screenshot of it is the file {file} in the current folder: look at it.", |l| {
        let Ok(e) = serde_json::from_str::<Value>(l) else { return };
        if e["type"] == "stream_event" && e["event"]["type"] == "content_block_delta" && e["event"]["delta"]["type"] == "text_delta" {
            if let Some(t) = e["event"]["delta"]["text"].as_str() { streamed = true; on_text(t) }
        } else if e["type"] == "result" && e["is_error"] == true {
            // e.g. "Not logged in · Please run /login"
            failed = Some(format!("Claude Code: {}", e["result"].as_str().unwrap_or("failed")));
        } else if e["type"] == "result" && !streamed && let Some(t) = e["result"].as_str() { on_text(t) }
    });
    match failed { Some(f) => Err(AiError::cli(f)), None => ran }
}

fn codex_cli(a: &Ask, on_text: &mut dyn FnMut(&str)) -> Result<(), AiError> {
    // codex exec prints whole messages, not pieces: the answer arrives at once
    let mut cmd = "codex exec --json --sandbox read-only --skip-git-repo-check -c notify=[]".to_string();
    if !a.model.is_empty() { cmd += &format!(" -m {}", safe_model(a.model)?) }
    // the newest window goes along as a picture (its name is look-<digits>.png, made by the app)
    if let Some(l) = a.messages.last().and_then(|m| m.look.as_ref()) { cmd += &format!(" --image \"{}\"", l.image) }
    cmd += " -";
    run(a, &cmd, " A screenshot of it is attached.", |l| {
        let Ok(e) = serde_json::from_str::<Value>(l) else { return };
        let item = if e["item"].is_null() { &e["msg"] } else { &e["item"] };
        if e["type"] == "item.completed" && item["type"] == "agent_message" && let Some(t) = item["text"].as_str() { on_text(t) }
    })
}

#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn the_free_ai_says_what_is_wrong() {
        assert!([402, 429].iter().all(|s| super::free_error(*s).to_string().contains("one answer a minute")));
        assert!(super::free_error(400).to_string().contains("on its side right now (400)"));
    }

    #[test]
    fn an_error_or_a_block_inside_a_200_stream_is_an_error() {
        use serde_json::json;
        assert_eq!(super::openai_event(&json!({ "choices": [{ "delta": { "content": "Hi" } }] })).unwrap(), "Hi");
        assert!(super::openai_event(&json!({ "error": { "message": "Rate limit reached" } })).unwrap_err().to_string().contains("Rate limit reached"));
        assert_eq!(super::gemini_event(&json!({ "candidates": [{ "content": { "parts": [{ "text": "a" }, { "text": "b" }] } }] })).unwrap(), "ab");
        assert!(super::gemini_event(&json!({ "promptFeedback": { "blockReason": "SAFETY" } })).unwrap_err().to_string().contains("would not answer this (SAFETY)"));
        assert!(super::gemini_event(&json!({ "candidates": [{ "finishReason": "PROHIBITED_CONTENT" }] })).is_err());
    }

    #[test]
    fn a_cli_that_is_not_installed_says_so() {
        assert_eq!(super::cli_error("codex", Some(1), "'codex' is not recognized as an internal or external command,\r\noperable program or batch file."), "The codex command was not found: install it, or pick another provider.");
        assert!(super::cli_error("claude", Some(9009), "").contains("claude command was not found"));
        assert_eq!(super::cli_error("claude", Some(1), "warn\nrate limited"), "rate limited");
    }

    use super::*;
    use crate::Look;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;

    /// The real Free AI (Pollinations) answers a short question. Run by hand: cargo test -p pebble-ai -- --ignored
    #[test]
    #[ignore = "network"]
    fn live_free_ai() {
        let stop = AtomicBool::new(false);
        let msgs = [crate::Message::user("Reply with the single word: pebble")];
        let dir = std::env::temp_dir();
        let a = Ask { provider: "free", model: crate::provider("free").model, key: None, system: "You are terse.", messages: &msgs, sandbox: &dir, stop: &stop };
        let mut out = String::new();
        ask(&a, &mut |t| out.push_str(t)).expect("an answer");
        assert!(!out.trim().is_empty(), "streamed text");
        println!("free AI said: {out}");
    }

    /// A one-request HTTP server on this PC: answers `response` and hands back the request it got.
    pub fn serve(response: impl Into<String>) -> (String, mpsc::Receiver<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let response = response.into();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let (s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut head, mut len) = (String::new(), 0);
            loop {
                let mut line = String::new();
                if r.read_line(&mut line).unwrap() == 0 || line == "\r\n" { break }
                if let Some(v) = line.to_lowercase().strip_prefix("content-length:") { len = v.trim().parse().unwrap() }
                head += &line;
            }
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            let _ = tx.send(head + "\r\n" + &String::from_utf8_lossy(&body)); // the test may not want it
            (&s).write_all(response.as_bytes()).unwrap();
        });
        (url, rx)
    }

    pub fn events(lines: &[&str]) -> String {
        format!("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n{}", lines.iter().map(|l| format!("data: {l}\n\n")).collect::<String>())
    }

    fn with_ask<T>(provider: &str, messages: &[Message], dir: &Path, f: impl FnOnce(&Ask) -> T) -> T {
        let stop = AtomicBool::new(false);
        f(&Ask { provider, model: "m/1", key: Some("sk-secret-1"), system: "Be Pip.", messages, sandbox: dir, stop: &stop })
    }

    #[test]
    fn openai_style_answers_stream_in_with_the_key_as_bearer() {
        let (url, req) = serve(events(&[r#"{"choices":[{"delta":{"content":"Hel"}}]}"#, "not json", r#"{"choices":[{"delta":{"content":"lo"}}]}"#, "[DONE]"]));
        let mut out = String::new();
        with_ask("openai", &[Message::user("hi")], Path::new("."), |a| openai_compatible(a, &url, true, &mut |t| out += t)).unwrap();
        assert_eq!(out, "Hello");
        let req = req.recv().unwrap();
        assert!(req.starts_with("POST /chat/completions"));
        assert!(req.to_lowercase().contains("authorization: bearer sk-secret-1"));
        assert!(req.contains(r#""stream":true"#) && req.contains(r#"{"role":"system","content":"Be Pip."}"#));
    }

    #[test]
    fn anthropic_streams_and_a_refusal_or_error_status_is_an_error() {
        let (url, req) = serve(events(&[r#"{"type":"content_block_delta","delta":{"type":"text_delta","text":"Hi"}}"#, r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"}}"#]));
        let mut out = String::new();
        with_ask("anthropic", &[Message::user("hi")], Path::new("."), |a| anthropic(a, &url, (64000, true), &mut |t| out += t)).unwrap();
        assert_eq!(out, "Hi");
        assert!(req.recv().unwrap().contains("x-api-key: sk-secret-1"));

        let (url, _) = serve(events(&[r#"{"type":"message_delta","delta":{"stop_reason":"refusal"}}"#]));
        let r = with_ask("anthropic", &[Message::user("hi")], Path::new("."), |a| anthropic(a, &url, (64000, true), &mut |_| {}));
        assert_eq!(r, Err(AiError::Provider("Claude declined to answer this one.".into())));

        let (url, _) = serve("HTTP/1.1 401 Unauthorized\r\nconnection: close\r\ncontent-length: 11\r\n\r\nbad api key");
        let r = with_ask("anthropic", &[Message::user("hi")], Path::new("."), |a| anthropic(a, &url, (64000, true), &mut |_| {}));
        assert_eq!(r, Err(AiError::Provider("401: bad api key".into())));
    }

    #[test]
    fn gemini_streams_its_parts_and_nothing_listening_is_a_network_error() {
        let (url, req) = serve(events(&[r#"{"candidates":[{"content":{"parts":[{"text":"a"},{"text":"b"}]}}]}"#]));
        let mut out = String::new();
        with_ask("gemini", &[Message::user("hi")], Path::new("."), |a| gemini(a, &url, &mut |t| out += t)).unwrap();
        assert_eq!(out, "ab");
        assert!(req.recv().unwrap().starts_with("POST /v1beta/models/m%2F1:streamGenerateContent?alt=sse"));

        let gone = { let l = TcpListener::bind("127.0.0.1:0").unwrap(); format!("http://{}", l.local_addr().unwrap()) };
        let r = with_ask("gemini", &[Message::user("hi")], Path::new("."), |a| gemini(a, &gone, &mut |_| {}));
        assert!(matches!(r, Err(AiError::Network(_))));
    }

    #[test]
    fn look_sends_the_picture_where_the_model_can_see_and_ocr_text_to_deepseek() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("look-1.png"), b"PNG").unwrap();
        let mut m = Message::user("what is this?");
        m.look = Some(Look { title: "Doc".into(), process: "winword".into(), image: "look-1.png".into(), text: "hello".into() });
        let msgs = [m];
        with_ask("openai", &msgs, dir.path(), |a| {
            let vision = openai_body(a, true).unwrap();
            assert_eq!(vision["messages"][1]["content"][1]["image_url"]["url"], "data:image/png;base64,UE5H");
            let text = openai_body(a, false).unwrap(); // DeepSeek, the free AI
            assert!(text["messages"][1]["content"].as_str().unwrap().contains("Its text, read by OCR:\nhello]"));
            assert_eq!(anthropic_body(a, (64000, true)).unwrap()["messages"][0]["content"][0]["source"]["data"], "UE5H");
            assert_eq!(gemini_body(a).unwrap()["contents"][0]["parts"][0]["inlineData"]["data"], "UE5H");
        });
        let mut gone = msgs[0].clone();
        gone.look.as_mut().unwrap().image = "look-2.png".into();
        assert!(with_ask("openai", &[gone], dir.path(), |a| openai_body(a, true)).is_err());
        assert!(safe_model("gpt-5 & del").is_err() && safe_model("claude-opus-5-5").is_ok());
    }
}
