//! Timed lyrics from LRCLIB (app/main/extras/lyrics.ts; lrclib.net: free, no account or key). Only the song's title,
//! artist, album and length go there, nothing about you. Every song is asked once: the answer (also "none") is kept on
//! disk in the data folder's `lyrics` folder. Blocking: the app calls it from a worker.
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

const API: &str = "https://lrclib.net/api";

/// One line of lyrics: when it is sung (ms from the start) and the words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line { pub t: i64, pub text: String }

/// The song as the media session reports it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Song { pub title: String, pub artist: String, pub album: String, pub duration_ms: i64 }

static STAMP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(\d+):(\d+(?:\.\d+)?)\]").expect("fixed pattern"));
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[[^\]]*\]").expect("fixed pattern"));
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*[(\[](official|lyric|audio|video|visualizer|hd|4k|feat\.?|ft\.?|with)[^)\]]*[)\]]").expect("fixed pattern"));
static SUFFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s+-\s+(remaster(ed)?|live|radio edit|single version|mono|stereo)\b.*$").expect("fixed pattern"));

/// "[01:02.50] words" (also several times on one line) into sorted lines. Credits and empty lines are left out.
pub fn parse_lrc(lrc: &str) -> Vec<Line> {
    let mut lines = vec![];
    for raw in lrc.lines() {
        let text = TAG.replace_all(raw, "").trim().to_string();
        if text.is_empty() { continue }
        for m in STAMP.captures_iter(raw) {
            let (min, sec): (f64, f64) = (m[1].parse().unwrap_or(0.0), m[2].parse().unwrap_or(0.0));
            lines.push(Line { t: crate::round_js((min * 60.0 + sec) * 1000.0), text: text.clone() });
        }
    }
    lines.sort_by_key(|l| l.t); // stable, like JS sort
    lines
}

/// "Song - Remastered 2011", "Song (feat. X)", "Artist - Song (Official Video)" into the plain name.
pub fn plain_title(title: &str) -> String {
    SUFFIX.replace(&BRACKETS.replace_all(title, ""), "").trim().to_string()
}

/// The line sung at `position_ms` (an index into `lines`), or None before the first.
pub fn line_at(lines: &[Line], position_ms: i64) -> Option<usize> { lines.partition_point(|l| l.t <= position_ms).checked_sub(1) }

/// What LRCLIB answered for a URL: None for "not found", an error for anything else (not cached: asked again later).
pub type Fetch = Box<dyn Fn(&str) -> Result<Option<Value>, String> + Send + Sync>;

/// The lyrics lookup with its disk cache.
pub struct Lyrics {
    dir: PathBuf,
    fetch: Fetch,
}

/// application/x-www-form-urlencoded as URLSearchParams writes it (space is +).
fn form(pairs: &[(&str, String)]) -> String {
    let enc = |s: &str| s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => (b as char).to_string(),
        b' ' => "+".into(),
        _ => format!("%{b:02X}"),
    }).collect::<String>();
    pairs.iter().map(|(k, v)| format!("{k}={}", enc(v))).collect::<Vec<_>>().join("&")
}

fn http(url: &str) -> Result<Option<Value>, String> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent("PebbleNative")
        .timeout_global(Some(Duration::from_secs(8)))
        .http_status_as_error(false)
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .build().into();
    let mut r = agent.get(url).call().map_err(|e| e.to_string())?;
    if r.status() == 404 { return Ok(None) }
    if !r.status().is_success() { return Err(format!("HTTP {}", r.status().as_u16())) }
    serde_json::from_str(&r.body_mut().read_to_string().map_err(|e| e.to_string())?).map(Some).map_err(|e| e.to_string())
}

/// FNV-1a: a stable name for the cache file (std's hasher may change between Rust versions).
fn key(artist: &str, title: &str) -> String {
    let h = format!("{artist}\n{title}").to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("{h:016x}")
}

const DAY: std::time::Duration = std::time::Duration::from_secs(86_400);
const NONE_RETRY: std::time::Duration = DAY.saturating_mul(30);
const KEEP: std::time::Duration = DAY.saturating_mul(182);

/// How long ago a file was written.
fn age(file: &Path) -> Option<std::time::Duration> { std::fs::metadata(file).ok()?.modified().ok()?.elapsed().ok() }

/// Deletes cached lyrics written more than half a year before `now`.
fn prune(dir: &Path, now: std::time::SystemTime) {
    let Ok(list) = std::fs::read_dir(dir) else { return };
    for f in list.flatten() {
        let old = f.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| now.duration_since(t).ok()).is_some_and(|a| a > KEEP);
        if old && f.path().extension().is_some_and(|e| e == "json") { let _ = std::fs::remove_file(f.path()); }
    }
}

impl Lyrics {
    /// A lookup that asks LRCLIB over HTTPS and keeps answers in `<data dir>/lyrics`.
    pub fn new(data_dir: &Path) -> Lyrics { Lyrics::with_fetch(data_dir, Box::new(http)) }

    /// The same with another way to ask (tests, so no network).
    /// Songs not looked up for half a year are deleted on the way (they come back when played).
    pub fn with_fetch(data_dir: &Path, fetch: Fetch) -> Lyrics {
        let dir = data_dir.join("lyrics");
        prune(&dir, std::time::SystemTime::now());
        Lyrics { dir, fetch }
    }

    /// The song's timed lyrics: Ok(None) when there are none (or it is not a song); Err when LRCLIB could not be
    /// reached (nothing cached, ask again next time). Cached on disk, also "none".
    pub fn get(&self, song: &Song) -> Result<Option<Vec<Line>>, String> {
        let (mut title, mut artist) = (plain_title(&song.title), song.artist.clone());
        // a browser video: "Artist - Song" in the title, the channel as artist
        if song.album.is_empty() && title.contains(" - ") {
            let mut parts = title.split(" - ");
            artist = parts.next().unwrap_or("").trim().to_string();
            title = parts.collect::<Vec<_>>().join(" - ").trim().to_string();
        }
        if title.is_empty() || artist.is_empty() { return Ok(None) }
        let file = self.dir.join(format!("{}.json", key(&artist, &title)));
        if let Some(v) = crate::read_json(&file) {
            let lines: Option<Vec<Line>> = serde_json::from_value(v["lines"].clone()).ok();
            // "none" is asked again after a month: lyrics get added to LRCLIB later
            if lines.is_some() || age(&file).is_some_and(|a| a < NONE_RETRY) { return Ok(lines) }
        }
        let lines = self.lookup(&title, &artist, &song.album, song.duration_ms)?;
        // a cache that cannot be written only means asking again
        let _ = std::fs::create_dir_all(&self.dir).and_then(|()| crate::write_json(&file, &serde_json::json!({ "artist": artist, "title": title, "lines": lines })));
        Ok(lines)
    }

    /// The exact song first, then a search (same length within 3 s when known).
    fn lookup(&self, title: &str, artist: &str, album: &str, duration_ms: i64) -> Result<Option<Vec<Line>>, String> {
        let mut q = vec![("track_name", title.to_string()), ("artist_name", artist.to_string()), ("album_name", album.to_string())];
        if duration_ms != 0 { q.push(("duration", crate::round_js(duration_ms as f64 / 1000.0).to_string())) }
        let synced = |v: &Value| v["syncedLyrics"].as_str().filter(|s| !s.is_empty()).map(str::to_string);
        if let Some(lrc) = (self.fetch)(&format!("{API}/get?{}", form(&q)))?.as_ref().and_then(synced) { return Ok(Some(parse_lrc(&lrc))) }
        let found = (self.fetch)(&format!("{API}/search?{}", form(&q[..2])))?;
        let hit = found.as_ref().and_then(Value::as_array).into_iter().flatten().find_map(|r| {
            let lrc = synced(r)?;
            let secs = r["duration"].as_f64().unwrap_or(0.0);
            (duration_ms == 0 || secs == 0.0 || (secs * 1000.0 - duration_ms as f64).abs() < 3000.0).then_some(lrc)
        });
        Ok(hit.map(|lrc| parse_lrc(&lrc)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    fn l(t: i64, text: &str) -> Line { Line { t, text: text.into() } }
    fn song() -> Song { Song { title: "Song - Remastered 2011".into(), artist: "Band".into(), album: "LP".into(), duration_ms: 200_000 } }

    #[test]
    fn lrc_parsing_several_stamps_credits_and_empty_lines_skipped_sorted() {
        assert_eq!(parse_lrc("[00:12.50]Hello\n[ar:Band]\n[00:05.00][00:20.00]Again\r\n[00:30.00]"), [l(5000, "Again"), l(12500, "Hello"), l(20000, "Again")]);
    }

    #[test]
    fn song_titles_are_cleaned_for_the_lookup() {
        assert_eq!(plain_title("Song - Remastered 2011"), "Song");
        assert_eq!(plain_title("Song (feat. Someone)"), "Song");
        assert_eq!(plain_title("Artist - Song (Official Video)"), "Artist - Song");
    }

    #[test]
    fn the_line_sung_now() {
        let lines = [l(1000, "a"), l(5000, "b"), l(9000, "c")];
        assert_eq!((line_at(&lines, 500), line_at(&lines, 5000), line_at(&lines, 99_000), line_at(&[], 5)), (None, Some(1), Some(2), None));
    }

    fn asked(fetch: impl Fn(&str) -> Result<Option<Value>, String> + Send + Sync + 'static) -> (Fetch, Arc<Mutex<Vec<String>>>) {
        let log = Arc::new(Mutex::new(vec![]));
        let l2 = log.clone();
        (Box::new(move |u| { l2.lock().unwrap().push(u.to_string()); fetch(u) }), log)
    }

    #[test]
    fn asked_once_per_song_and_cached_on_disk_also_none() {
        let d = tempfile::tempdir().unwrap();
        let (f, log) = asked(|u| Ok(Some(if u.contains("/get?") { json!({ "syncedLyrics": "[00:01.00]One\n[00:02.00]Two" }) } else { json!([]) })));
        assert_eq!(Lyrics::with_fetch(d.path(), f).get(&song()).unwrap(), Some(vec![l(1000, "One"), l(2000, "Two")]));
        assert_eq!(log.lock().unwrap()[0], "https://lrclib.net/api/get?track_name=Song&artist_name=Band&album_name=LP&duration=200");
        // from disk: no network
        let off = Lyrics::with_fetch(d.path(), Box::new(|_| Err("should come from disk".into())));
        assert_eq!(off.get(&song()).unwrap().unwrap().len(), 2);
        // a browser video: "Artist - Song" in the title; nothing found is cached too
        let (f, log) = asked(|_| Ok(None));
        let c = Lyrics::with_fetch(d.path(), f);
        let video = Song { title: "Other Band - Hit (Official Video)".into(), artist: "SomeChannel".into(), album: String::new(), duration_ms: 0 };
        assert_eq!(c.get(&video).unwrap(), None);
        assert_eq!(log.lock().unwrap().last().unwrap(), "https://lrclib.net/api/search?track_name=Hit&artist_name=Other+Band");
        let n = log.lock().unwrap().len();
        assert_eq!(c.get(&video).unwrap(), None);
        assert_eq!(log.lock().unwrap().len(), n);
        // "none" a month later is asked again; half a year later it is pruned
        let file = d.path().join("lyrics").join(format!("{}.json", key("Other Band", "Hit")));
        let month_ago = std::time::SystemTime::now() - DAY.saturating_mul(40);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(month_ago).unwrap();
        assert_eq!(c.get(&video).unwrap(), None);
        assert!(log.lock().unwrap().len() > n);
        prune(&d.path().join("lyrics"), std::time::SystemTime::now() + DAY.saturating_mul(400));
        assert!(!file.exists());
        // not a song
        assert_eq!(c.get(&Song::default()).unwrap(), None);
    }

    #[test]
    fn the_search_wants_the_same_length_within_3_seconds() {
        let d = tempfile::tempdir().unwrap();
        let (f, _) = asked(|u| Ok(if u.contains("/get?") { None } else { Some(json!([
            { "syncedLyrics": "[00:01.00]Wrong", "duration": 250 },
            { "syncedLyrics": null, "duration": 200 },
            { "syncedLyrics": "[00:01.00]Right", "duration": 201.5 }
        ])) }));
        assert_eq!(Lyrics::with_fetch(d.path(), f).get(&song()).unwrap(), Some(vec![l(1000, "Right")]));
    }

    #[test]
    fn a_failed_lookup_is_not_cached_so_it_is_asked_again_later() {
        let d = tempfile::tempdir().unwrap();
        let (f, _) = asked(|_| Err("offline".into()));
        assert_eq!(Lyrics::with_fetch(d.path(), f).get(&song()), Err("offline".into()));
        let (f, _) = asked(|_| Ok(Some(json!({ "syncedLyrics": "[00:01.00]Back" }))));
        assert_eq!(Lyrics::with_fetch(d.path(), f).get(&song()).unwrap(), Some(vec![l(1000, "Back")]));
    }
}
