//! Asking each provider for one answer, streamed (app/main/ai/providers.ts). The APIs speak server-sent events; the
//! claude and codex commands run in an empty folder (they get no project to look at) with the prompt on stdin.
use crate::tool_server::Server;
use crate::{AiError, Message, Role, actions, text_of, transcript};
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

/// So many times may the AI act before it has to answer.
pub const MAX_ROUNDS: usize = 8;

/// Does one of Pip's tools (its name, its input, whether nobody waits for it any more) and says how it went.
pub type UseFn<'a> = dyn Fn(&str, &Value, &(dyn Fn() -> bool + Sync)) -> Result<String, String> + Sync + 'a;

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
    /// what Pip can do (actions.rs), where the provider can
    pub act: Option<&'a UseFn<'a>>,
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
    let mut body = anthropic_body(a, limits)?;
    if a.act.is_some() { body["tools"] = actions::tools("input_schema"); }
    let mut said = false;
    for round in 0.. {
        if round == MAX_ROUNDS && a.act.is_some() { body["tool_choice"] = json!({ "type": "none" }); }
        let res = post(&format!("{base}/v1/messages"), &[("x-api-key", a.key.unwrap_or("")), ("anthropic-version", "2023-06-01")], &body)?;
        let (mut blocks, mut first) = (Blocks::default(), true);
        sse(res, a.stop, |e| {
            if e["type"] == "error" { return Err(AiError::Provider(e["error"]["message"].as_str().unwrap_or("Anthropic failed").into())) }
            if e["type"] == "content_block_delta" && let Some(t) = e["delta"]["text"].as_str() {
                if first && said { on_text("\n\n"); }
                (first, said) = (false, true);
                on_text(t);
            }
            blocks.event(&e);
            Ok(())
        })?;
        if a.stop.load(Ordering::Relaxed) { return Ok(()) }
        if blocks.stop_reason == "refusal" { return Err(AiError::Provider("Claude declined to answer this one.".into())) }
        let Some(act) = a.act.filter(|_| blocks.stop_reason == "tool_use" && round < MAX_ROUNDS) else { return Ok(()) };
        // one after the other: a card may wait for you, and Stop ends the rest
        let mut results = vec![];
        for (b, input) in blocks.uses() {
            let r = match input { Ok(input) => act(b["name"].as_str().unwrap_or(""), &input, &|| false), Err(e) => Err(e) };
            if a.stop.load(Ordering::Relaxed) { return Ok(()) }
            results.push(json!({ "type": "tool_result", "tool_use_id": b["id"], "is_error": r.is_err(), "content": r.unwrap_or_else(|e| e) }));
        }
        let messages = body["messages"].as_array_mut().expect("anthropic_body made it");
        messages.push(json!({ "role": "assistant", "content": blocks.list })); // its thinking goes back unchanged
        messages.push(json!({ "role": "user", "content": results }));
    }
    Ok(())
}

/// Claude's answer put together from its stream: the blocks go back as they came when it wants a tool.
#[derive(Default)]
struct Blocks { list: Vec<Value>, /** a tool's input arrives as pieces of JSON text */ input: Vec<String>, stop_reason: String }

impl Blocks {
    fn event(&mut self, e: &Value) {
        let i = e["index"].as_u64().unwrap_or(0) as usize;
        match e["type"].as_str() {
            Some("content_block_start") => { self.list.push(e["content_block"].clone()); self.input.push(String::new()); }
            Some("content_block_delta") => {
                let Some(b) = self.list.get_mut(i) else { return };
                let d = &e["delta"];
                let mut add = |k: &str| if let Some(s) = d[k].as_str() { b[k] = json!(format!("{}{s}", b[k].as_str().unwrap_or(""))) };
                match d["type"].as_str() {
                    Some("text_delta") => add("text"),
                    Some("thinking_delta") => add("thinking"),
                    Some("signature_delta") => add("signature"),
                    Some("input_json_delta") => self.input[i] += d["partial_json"].as_str().unwrap_or(""),
                    _ => {}
                }
            }
            Some("content_block_stop") => if let (Some(b), Some(s)) = (self.list.get_mut(i), self.input.get(i)) && !s.is_empty() {
                // input that is not JSON is told to the AI (uses), not run
                if let Ok(v) = serde_json::from_str(s) { b["input"] = v; }
            },
            Some("message_delta") => if let Some(r) = e["delta"]["stop_reason"].as_str() { self.stop_reason = r.into() },
            _ => {}
        }
    }

    /// The tools it wants, each with its input or what is wrong with it.
    fn uses(&self) -> Vec<(&Value, Result<Value, String>)> {
        self.list.iter().zip(&self.input).filter(|(b, _)| b["type"] == "tool_use").map(|(b, s)| {
            let input = if s.is_empty() || serde_json::from_str::<Value>(s).is_ok() { Ok(b["input"].clone()) } else { Err("Not done: the input was not valid JSON".to_string()) };
            (b, input)
        }).collect()
    }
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
    let mut cmd = format!("claude -p --output-format stream-json --verbose --include-partial-messages --strict-mcp-config --settings \"{}\" --tools Read", settings.display()); // Read: for the picture of a window you show
    if !a.model.is_empty() { cmd += &format!(" --model {}", safe_model(a.model)?) }
    let no = |e: std::io::Error| AiError::Provider(e.to_string());
    let server = a.act.map(Server::new).transpose().map_err(no)?;
    let config = a.sandbox.join(format!("tools-{}.json", pebble_hub::hex(&pebble_hub::random::<8>())));
    if let Some(s) = &server {
        // timeout: a card may wait for you longer than the minute Claude Code gives a tool by itself
        let timeout = actions::CARD.as_millis() as u64 + 60_000;
        std::fs::write(&config, json!({ "mcpServers": { "pebble": { "type": "http", "url": s.url, "headers": { "Authorization": format!("Bearer {}", s.key) }, "timeout": timeout } } }).to_string()).map_err(no)?;
        cmd += &format!(" --mcp-config \"{}\" --allowedTools mcp__pebble", config.display());
    }
    let (mut streamed, mut failed) = (false, None);
    let line = |l: &str| {
        let Ok(e) = serde_json::from_str::<Value>(l) else { return };
        if e["type"] == "stream_event" && e["event"]["type"] == "content_block_start" && e["event"]["content_block"]["type"] == "text" && streamed {
            on_text("\n\n") // more words after it did something
        } else if e["type"] == "stream_event" && e["event"]["type"] == "content_block_delta" && e["event"]["delta"]["type"] == "text_delta" {
            if let Some(t) = e["event"]["delta"]["text"].as_str() { streamed = true; on_text(t) }
        } else if e["type"] == "result" && e["is_error"] == true {
            // e.g. "Not logged in · Please run /login"
            failed = Some(format!("Claude Code: {}", e["result"].as_str().unwrap_or("failed")));
        } else if e["type"] == "result" && !streamed && let Some(t) = e["result"].as_str() { on_text(t) }
    };
    let ran = std::thread::scope(|sc| {
        if let Some(s) = &server { sc.spawn(|| s.serve(sc)); }
        let ran = run(a, &cmd, " A screenshot of it is the file {file} in the current folder: look at it.", line);
        if let Some(s) = &server { s.close(); }
        ran
    });
    if server.is_some() { let _ = std::fs::remove_file(&config); }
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
        let a = Ask { provider: "free", model: crate::provider("free").model, key: None, system: "You are terse.", messages: &msgs, sandbox: &dir, stop: &stop, act: None };
        let mut out = String::new();
        ask(&a, &mut |t| out.push_str(t)).expect("an answer");
        assert!(!out.trim().is_empty(), "streamed text");
        println!("free AI said: {out}");
    }

    /// A one-request HTTP server on this PC: answers `response` and hands back the request it got.
    pub fn serve(response: impl Into<String>) -> (String, mpsc::Receiver<String>) { serve_each(vec![response.into()]) }

    /// The same for as many requests as there are responses.
    pub fn serve_each(responses: Vec<String>) -> (String, mpsc::Receiver<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || for response in responses {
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
        f(&Ask { provider, model: "m/1", key: Some("sk-secret-1"), system: "Be Pip.", messages, sandbox: dir, stop: &stop, act: None })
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

    const THINKS: [&str; 4] = [r#"{"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":"","signature":""}}"#,
        r#"{"type":"content_block_delta","index":0,"delta":{"type":"signature_delta","signature":"sig"}}"#,
        r#"{"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}}"#,
        r#"{"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":"One moment."}}"#];
    const TOOL_A: [&str; 4] = [r#"{"type":"content_block_start","index":2,"content_block":{"type":"tool_use","id":"a","name":"start_timer","input":{}}}"#,
        r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"{\"seco"}}"#,
        r#"{"type":"content_block_delta","index":2,"delta":{"type":"input_json_delta","partial_json":"nds\":60}"}}"#,
        r#"{"type":"content_block_stop","index":2}"#];
    const TOOL_B: [&str; 3] = [r#"{"type":"content_block_start","index":3,"content_block":{"type":"tool_use","id":"b","name":"start_timer","input":{}}}"#,
        r#"{"type":"content_block_delta","index":3,"delta":{"type":"input_json_delta","partial_json":"{\"sec"}}"#,
        r#"{"type":"content_block_stop","index":3}"#];
    const WANTS: &str = r#"{"type":"message_delta","delta":{"stop_reason":"tool_use"}}"#;

    /// Runs the Anthropic loop against these answers: how it ended, its words, what was used and the requests' bodies.
    fn acting(answers: Vec<String>, stop_after: usize) -> (String, Vec<Value>, Vec<Value>) {
        let (url, req) = serve_each(answers);
        let (stop, used, mut out) = (AtomicBool::new(false), std::sync::Mutex::new(vec![]), String::new());
        let act = |_: &str, i: &Value, _: &(dyn Fn() -> bool + Sync)| {
            let mut u = used.lock().unwrap();
            u.push(i.clone());
            if u.len() == stop_after { stop.store(true, Ordering::Relaxed); }
            Ok("ok".to_string())
        };
        let a = Ask { provider: "anthropic", model: "m", key: None, system: "", messages: &[Message::user("x")], sandbox: Path::new("."), stop: &stop, act: Some(&act) };
        anthropic(&a, &url, (1000, true), &mut |t| out += t).unwrap();
        let bodies = req.try_iter().map(|r| serde_json::from_str(r.split_once("\r\n\r\n").unwrap().1).unwrap()).collect();
        (out, used.into_inner().unwrap(), bodies)
    }

    #[test]
    fn the_loop_two_at_once_results_in_one_message_thinking_back_unchanged() {
        let first = events(&[&THINKS[..], &TOOL_A[..], &TOOL_B[..], &[WANTS]].concat());
        let last = events(&[r#"{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Done."}}"#, r#"{"type":"message_delta","delta":{"stop_reason":"end_turn"}}"#]);
        let (out, used, bodies) = acting(vec![first, last], 0);
        assert_eq!(out, "One moment.\n\nDone.");
        assert_eq!(used, [json!({ "seconds": 60 })], "a cut-off input is told to the AI, never run");
        assert_eq!(bodies[0]["tools"][1]["name"], "start_timer");
        let m = &bodies[1]["messages"];
        assert_eq!(m[1]["content"][0], json!({ "type": "thinking", "thinking": "", "signature": "sig" }));
        assert_eq!(m[1]["content"][2]["input"], json!({ "seconds": 60 }));
        assert_eq!(m[2]["content"][0], json!({ "type": "tool_result", "tool_use_id": "a", "is_error": false, "content": "ok" }));
        assert_eq!((m[2]["content"][1]["tool_use_id"].as_str(), m[2]["content"][1]["is_error"].as_bool()), (Some("b"), Some(true)));
    }

    #[test]
    fn the_loop_ends_after_8_rounds_on_stop_and_never_runs_a_cut_off_call() {
        let again = || events(&[&THINKS[..], &TOOL_A[..], &[WANTS]].concat());
        let (_, used, bodies) = acting(vec![again(); MAX_ROUNDS + 1], 0);
        assert_eq!((used.len(), bodies.len()), (MAX_ROUNDS, MAX_ROUNDS + 1));
        assert!(bodies[MAX_ROUNDS - 1]["tool_choice"].is_null() && bodies[MAX_ROUNDS]["tool_choice"]["type"] == "none");
        let (_, used, bodies) = acting(vec![again(), again()], 1);
        assert_eq!((used.len(), bodies.len()), (1, 1));
        let cut = events(&[&THINKS[..], &TOOL_A[..], &[r#"{"type":"message_delta","delta":{"stop_reason":"max_tokens"}}"#]].concat());
        assert_eq!(acting(vec![cut], 0).1.len(), 0);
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
