// Phone drop (app/main/extras/drop.ts): files between the shelf and a phone on the same Wi-Fi. While it runs (at most
// an hour) a small web page at http://<this PC>:<port>/<key> lists the shelf for download and takes uploads into
// Downloads. The key (128 random bits) only travels in the QR code. Plain HTTP on your own network.
//
// Everything runs on its own threads (one accepting, one short-lived thread per request): nothing here blocks the UI.
pub mod reach;
mod http;

use pebble_core::t;
use http::{Req, ct_eq, encode_component, esc, safe_name};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// 47902 is Electron Pebble's, so both can run side by side.
pub const PORT: u16 = 47912;
const MAX_UPLOAD: u64 = 500 * 1024 * 1024;
/// all uploads of one run together (a phone cannot fill the disk)
const MAX_SESSION: u64 = 4 * 1024 * 1024 * 1024;
const LIFETIME: Duration = Duration::from_secs(60 * 60);
/// at most this many requests at once (a stuck phone cannot pile up threads)
const MAX_ACTIVE: usize = 16;
const IO_TIMEOUT: Duration = Duration::from_secs(30);

/// A file on the shelf the phone may take.
#[derive(Clone, Debug)]
pub struct ShelfFile { pub name: String, pub path: PathBuf, pub size: u64 }

#[derive(Clone)]
pub struct Options {
    /// where "Send to PC" saves
    pub downloads: PathBuf,
    /// the shelf as it is now (asked for on every page and download)
    pub shelf: Arc<dyn Fn() -> Vec<ShelfFile> + Send + Sync>,
    /// a file arrived (its final path): put it on the shelf and notify "From your phone"
    pub on_received: Arc<dyn Fn(PathBuf) + Send + Sync>,
    /// connected, received count or running changed: repaint the page (called from a server thread)
    pub on_change: Arc<dyn Fn() + Send + Sync>,
    pub port: u16,
    /// tests: listen here instead of on this PC's network address
    pub bind: Option<Ipv4Addr>,
    pub lifetime: Duration,
}

impl Options {
    pub fn new(downloads: PathBuf, shelf: Arc<dyn Fn() -> Vec<ShelfFile> + Send + Sync>, on_received: Arc<dyn Fn(PathBuf) + Send + Sync>) -> Options {
        Options { downloads, shelf, on_received, on_change: Arc::new(|| {}), port: PORT, bind: None, lifetime: LIFETIME }
    }
}

/// Why it did not start: the app tells each its own way (m.dropPortBusy, m.dropFailed → Diagnostics).
#[derive(Debug, Clone, PartialEq)]
pub enum DropError {
    /// "This PC is not on a network (Wi-Fi or cable)."
    NoNetwork,
    /// the port is taken by another app (m.dropPortBusy)
    PortBusy,
    /// anything else (m.dropFailed)
    Failed(String),
}

impl std::fmt::Display for DropError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DropError::NoNetwork => f.write_str(&t("x.drop.noNetwork", &[])),
            DropError::PortBusy => f.write_str(&t("x.drop.port", &[])),
            DropError::Failed(e) => write!(f, "{e}"),
        }
    }
}

/// What the island shows while the drop runs.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub url: String,
    /// QR modules (true = dark), row by row, without a quiet zone: the island leaves 1+ module of margin
    pub qr: Vec<Vec<bool>>,
    /// a phone opened the page ("Your phone is connected")
    pub connected: bool,
    /// files received ("N received")
    pub received: u32,
    /// unix ms when it stops by itself ("Stops by itself in N min")
    pub expires_at_ms: u64,
}

struct Live { connected: bool, received: u32, taken: u64 }

struct Inner {
    opts: Options,
    key: String,
    url: String,
    qr: Vec<Vec<bool>>,
    expires_at_ms: u64,
    live: Mutex<Live>,
    stopped: AtomicBool,
    active: AtomicUsize,
}

pub struct PhoneDrop { inner: Arc<Inner> }

impl PhoneDrop {
    pub fn start(opts: Options) -> Result<PhoneDrop, DropError> {
        let ip = opts.bind.or_else(reach::lan_address).ok_or(DropError::NoNetwork)?;
        let listener = TcpListener::bind(SocketAddr::from((ip, opts.port))).map_err(|e| match e.kind() {
            std::io::ErrorKind::AddrInUse => DropError::PortBusy,
            _ => DropError::Failed(e.to_string()),
        })?;
        listener.set_nonblocking(true).map_err(|e| DropError::Failed(e.to_string()))?;
        let port = listener.local_addr().map_err(|e| DropError::Failed(e.to_string()))?.port();
        let key = new_key().ok_or_else(|| DropError::Failed("no random numbers from Windows".into()))?;
        let url = format!("http://{ip}:{port}/{key}");
        let qr = qr_modules(&url).ok_or_else(|| DropError::Failed("the address is too long for a QR code".into()))?;
        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let inner = Arc::new(Inner {
            expires_at_ms: now_ms + opts.lifetime.as_millis() as u64, opts, key, url, qr,
            live: Mutex::new(Live { connected: false, received: 0, taken: 0 }), stopped: AtomicBool::new(false), active: AtomicUsize::new(0),
        });
        let me = inner.clone();
        std::thread::Builder::new().name("phone-drop".into()).spawn(move || serve(me, listener)).map_err(|e| DropError::Failed(e.to_string()))?;
        pebble_core::info!("drop", "phone drop on {ip}:{port} (for at most {} min)", inner.opts.lifetime.as_secs() / 60);
        (inner.opts.on_change)();
        Ok(PhoneDrop { inner })
    }

    /// None once it has stopped (the Stop button, an hour, or drop).
    pub fn state(&self) -> Option<State> {
        if self.inner.stopped.load(SeqCst) { return None }
        let l = self.inner.live.lock().ok()?;
        Some(State { url: self.inner.url.clone(), qr: self.inner.qr.clone(), connected: l.connected, received: l.received, expires_at_ms: self.inner.expires_at_ms })
    }

    pub fn running(&self) -> bool { !self.inner.stopped.load(SeqCst) }

    pub fn stop(&self) { self.inner.stop() }
}

impl std::ops::Drop for PhoneDrop {
    fn drop(&mut self) { self.inner.stop() }
}

impl Inner {
    fn stop(&self) {
        if !self.stopped.swap(true, SeqCst) {
            pebble_core::info!("drop", "phone drop stopped");
            (self.opts.on_change)();
        }
    }
}

fn serve(inner: Arc<Inner>, listener: TcpListener) {
    let end = Instant::now() + inner.opts.lifetime;
    while !inner.stopped.load(SeqCst) {
        if Instant::now() >= end { inner.stop(); break }
        match listener.accept() {
            Ok((s, peer)) => {
                if inner.active.load(SeqCst) >= MAX_ACTIVE { continue }
                inner.active.fetch_add(1, SeqCst);
                let me = inner.clone();
                let spawned = std::thread::Builder::new().name("phone-drop-req".into()).spawn(move || {
                    // an accepted socket may inherit the listener's non-blocking mode
                    if s.set_nonblocking(false).is_ok() { handle(&me, s, peer) }
                    me.active.fetch_sub(1, SeqCst);
                });
                if spawned.is_err() { inner.active.fetch_sub(1, SeqCst); }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(40)),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

fn handle(inner: &Inner, mut s: TcpStream, peer: SocketAddr) {
    let _ = (s.set_read_timeout(Some(IO_TIMEOUT)), s.set_write_timeout(Some(IO_TIMEOUT)));
    let Some(req) = Req::read(&mut s) else { return reply(&mut s, 400, "Bad Request", &[], b"") };
    let segs: Vec<&str> = req.path.split('/').filter(|p| !p.is_empty()).collect();
    // the key is checked on every request, in constant time; the log never shows it
    let ok = segs.first().is_some_and(|k| ct_eq(k.as_bytes(), inner.key.as_bytes()));
    pebble_core::info!("drop", "{} {}{} from {}", req.method, if ok { "/<key>" } else { "(another address)" }, segs.get(1).map(|w| format!("/{w}")).unwrap_or_default(), peer.ip());
    if !ok || inner.stopped.load(SeqCst) { return reply(&mut s, 403, "Forbidden", &[], b"") }
    {
        let mut l = inner.live.lock().unwrap_or_else(|e| e.into_inner());
        if !l.connected { l.connected = true; drop(l); (inner.opts.on_change)() }
    }
    match (req.method.as_str(), segs.get(1).copied(), segs.get(2).copied()) {
        ("GET", None, _) => {
            let page = page(&inner.key, &(inner.opts.shelf)());
            reply(&mut s, 200, "OK", &[("Content-Type", "text/html; charset=utf-8"), ("Cache-Control", "no-store")], page.as_bytes())
        }
        ("GET", Some("file"), Some(n)) => download(inner, &mut s, n),
        ("PUT", Some("upload"), None) => upload(inner, &mut s, &req),
        _ => reply(&mut s, 404, "Not Found", &[], b""),
    }
}

fn download(inner: &Inner, s: &mut TcpStream, n: &str) {
    let shelf = (inner.opts.shelf)();
    let Some(f) = shelf.iter().find(|f| file_id(f) == n) else { return reply(s, 404, "Not Found", &[], b"") };
    let Ok(file) = File::open(&f.path) else { return reply(s, 404, "Not Found", &[], b"") };
    let Ok(len) = file.metadata().map(|m| m.len()) else { return reply(s, 404, "Not Found", &[], b"") };
    let disp = format!("attachment; filename*=UTF-8''{}", encode_component(&f.name));
    let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {len}\r\nContent-Disposition: {disp}\r\nConnection: close\r\n\r\n");
    if s.write_all(head.as_bytes()).is_ok() { let _ = std::io::copy(&mut file.take(len), s); }
}

fn upload(inner: &Inner, s: &mut TcpStream, req: &Req) {
    let Some(size) = req.content_length else { return reply(s, 411, "Length Required", &[], b"") };
    if size == 0 { return reply(s, 400, "Bad Request", &[], b"") }
    {
        let mut l = inner.live.lock().unwrap_or_else(|e| e.into_inner());
        if size > MAX_UPLOAD || l.taken + size > MAX_SESSION { return reply(s, 413, "Payload Too Large", &[], b"") }
        l.taken += size;
    }
    let name = safe_name(&req.query_param("name").unwrap_or_else(|| "file".into()));
    // a failed or cancelled upload gives its room back
    let give_back = || inner.live.lock().unwrap_or_else(|e| e.into_inner()).taken -= size;
    let Some((target, mut out)) = create_unique(&inner.opts.downloads, &name) else { give_back(); return reply(s, 500, "Server Error", &[], b"") };
    // exactly `size` bytes: what came with the head, then the rest from the socket
    let mut got = 0u64;
    let mut ok = true;
    let first = &req.leftover[..req.leftover.len().min(size as usize)];
    ok &= out.write_all(first).is_ok();
    got += first.len() as u64;
    let mut buf = vec![0u8; 64 * 1024];
    while ok && got < size {
        let want = buf.len().min((size - got) as usize);
        match s.read(&mut buf[..want]) {
            Ok(0) | Err(_) => ok = false,
            Ok(n) => { ok &= out.write_all(&buf[..n]).is_ok(); got += n as u64 }
        }
    }
    drop(out);
    if !ok || got != size {
        let _ = fs::remove_file(&target);
        give_back();
        return reply(s, 400, "Bad Request", &[], b"");
    }
    // Mark of the Web: a program sent from the phone gets Windows' "are you sure" before it runs (not NTFS: skipped)
    let mut zone = target.clone().into_os_string();
    zone.push(":Zone.Identifier");
    let _ = fs::write(zone, "[ZoneTransfer]\r\nZoneId=3\r\n");
    inner.live.lock().unwrap_or_else(|e| e.into_inner()).received += 1;
    (inner.opts.on_received)(target);
    (inner.opts.on_change)();
    reply(s, 200, "OK", &[], b"ok")
}

/// Creates "name", or "stem (1).ext", "stem (2).ext"… whichever is free (create_new: no race with another upload).
fn create_unique(dir: &Path, name: &str) -> Option<(PathBuf, File)> {
    fs::create_dir_all(dir).ok()?;
    let p = Path::new(name);
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let stem = name[..name.len() - ext.len()].to_string();
    for i in 0..1000 {
        let path = dir.join(if i == 0 { name.to_string() } else { format!("{stem} ({i}){ext}") });
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(f) => return Some((path, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return None,
        }
    }
    None
}

fn reply(s: &mut TcpStream, code: u16, text: &str, headers: &[(&str, &str)], body: &[u8]) {
    let mut head = format!("HTTP/1.1 {code} {text}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    for (k, v) in headers { head.push_str(&format!("{k}: {v}\r\n")) }
    head.push_str("\r\n");
    if s.write_all(head.as_bytes()).is_ok() { let _ = s.write_all(body); }
}

/// 128 random bits as 32 hex characters.
fn new_key() -> Option<String> {
    use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
    let mut b = [0u8; 16];
    // SAFETY: the buffer is valid for its whole length
    unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.is_ok().then(|| b.iter().map(|x| format!("{x:02x}")).collect())
}

/// The QR code for a link: rows of dark (true) modules.
pub fn qr_modules(url: &str) -> Option<Vec<Vec<bool>>> {
    let q = qrcodegen::QrCode::encode_text(url, qrcodegen::QrCodeEcc::Medium).ok()?;
    Some((0..q.size()).map(|y| (0..q.size()).map(|x| q.get_module(x, y)).collect()).collect())
}

/// The phone's page: plain HTML, no outside scripts or fonts (copied from drop.ts).
/// A file's link names it by its path, not its place in the list: a file added to the shelf while the page is open
/// never makes an old link download a different file.
fn file_id(f: &ShelfFile) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    f.path.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn page(key: &str, shelf: &[ShelfFile]) -> String {
    let files: String = shelf.iter().map(|f| format!(
        "<a class=\"f\" href=\"{key}/file/{id}\" download=\"{n}\">{n}<small>{:.1} MB</small></a>", f.size as f64 / 1048576.0, id = file_id(f), n = esc(&f.name))).collect();
    let files = if files.is_empty() { format!("<p style=\"color:#8b8b98\">{}</p>", esc(&t("phone.empty", &[]))) } else { files };
    // each text goes in as a JS string: a quote or a "</script>" in it stays a letter
    let js = |k: &str| serde_json::to_string(&t(k, &[("name", "{name}")])).unwrap_or_default().replace('<', "\\u003c");
    PAGE.replace("{{LANG}}", pebble_core::i18n::language()).replace("{{DIR}}", if pebble_core::i18n::rtl() { "rtl" } else { "ltr" })
        .replace("{{SEND}}", &esc(&t("phone.send", &[]))).replace("{{SENDING}}", &js("phone.sending")).replace("{{SENT}}", &js("phone.sent"))
        .replace("{{FAILED}}", &js("phone.failed")).replace("{{FILES}}", &files) // the files' names last: they hold no words of ours
}

const PAGE: &str = r##"<!doctype html><html lang="{{LANG}}" dir="{{DIR}}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Pebble</title>
<style>body{margin:0;font:16px system-ui,sans-serif;background:#0d0d12;color:#f3f3f6;padding:20px}h1{font-size:20px}a.f{display:flex;justify-content:space-between;gap:12px;padding:14px;margin:8px 0;border-radius:14px;background:#1d1d26;color:inherit;text-decoration:none;word-break:break-all}small{color:#8b8b98;white-space:nowrap}label{display:block;margin-top:24px;padding:18px;border-radius:14px;background:#7c5cff;text-align:center;font-weight:600}input{display:none}#s{color:#8b8b98;margin-top:12px}</style></head>
<body><h1>Pebble</h1>{{FILES}}
<label>{{SEND}}<input id="i" type="file" multiple></label><div id="s"></div>
<script>
const s=document.getElementById('s')
document.getElementById('i').onchange=async e=>{for(const f of e.target.files){s.textContent={{SENDING}}.replace('{name}',()=>f.name)
const r=await fetch(location.pathname.replace(/\/$/,'')+'/upload?name='+encodeURIComponent(f.name),{method:'PUT',body:f})
s.textContent=(r.ok?{{SENT}}:{{FAILED}}).replace('{name}',()=>f.name)}}
</script></body></html>"##;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as M;

    fn up(dir: &Path, shelf: Vec<ShelfFile>, lifetime: Duration) -> (PhoneDrop, Arc<M<Vec<PathBuf>>>, u16) {
        let got = Arc::new(M::new(Vec::new()));
        let g = got.clone();
        let mut o = Options::new(dir.to_path_buf(), Arc::new(move || shelf.clone()), Arc::new(move |p| g.lock().unwrap().push(p)));
        (o.port, o.bind, o.lifetime) = (0, Some(Ipv4Addr::LOCALHOST), lifetime);
        let d = PhoneDrop::start(o).unwrap();
        let port: u16 = d.state().unwrap().url.rsplit(':').next().unwrap().split('/').next().unwrap().parse().unwrap();
        (d, got, port)
    }

    /// One raw request; returns (status, body).
    fn call(port: u16, req: &[u8]) -> (u16, Vec<u8>) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(req).unwrap();
        // done sending: a cut-short upload ends at once instead of waiting for the timeout
        s.shutdown(std::net::Shutdown::Write).unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        let at = out.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let status = String::from_utf8_lossy(&out[..at]).split(' ').nth(1).unwrap().parse().unwrap();
        (status, out[at + 4..].to_vec())
    }

    fn put(port: u16, key: &str, name: &str, body: &[u8]) -> (u16, Vec<u8>) {
        let mut r = format!("PUT /{key}/upload?name={name} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n", body.len()).into_bytes();
        r.extend_from_slice(body);
        call(port, &r)
    }

    fn key_of(d: &PhoneDrop) -> String { d.state().unwrap().url.rsplit('/').next().unwrap().to_string() }

    #[test]
    fn end_to_end_upload_download_and_wrong_key() {
        let tmp = tempfile::tempdir().unwrap();
        let shared = tmp.path().join("hello.txt");
        fs::write(&shared, "hi phone").unwrap();
        let downloads = tmp.path().join("dl");
        let (d, got, port) = up(&downloads, vec![ShelfFile { name: "hello world.txt".into(), path: shared, size: 8 }], LIFETIME);
        let key = key_of(&d);
        assert_eq!(key.len(), 32);
        assert!(!d.state().unwrap().connected);

        assert_eq!(call(port, b"GET /nope HTTP/1.1\r\n\r\n").0, 403);
        assert_eq!(call(port, format!("GET /{}x HTTP/1.1\r\n\r\n", key).as_bytes()).0, 403);
        assert_eq!(put(port, "0123456789abcdef0123456789abcdef", "a.txt", b"x").0, 403);
        assert!(!d.state().unwrap().connected, "a wrong key is not a phone");

        let (st, page) = call(port, format!("GET /{key} HTTP/1.1\r\n\r\n").as_bytes());
        assert_eq!(st, 200);
        let page = String::from_utf8(page).unwrap();
        let link = page.split(&format!("{key}/file/")).nth(1).and_then(|r| r.split('"').next()).unwrap().to_string();
        assert!(page.contains("Send to PC") && link.len() == 16 && page.contains("hello world.txt"));
        assert!(d.state().unwrap().connected);

        let (st, body) = call(port, format!("GET /{key}/file/{link} HTTP/1.1\r\n\r\n").as_bytes());
        assert_eq!((st, body.as_slice()), (200, b"hi phone".as_slice()));
        assert_eq!(call(port, format!("GET /{key}/file/0 HTTP/1.1\r\n\r\n").as_bytes()).0, 404);

        // the name never leaves the Downloads folder; a second file of the same name gets " (1)"
        assert_eq!(put(port, &key, "..%2F..%2Fevil.txt", b"data one").0, 200);
        assert_eq!(put(port, &key, "evil.txt", b"data two").0, 200);
        assert_eq!(fs::read(downloads.join("evil.txt")).unwrap(), b"data one");
        assert_eq!(fs::read(downloads.join("evil (1).txt")).unwrap(), b"data two");
        assert!(!tmp.path().join("evil.txt").exists());
        assert_eq!(got.lock().unwrap().len(), 2);
        assert_eq!(d.state().unwrap().received, 2);
        if let Ok(z) = fs::read_to_string(format!("{}:Zone.Identifier", downloads.join("evil.txt").display())) { assert!(z.contains("ZoneId=3")) }

        // no length, empty, or cut short: nothing is kept
        assert_eq!(call(port, format!("PUT /{key}/upload?name=a HTTP/1.1\r\n\r\n").as_bytes()).0, 411);
        assert_eq!(put(port, &key, "a", b"").0, 400);
        assert_eq!(call(port, format!("PUT /{key}/upload?name=cut.bin HTTP/1.1\r\nContent-Length: 50\r\n\r\nshort").as_bytes()).0, 400);
        assert!(!downloads.join("cut.bin").exists());
        assert_eq!(call(port, format!("PUT /{key}/upload?name=big HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_UPLOAD + 1).as_bytes()).0, 413);
        assert_eq!(d.state().unwrap().received, 2);

        d.stop();
        assert!(d.state().is_none() && !d.running());
    }

    #[test]
    fn stops_by_itself_when_the_time_is_up() {
        let tmp = tempfile::tempdir().unwrap();
        let (d, _, port) = up(tmp.path(), vec![], Duration::from_millis(300));
        let left = d.state().unwrap().expires_at_ms as i64 - SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
        assert!((0..=300).contains(&left));
        // waits for the expiry (up to 5 s), not a fixed time that passes or fails by load
        for _ in 0..250 { if !d.running() { break } std::thread::sleep(Duration::from_millis(20)); }
        assert!(!d.running() && d.state().is_none());
        assert!(TcpStream::connect(("127.0.0.1", port)).is_err(), "the port is closed");
    }

    #[test]
    fn the_lifetime_is_an_hour_and_the_port_ours() {
        let o = Options::new(PathBuf::new(), Arc::new(Vec::new), Arc::new(|_| {}));
        assert_eq!((o.lifetime, o.port), (Duration::from_secs(3600), 47912));
    }

    #[test]
    fn a_busy_port_is_its_own_error() {
        let tmp = tempfile::tempdir().unwrap();
        let (_d, _, port) = up(tmp.path(), vec![], LIFETIME);
        let mut o = Options::new(tmp.path().into(), Arc::new(Vec::new), Arc::new(|_| {}));
        (o.port, o.bind) = (port, Some(Ipv4Addr::LOCALHOST));
        assert_eq!(PhoneDrop::start(o).err(), Some(DropError::PortBusy));
    }

    #[test]
    fn qr_is_a_square_with_finder_patterns() {
        let qr = qr_modules("http://192.168.100.100:47912/0123456789abcdef0123456789abcdef").unwrap();
        let n = qr.len();
        // ~61 characters at level M: version 4 (33) or 5 (37)
        assert!((29..=41).contains(&n) && n % 4 == 1, "{n}");
        assert!(qr.iter().all(|r| r.len() == n));
        // the three finder squares: a dark corner module each, but not the fourth corner
        assert!(qr[0][0] && qr[0][n - 1] && qr[n - 1][0] && !qr[n - 1][n - 1]);
    }

    #[test]
    fn keys_are_random_hex() {
        let (a, b) = (new_key().unwrap(), new_key().unwrap());
        assert!(a.len() == 32 && a.chars().all(|c| c.is_ascii_hexdigit()) && a != b);
    }
}
