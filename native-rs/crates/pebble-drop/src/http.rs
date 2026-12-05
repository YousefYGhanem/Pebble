// The little HTTP the phone page needs: read a request head, compare keys, make file names safe, percent-encoding.
use std::io::Read;

const MAX_HEAD: usize = 16 * 1024;

pub struct Req {
    pub method: String,
    pub path: String,
    query: String,
    pub content_length: Option<u64>,
    /// body bytes that arrived together with the head
    pub leftover: Vec<u8>,
}

impl Req {
    /// Reads up to the end of the head. None for anything that is not a well-formed HTTP/1.x request.
    pub fn read(s: &mut impl Read) -> Option<Req> {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 4096];
        let end = loop {
            if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") { break i }
            if buf.len() > MAX_HEAD { return None }
            let n = s.read(&mut chunk).ok()?;
            if n == 0 { return None }
            buf.extend_from_slice(&chunk[..n]);
        };
        let mut req = Req::parse(std::str::from_utf8(&buf[..end]).ok()?)?;
        req.leftover = buf[end + 4..].to_vec();
        Some(req)
    }

    pub fn parse(head: &str) -> Option<Req> {
        let mut lines = head.split("\r\n");
        let mut first = lines.next()?.split(' ');
        let (method, target, version) = (first.next()?, first.next()?, first.next()?);
        if !version.starts_with("HTTP/1.") || !target.starts_with('/') { return None }
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let mut content_length = None;
        for l in lines {
            let (k, v) = l.split_once(':')?;
            if k.trim().eq_ignore_ascii_case("content-length") { content_length = Some(v.trim().parse().ok()?) }
        }
        Some(Req { method: method.into(), path: path.into(), query: query.into(), content_length, leftover: Vec::new() })
    }

    pub fn query_param(&self, name: &str) -> Option<String> {
        self.query.split('&').filter_map(|p| p.split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| decode(v))
    }
}

/// Compares without stopping at the first difference (the key is a secret).
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// A file name that is safe to save: no folders, no characters Windows refuses (drop.ts safeName).
pub fn safe_name(name: &str) -> String {
    // the last part after any slash (a path would read "a:" as a drive)
    let last = name.rsplit(['\\', '/']).next().unwrap_or("");
    let cleaned: String = last.chars().map(|c| if "<>:\"|?*".contains(c) || (c as u32) < 32 { '_' } else { c }).collect();
    let cleaned: String = cleaned.trim_start_matches('.').trim().chars().take(180).collect();
    // Windows device names (CON, NUL, COM1…) cannot be files, with or without an extension
    let stem = cleaned.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || ["COM", "LPT"].iter().any(|p| stem.strip_prefix(p).is_some_and(|d| d.len() == 1 && d != "0" && d.as_bytes()[0].is_ascii_digit()));
    // no trailing dot or space (Windows drops them silently)
    let cleaned = cleaned.trim_end_matches(['.', ' ']).to_string();
    if cleaned.is_empty() { "file".into() } else if device { format!("_{cleaned}") } else { cleaned }
}

/// encodeURIComponent
pub fn encode_component(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) { o.push(b as char) } else { o.push_str(&format!("%{b:02X}")) }
    }
    o
}

/// decodeURIComponent for a query value ("+" stays a plus, as the page encodes spaces as %20); bad escapes stay as typed.
pub fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let hex = |x: u8| (x as char).to_digit(16);
        if b[i] == b'%' && i + 2 < b.len() && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
            o.push((h * 16 + l) as u8);
            i += 3;
        } else { o.push(b[i]); i += 1 }
    }
    String::from_utf8_lossy(&o).into_owned()
}

pub fn esc(s: &str) -> String {
    s.chars().map(|c| match c { '&' => "&amp;".into(), '<' => "&lt;".into(), '>' => "&gt;".into(), '"' => "&quot;".into(), c => c.to_string() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_compare_whole() {
        assert!(ct_eq(b"abc", b"abc") && !ct_eq(b"abc", b"abd") && !ct_eq(b"abc", b"ab") && !ct_eq(b"", b"a"));
    }

    #[test]
    fn names_are_safe() {
        assert_eq!(safe_name("..\\..\\win\\evil.exe"), "evil.exe");
        assert_eq!(safe_name("a/b/c.txt"), "c.txt");
        assert_eq!(safe_name("C:\\x\\y.png"), "y.png");
        assert_eq!(safe_name("a:b?.txt"), "a_b_.txt");
        assert_eq!(safe_name("...hidden"), "hidden");
        assert_eq!(safe_name(""), "file");
        assert_eq!(safe_name("/"), "file");
        assert_eq!(safe_name("name."), "name");
        assert_eq!(safe_name("nul.txt"), "_nul.txt");
        assert_eq!(safe_name("COM1"), "_COM1");
        assert_eq!(safe_name("com10.txt"), "com10.txt");
        assert_eq!(safe_name("tab\there"), "tab_here");
        assert_eq!(safe_name(&"x".repeat(300)).len(), 180);
        assert_eq!(safe_name("photo ✓.jpg"), "photo ✓.jpg");
    }

    #[test]
    fn requests_parse() {
        let r = Req::parse("PUT /k/upload?name=a%20b.txt&x=1 HTTP/1.1\r\nHost: x\r\ncontent-LENGTH: 12").unwrap();
        assert_eq!((r.method.as_str(), r.path.as_str(), r.content_length), ("PUT", "/k/upload", Some(12)));
        assert_eq!(r.query_param("name").unwrap(), "a b.txt");
        assert!(r.query_param("nope").is_none());
        assert!(Req::parse("GET http://evil/ HTTP/1.1").is_none());
        assert!(Req::parse("GET / SPDY").is_none());
        assert!(Req::parse("PUT / HTTP/1.1\r\nContent-Length: -5").is_none());
        assert!(Req::parse("GARBAGE").is_none());
    }

    #[test]
    fn head_and_body_are_split() {
        let mut raw: &[u8] = b"PUT /k HTTP/1.1\r\nContent-Length: 3\r\n\r\nabc";
        let r = Req::read(&mut raw).unwrap();
        assert_eq!(r.leftover, b"abc");
        let mut huge = std::io::repeat(b'a').take(100_000);
        assert!(Req::read(&mut huge).is_none(), "a head without an end is refused");
    }

    #[test]
    fn percent_coding() {
        assert_eq!(encode_component("a b&é.txt"), "a%20b%26%C3%A9.txt");
        assert_eq!(decode("a%20b%C3%A9%zz%"), "a bé%zz%");
        assert_eq!(esc("<a href=\"x\">&"), "&lt;a href=&quot;x&quot;&gt;&amp;");
    }
}
