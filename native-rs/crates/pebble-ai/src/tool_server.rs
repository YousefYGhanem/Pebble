//! Pip's tools for a CLI, as an MCP server over HTTP (app/main/ai/tool-server.ts): only on this PC, on a port and with a
//! key made for this one message, and gone when its answer ends. Agents never see it (theirs is the hub's).
use crate::actions;
use crate::providers::UseFn;
use pebble_hub::http::{read_request_if, respond};
use pebble_hub::{hex, random, same};
use serde_json::{Value, json};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::thread::Scope;
use std::time::Duration;

/// Tool calls in one message: the CLI runs its own loop, so the end of it is kept here.
pub const MAX_CALLS: usize = 24;

pub struct Server<'a> { listener: TcpListener, pub url: String, pub key: String, act: &'a UseFn<'a>, calls: AtomicUsize, over: AtomicBool }

impl<'a> Server<'a> {
    pub fn new(act: &'a UseFn<'a>) -> std::io::Result<Server<'a>> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let url = format!("http://127.0.0.1:{}/", listener.local_addr()?.port());
        Ok(Server { listener, url, key: hex(&random::<24>()), act, calls: AtomicUsize::new(0), over: AtomicBool::new(false) })
    }

    /// Answers until `close`, each request on its own thread (a card may wait for you).
    pub fn serve<'s>(&'s self, scope: &'s Scope<'s, '_>) {
        while !self.over.load(Ordering::Relaxed) {
            match self.listener.accept() {
                Ok((s, _)) => { scope.spawn(move || self.answer(s)); }
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    pub fn close(&self) { self.over.store(true, Ordering::Relaxed); }

    fn answer(&self, mut s: TcpStream) {
        // the listener does not wait, and Windows hands that on to its connections
        let _ = s.set_nonblocking(false);
        let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
        let expected = format!("Bearer {}", self.key);
        let known = |r: &pebble_hub::http::Request| r.header("authorization").is_some_and(|h| same(h.as_bytes(), expected.as_bytes()));
        let Some(req) = read_request_if(&mut s, |r| known(r) && r.method == "POST") else { let _ = respond(&mut s, 400, None, ""); return };
        if !known(&req) { let _ = respond(&mut s, 403, None, ""); return }
        if req.method != "POST" { let _ = respond(&mut s, 405, None, ""); return }
        let Some(m) = serde_json::from_slice::<Value>(&req.body).ok().filter(Value::is_object) else { let _ = respond(&mut s, 400, None, ""); return };
        let Some(id) = m.get("id") else { let _ = respond(&mut s, 202, None, ""); return }; // a notification
        // the CLI stopped waiting: its card goes too, or your yes would do something nobody hears of
        let gone = || self.over.load(Ordering::Relaxed) || hung_up(&s);
        let mut out = self.reply(&m, &gone);
        if gone() { return }
        (out["jsonrpc"], out["id"]) = (json!("2.0"), id.clone());
        let _ = respond(&mut s, 200, Some("application/json; charset=utf-8"), &out.to_string());
    }

    fn reply(&self, m: &Value, gone: &(dyn Fn() -> bool + Sync)) -> Value {
        match m["method"].as_str().unwrap_or("") {
            "initialize" => json!({ "result": { "protocolVersion": m["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"), "capabilities": { "tools": {} }, "serverInfo": { "name": "pebble", "version": "1" } } }),
            "ping" => json!({ "result": {} }),
            "tools/list" => json!({ "result": { "tools": actions::tools("inputSchema") } }),
            "tools/call" => {
                let r = if self.calls.fetch_add(1, Ordering::Relaxed) >= MAX_CALLS { Err("That is enough for one message: tell the user what is done and what is left.".to_string()) }
                    else { (self.act)(m["params"]["name"].as_str().unwrap_or(""), &m["params"]["arguments"], gone) };
                let failed = r.is_err();
                json!({ "result": { "content": [{ "type": "text", "text": r.unwrap_or_else(|e| e) }], "isError": failed } })
            }
            other => json!({ "error": { "code": -32601, "message": format!("method not found: {other}") } }),
        }
    }
}

/// The other end closed the connection.
fn hung_up(s: &TcpStream) -> bool {
    let _ = s.set_nonblocking(true);
    let r = s.peek(&mut [0]);
    let _ = s.set_nonblocking(false);
    match r { Ok(n) => n == 0, Err(e) => e.kind() != std::io::ErrorKind::WouldBlock }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{Read, Write};

    pub fn post(url: &str, key: &str, body: &Value) -> TcpStream {
        let mut s = TcpStream::connect(url.trim_start_matches("http://").trim_end_matches('/')).unwrap();
        let body = body.to_string();
        write!(s, "POST / HTTP/1.1\r\nauthorization: Bearer {key}\r\ncontent-length: {}\r\n\r\n{body}", body.len()).unwrap();
        s
    }

    fn rpc(s: &Server, key: &str, method: &str, params: Value) -> (u16, Value) {
        let mut out = String::new();
        post(&s.url, key, &json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params })).read_to_string(&mut out).unwrap();
        let (head, body) = out.split_once("\r\n\r\n").unwrap();
        (head[9..12].parse().unwrap(), serde_json::from_str(body).unwrap_or_default())
    }

    #[test]
    fn its_own_key_the_tools_how_a_call_went_and_an_end() {
        let calls = AtomicUsize::new(0);
        let act = |name: &str, _: &Value, _: &(dyn Fn() -> bool + Sync)| { calls.fetch_add(1, Ordering::Relaxed); if name == "bad" { Err("Not done".to_string()) } else { Ok("ok".to_string()) } };
        let (s, other) = (Server::new(&act).unwrap(), Server::new(&act).unwrap());
        std::thread::scope(|scope| {
            scope.spawn(|| s.serve(scope));
            let start = json!({ "name": "start_timer", "arguments": {} });
            assert_eq!(rpc(&s, &other.key, "tools/call", start.clone()).0, 403);
            assert_eq!(rpc(&s, "", "tools/call", start.clone()).0, 403);
            assert_eq!(calls.load(Ordering::Relaxed), 0);
            let list = rpc(&s, &s.key, "tools/list", json!({})).1;
            assert!(list["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "add_task" && t["inputSchema"]["type"] == "object"));
            let r = rpc(&s, &s.key, "tools/call", start.clone()).1;
            assert_eq!(r, json!({ "jsonrpc": "2.0", "id": 1, "result": { "content": [{ "type": "text", "text": "ok" }], "isError": false } }));
            assert_eq!(rpc(&s, &s.key, "tools/call", json!({ "name": "bad" })).1["result"]["isError"], true);
            assert_eq!(rpc(&s, &s.key, "nope", json!({})).1["error"]["code"], -32601);
            for _ in 0..MAX_CALLS { rpc(&s, &s.key, "tools/call", start.clone()); }
            assert_eq!(calls.load(Ordering::Relaxed), MAX_CALLS);
            s.close();
        });
        let addr = s.url.trim_start_matches("http://").trim_end_matches('/').to_string();
        drop(s);
        assert!(TcpStream::connect(addr).is_err(), "gone with the answer");
    }
}
