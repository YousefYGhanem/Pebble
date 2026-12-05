// The extension's protocol, reply de-duplication, the chat → session mapping (tests/chatapps.test.ts), and the server
// end to end over 127.0.0.1 with a fake extension. UI Automation is not run here.
use crate::*;
use pebble_state::{Agent, Status};
use std::sync::mpsc::{self, Receiver};

const KEY: &str = "abcdEFGH1234-_xy";

fn bridge() -> (Bridge, Receiver<Event>) {
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    (Bridge::new(KEY.into(), move |e| { let _ = tx.lock().unwrap().send(e); }), rx)
}

fn post(b: &Bridge, body: Value) -> (u16, Value) {
    let (status, text) = b.handle_ext(KEY, body.to_string().as_bytes());
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

fn up(app: &str, streaming: bool, answer: &str) -> ChatUpdate { ChatUpdate { app: app.into(), title: "Chat".into(), streaming, answer: answer.into() } }

#[test]
fn keys_look_like_electrons() {
    let (a, b) = (new_key(), new_key());
    assert!(valid_key(&a) && valid_key(&b) && a != b);
    assert!(!valid_key("short") && !valid_key("abcdEFGH1234-_x!"));
}

#[test]
fn wrong_or_missing_key_is_refused() {
    let (b, _) = bridge();
    assert_eq!(b.handle_ext("abcdEFGH1234-_xz", b"{}").0, 403);
    assert_eq!(b.handle_ext("", b"{}").0, 403);
    assert_eq!(b.handle_ext(&format!("{KEY}x"), b"{}").0, 403);
    assert_eq!(b.last_heard(), None, "a wrong key is not the extension");
    // a bridge without a proper key refuses even an empty one
    let empty = Bridge::new(String::new(), |_| {});
    assert_eq!(empty.handle_ext("", b"{}").0, 403);
}

#[test]
fn malformed_reports_are_rejected() {
    let (b, _) = bridge();
    assert_eq!(b.handle_ext(KEY, b"not json").0, 400);
    for bad in [json!([]), json!({}), json!({ "tab": 5, "site": "claude" }), json!({ "tab": "12a", "site": "claude" }), json!({ "tab": "1234567890123", "site": "claude" }),
        json!({ "tab": "", "site": "claude" }), json!({ "tab": "1", "site": "bing" }), json!({ "tab": "1" })] {
        assert_eq!(post(&b, bad), (200, json!({})));
    }
    assert!(b.sessions().is_empty());
    assert!(b.last_heard().is_some(), "the right key counts as heard");
    // wrong types are ignored, long texts cut
    let (_, _) = post(&b, json!({ "tab": "7", "site": "gemini", "title": 3, "streaming": "yes", "answer": "a".repeat(9000) }));
    let s = &b.sessions()[0];
    assert_eq!((s.status, s.detail.as_str(), s.message.as_ref().map(|m| m.len())), (Status::Done, "a".repeat(140).as_str(), Some(8000)));
}

#[test]
fn a_tab_becomes_a_session_and_finishes() {
    let (b, rx) = bridge();
    post(&b, json!({ "tab": "42", "site": "claude", "title": "Plans", "streaming": true, "answer": "Thinking\nabout it" }));
    let s = b.sessions().pop().unwrap();
    assert_eq!((s.id.as_str(), s.agent, s.project.as_str(), s.status, s.detail.as_str(), s.replyable), ("tab:42", Agent::Web, "claude.ai", Status::Running, "about it", true));
    post(&b, json!({ "tab": "42", "site": "claude", "title": "Plans", "streaming": false, "answer": "Done.\nShall I go on?" }));
    let events: Vec<Event> = rx.try_iter().collect();
    assert!(events.iter().any(|e| matches!(e, Event::Finished(s) if s.message.as_deref() == Some("Done.\nShall I go on?"))));
    assert!(events.iter().any(|e| matches!(e, Event::Question(id) if id == "tab:42")));
    post(&b, json!({ "tab": "42", "site": "claude", "closed": true }));
    assert!(b.sessions().is_empty());
}

#[test]
fn a_problem_is_passed_on() {
    let (b, rx) = bridge();
    post(&b, json!({ "tab": "1", "site": "chatgpt", "problem": "x".repeat(300) }));
    assert!(rx.try_iter().any(|e| matches!(e, Event::Problem { title, body } if title == "ChatGPT" && body.len() == 200)));
}

#[test]
fn a_reply_rides_back_once() {
    let (b, _) = bridge();
    assert_eq!(b.reply("tab:9", "hi"), Err("that chat is gone".into()));
    post(&b, json!({ "tab": "9", "site": "deepseek", "answer": "Hello?" }));
    assert_eq!(b.reply("tab:9", "  "), Err("nothing to send".into()));
    assert_eq!(b.reply("tab:9", "first"), Ok(Sent::Queued));
    assert_eq!(b.reply("tab:9", " second "), Ok(Sent::Queued), "replaces the first: only one is sent");
    assert_eq!(b.sessions()[0].detail, "Sent: second");
    assert_eq!(post(&b, json!({ "tab": "9", "site": "deepseek", "streaming": true })), (200, json!({ "reply": "second" })));
    assert_eq!(post(&b, json!({ "tab": "9", "site": "deepseek", "streaming": true })), (200, json!({})), "never twice");
    // another tab never gets it
    b.reply("tab:9", "third").unwrap();
    assert_eq!(post(&b, json!({ "tab": "10", "site": "deepseek" })), (200, json!({})));
    // a closed tab drops what waited
    post(&b, json!({ "tab": "9", "site": "deepseek", "closed": true }));
    assert_eq!(post(&b, json!({ "tab": "9", "site": "deepseek" })), (200, json!({})));
}

#[test]
fn quiet_tabs_are_forgotten() {
    let (b, _) = bridge();
    post(&b, json!({ "tab": "1", "site": "claude" }));
    b.forget_quiet(now_ms() + 30_000);
    assert_eq!(b.sessions().len(), 1);
    b.forget_quiet(now_ms() + 61_000);
    assert!(b.sessions().is_empty());
}

#[test]
fn chat_mapping() {
    let (s, done) = apply_chat(None, "tab:1", &up("ChatGPT", false, ""), 1);
    assert_eq!((s.status, s.detail.as_str(), done), (Status::Ready, "Chat", false), "an empty page is ready");
    let (s, _) = apply_chat(None, "tab:1", &up("ChatGPT", false, "Old answer"), 1);
    assert_eq!((s.status, s.message.as_deref()), (Status::Done, Some("Old answer")), "an answer already there shows");
    let (s, _) = apply_chat(Some(&s), "tab:1", &up("ChatGPT", true, ""), 5);
    assert_eq!((s.status, s.started_at, s.detail.as_str(), s.message.clone()), (Status::Running, Some(5), "Answering…", None));
    let (s2, done) = apply_chat(Some(&s), "tab:1", &up("ChatGPT", true, "more"), 6);
    assert_eq!((s2.started_at, done), (Some(5), false), "still the same turn");
    let (s3, done) = apply_chat(Some(&s2), "tab:1", &up("ChatGPT", false, "  The end  \nline 2"), 9);
    assert_eq!((s3.status, s3.detail.as_str(), done, s3.at), (Status::Done, "The end  ", true, 9));
    let (_, done) = apply_chat(Some(&s3), "tab:1", &up("ChatGPT", false, "The end"), 10);
    assert!(!done, "finishes once");
}

#[test]
fn asks_you_only_for_a_short_last_question() {
    assert!(asks_you("Here it is.\n\nWant more?\n"));
    assert!(!asks_you("Is it? No.\nIt is done."));
    assert!(!asks_you(&format!("{}?", "a".repeat(200))));
    assert!(!asks_you(""));
}

#[test]
fn reading_a_desktop_chat() {
    let i = |t, n: &str| Item { t, n: n.into() };
    let items = [
        i(Kind::Text, "old question"), i(Kind::Text, "old answer"), i(Kind::Button, "Copy"),
        i(Kind::Text, "new question"), i(Kind::Button, "Edit message"), i(Kind::Text, "First line"), i(Kind::Text, " Second "), i(Kind::Button, "Copy"), i(Kind::Button, "Retry"),
        i(Kind::Input, ""), i(Kind::Text, "footer"),
    ];
    assert_eq!(read_chat(&items), (false, "First line\nSecond".into()));
    let mut streaming = items[..7].to_vec();
    streaming.push(i(Kind::Button, "Stop response"));
    streaming.push(i(Kind::Input, ""));
    assert_eq!(read_chat(&streaming), (true, "First line\nSecond".into()));
    assert_eq!(read_chat(&[i(Kind::Button, "Stopwatch"), i(Kind::Text, "x")]), (false, "x".into()), "stop is a whole word");
}

/// The fake extension: background.js's fetch.
fn ext(port: u16, key: &str, body: &str) -> (u16, String) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "POST /ext HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\ncontent-type: application/json\r\nx-pebble-ext: {key}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let status = out.split(' ').nth(1).unwrap().parse().unwrap();
    (status, out.split_once("\r\n\r\n").unwrap().1.to_string())
}

#[test]
fn end_to_end_over_127_0_0_1() {
    let (b, rx) = bridge();
    let port = b.listen(0).unwrap();
    assert_eq!(ext(port, "wrongwrongwrong1", "{}").0, 403);
    assert_eq!(ext(port, KEY, "{oops").0, 400);
    assert_eq!(ext(port, KEY, r#"{"tab":"3","site":"chatgpt","title":"T","streaming":true,"answer":"Hi"}"#), (200, "{}".into()));
    assert_eq!(b.sessions()[0].status, Status::Running);
    b.reply("tab:3", "Thanks \"Pip\"\nbye").unwrap();
    let (status, body) = ext(port, KEY, r#"{"tab":"3","site":"chatgpt","streaming":false,"answer":"Bye?"}"#);
    assert_eq!((status, serde_json::from_str::<Value>(&body).unwrap()), (200, json!({ "reply": "Thanks \"Pip\"\nbye" })));
    assert!(rx.try_iter().any(|e| matches!(e, Event::Question(_))));
    // other paths, other methods, chunked bodies
    let raw = |req: &str| { let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap(); s.write_all(req.as_bytes()).unwrap(); let mut o = String::new(); let _ = s.read_to_string(&mut o); o };
    assert!(raw("GET /ext HTTP/1.1\r\n\r\n").starts_with("HTTP/1.1 404"));
    assert!(raw("POST /hook HTTP/1.1\r\nContent-Length: 2\r\n\r\n{}").starts_with("HTTP/1.1 404"));
    assert!(raw("POST /ext HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n").starts_with("HTTP/1.1 400"));
    assert!(raw(&format!("POST /ext HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1)).starts_with("HTTP/1.1 400"));
    b.stop_listening();
    assert!(b.sessions().is_empty(), "switched off: the tabs leave");
    assert!(TcpStream::connect(("127.0.0.1", port)).and_then(|mut s| { s.write_all(b"x")?; let mut o = String::new(); s.read_to_string(&mut o).map(|_| o) }).map_or(true, |o| o.is_empty()));
}
