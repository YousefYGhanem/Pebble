// Just enough HTTP/1.1 for the hub and its commands: 127.0.0.1 only, one request per connection (Connection: close).
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

const MAX_HEAD: usize = 16 * 1024;
const MAX_HEADERS: usize = 64;
pub const MAX_BODY: usize = 8_000_000;

pub struct Request {
    pub method: String,
    pub path: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
    pub fn param(&self, name: &str) -> Option<&str> {
        self.query.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> { hay.windows(needle.len()).position(|w| w == needle) }

/// One request; None when it is malformed, too big, or the client went away (the caller answers 400).
/// The body is read only when `wanted` says yes to the head (a request without the token is answered without
/// reading up to 8 MB first); otherwise the request comes back with an empty body.
pub fn read_request_if(r: &mut impl Read, wanted: impl Fn(&Request) -> bool) -> Option<Request> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(i) = find(&buf, b"\r\n\r\n") { break i; }
        if buf.len() > MAX_HEAD { return None; }
        let n = r.read(&mut chunk).ok()?;
        if n == 0 { return None; }
        buf.extend_from_slice(&chunk[..n]);
    };
    if end > MAX_HEAD { return None; }
    let head = std::str::from_utf8(&buf[..end]).ok()?;
    let mut lines = head.split("\r\n");
    let mut parts = lines.next()?.split(' ');
    let (method, target, version) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || !matches!(version, "HTTP/1.1" | "HTTP/1.0") || method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) || !target.starts_with('/') {
        return None;
    }
    let mut headers = Vec::new();
    for line in lines {
        let (k, v) = line.split_once(':')?;
        if k.is_empty() || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') || headers.len() >= MAX_HEADERS { return None; }
        headers.push((k.to_string(), v.trim().to_string()));
    }
    let mut req = Request { method: method.into(), path: String::new(), query: Vec::new(), headers, body: Vec::new() };
    // chunked bodies are not something our hooks send: refuse rather than guess
    if req.header("transfer-encoding").is_some() || req.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("content-length")).count() > 1 { return None; }
    let len = match req.header("content-length") {
        Some(v) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => v.parse::<usize>().ok()?,
        Some(_) => return None,
        None => 0,
    };
    if len > MAX_BODY { return None; }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    req.path = decode(path);
    req.query = query.split('&').filter(|p| !p.is_empty()).map(|p| {
        let (k, v) = p.split_once('=').unwrap_or((p, ""));
        (decode(k), decode(v))
    }).collect();
    if !wanted(&req) { return Some(req); }
    let mut body = buf[end + 4..].to_vec();
    if body.len() < len { r.take((len - body.len()) as u64).read_to_end(&mut body).ok()?; }
    if body.len() < len { return None; }
    body.truncate(len);
    req.body = body;
    Some(req)
}

/// URL decoding as URLSearchParams does it (+ is a space; a broken %xx stays as it is).
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut i = 0;
    while i < b.len() {
        match (b[i], b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(h), Some(l)) => { out.push(h << 4 | l); i += 2; }
            (b'+', ..) => out.push(b' '),
            (c, ..) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

pub fn respond(w: &mut impl Write, status: u16, content_type: Option<&str>, body: &str) -> io::Result<()> {
    let reason = match status { 200 => "OK", 202 => "Accepted", 400 => "Bad Request", 403 => "Forbidden", 405 => "Method Not Allowed", _ => "Not Found" };
    let ctype = content_type.map(|t| format!("Content-Type: {t}\r\n")).unwrap_or_default();
    write!(w, "HTTP/1.1 {status} {reason}\r\n{ctype}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())?;
    w.flush()
}

/// A request to the hub on 127.0.0.1; (status, body). timeout: how long any one read may take.
pub fn call(port: u16, token: &str, method: &str, path: &str, body: &str, timeout: Duration) -> io::Result<(u16, String)> {
    call_with(port, token, method, path, body, timeout, |_| {})
}

/// `call`, handing the connection to `opened` first (a clone another thread can shut down to give up waiting).
pub fn call_with(port: u16, token: &str, method: &str, path: &str, body: &str, timeout: Duration, opened: impl FnOnce(&TcpStream)) -> io::Result<(u16, String)> {
    let mut s = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), timeout.min(Duration::from_secs(2)))?;
    opened(&s);
    s.set_read_timeout(Some(timeout))?;
    s.set_write_timeout(Some(timeout))?;
    write!(s, "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{}: {token}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        crate::TOKEN_HEADER, body.len())?;
    s.flush()?;
    let mut raw = Vec::new();
    s.read_to_end(&mut raw)?;
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "not an HTTP response");
    let end = find(&raw, b"\r\n\r\n").ok_or_else(bad)?;
    let head = String::from_utf8_lossy(&raw[..end]);
    let status = head.split(' ').nth(1).and_then(|c| c.parse().ok()).ok_or_else(bad)?;
    Ok((status, String::from_utf8_lossy(&raw[end + 4..]).into_owned()))
}
