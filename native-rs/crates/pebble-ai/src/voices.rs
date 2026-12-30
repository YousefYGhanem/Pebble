//! Natural voices for reading Pip's answers aloud (app/main/voices.ts): Piper (offline neural speech, MIT), an optional
//! download. Choosing "Natural" fetches the engine once (its last Windows build, checked against this SHA-256); each
//! language's voice comes the first time an answer in it is read (about 60 MB, checked against the list's MD5).
//! Nothing is sent anywhere to speak: the voice runs on this PC. Blocking: call it from a worker.
use md5::Md5;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

const HUB: &str = "https://huggingface.co/rhasspy/piper-voices/resolve/main/";
const ENGINE_URL: &str = "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip";
const ENGINE_SHA256: &str = "f3c58906402b24f3a96d92145f58acba6d86c9b5db896d207f78dc80811efcea";
const NO_WINDOW: u32 = 0x0800_0000;
/// The voice for a language where there is a choice: clear licences first (public domain, CC0, CC BY).
const PICK: &[(&str, &str)] = &[
    ("en", "en_US-kristin-medium"), ("ar", "ar_JO-kareem-medium"), ("fr", "fr_FR-siwis-medium"), ("es", "es_ES-davefx-medium"), ("de", "de_DE-thorsten-medium"),
    ("it", "it_IT-paola-medium"), ("pt", "pt_BR-faber-medium"), ("nl", "nl_NL-mls-medium"), ("ru", "ru_RU-irina-medium"), ("zh", "zh_CN-huayan-medium"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineState { Missing, Downloading, Ready, Failed }

pub struct Voices {
    dir: PathBuf,
    engine: PathBuf,
    installing: AtomicBool,
    failed: Mutex<String>,
    catalog: Mutex<Option<Value>>,
    /// one voice download at a time (a second ask for the same voice then finds it there)
    downloading: Mutex<()>,
    on_change: Box<dyn Fn() + Send + Sync>,
}

fn failed(why: &str) -> String { pebble_core::t("x.voice.failed", &[("why", why)]) }

fn hex(bytes: &[u8]) -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() }

fn fetch(url: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    let mut res = crate::providers::agent(Some(timeout)).get(url).call().map_err(|e| failed(&e.to_string()))?;
    if !res.status().is_success() { return Err(failed(res.status().as_str())) }
    let mut data = vec![];
    res.body_mut().as_reader().read_to_end(&mut data).map_err(|e| failed(&e.to_string()))?;
    Ok(data)
}

/// A big file to `path`, picking up where a dropped or timed-out try stopped (a Range request from what is there):
/// up to 5 tries of 10 minutes each, so a slow line gets there instead of starting over every time.
fn fetch_to(url: &str, path: &Path) -> Result<(), String> {
    let mut last = String::new();
    for _ in 0..5 {
        let have = std::fs::metadata(path).map_or(0, |m| m.len());
        let req = crate::providers::agent(Some(Duration::from_secs(600))).get(url);
        let req = if have > 0 { req.header("range", format!("bytes={have}-")) } else { req };
        let mut res = match req.call() { Ok(r) => r, Err(e) => { last = failed(&e.to_string()); continue } };
        let status = res.status().as_u16();
        if status == 416 && have > 0 { return Ok(()) } // all of it is here already
        if !res.status().is_success() { return Err(failed(&status.to_string())) }
        // 206: the rest, after what is there; 200: the server sent all of it again
        let mut file = std::fs::OpenOptions::new().create(true).write(true).append(status == 206).truncate(status != 206).open(path).map_err(|e| e.to_string())?;
        match std::io::copy(&mut res.body_mut().as_reader(), &mut file) {
            Ok(_) => return Ok(()),
            Err(e) => last = failed(&e.to_string()),
        }
    }
    Err(last)
}

/// A voice's settings for the 2023 engine: newer voices list a few two-letter phonemes ("aɪ") that it refuses to load;
/// it reads phonemes one letter at a time, so it never asks for those and they can go.
pub fn for_this_engine(json: &[u8]) -> Vec<u8> {
    let Ok(mut config) = serde_json::from_slice::<Value>(json) else { return json.to_vec() };
    let Some(map) = config.get_mut("phoneme_id_map").and_then(Value::as_object_mut) else { return json.to_vec() };
    map.retain(|k, _| k.chars().count() == 1);
    config.to_string().into_bytes()
}

/// The voice for a language: the chosen one when the list has it (or before the list is here), else the language's
/// medium, high or first voice.
fn pick(catalog: Option<&Value>, lang: &str) -> Option<String> {
    if let Some((_, v)) = PICK.iter().find(|(l, _)| *l == lang) && catalog.is_none_or(|c| c.get(v).is_some()) { return Some(v.to_string()) }
    let all: Vec<(&String, &Value)> = catalog?.as_object()?.iter().filter(|(_, v)| v["language"]["family"] == lang).collect();
    let q = |quality: &str| all.iter().find(|(_, v)| v["quality"] == quality);
    q("medium").or_else(|| q("high")).or(all.first()).map(|(k, _)| k.to_string())
}

impl Voices {
    /// Everything goes in `dir` (the data folder's `voices`); `on_change` runs when the engine's state changes.
    pub fn new(dir: &Path, on_change: impl Fn() + Send + Sync + 'static) -> Voices {
        Voices { dir: dir.into(), engine: dir.join("piper"), installing: AtomicBool::new(false), failed: Mutex::default(), catalog: Mutex::default(), downloading: Mutex::default(), on_change: Box::new(on_change) }
    }

    /// The engine is downloaded.
    pub fn available(&self) -> bool { self.engine.join("piper.exe").exists() }

    pub fn state(&self) -> EngineState {
        if self.available() { EngineState::Ready }
        else if self.installing.load(Ordering::Relaxed) { EngineState::Downloading }
        else if !self.failed().is_empty() { EngineState::Failed }
        else { EngineState::Missing }
    }

    /// Why the last engine download failed ("" when it did not).
    pub fn failed(&self) -> String { self.failed.lock().unwrap_or_else(|e| e.into_inner()).clone() }

    /// Downloads the engine once (about 22 MB, 38 MB unpacked), checked, into `dir\piper`. Returns at once when it is
    /// there or another thread is getting it; a failure is kept for `failed()` (Settings shows it, with Try again).
    pub fn install(&self) { self.install_from(ENGINE_URL, ENGINE_SHA256) }

    fn install_from(&self, url: &str, sha256: &str) {
        if self.available() || self.installing.swap(true, Ordering::Relaxed) { return }
        self.failed.lock().unwrap_or_else(|e| e.into_inner()).clear();
        (self.on_change)();
        let result = self.unpack(url, sha256);
        match &result {
            Ok(()) => pebble_core::info!("voices", "natural voices engine ready"),
            Err(e) => { pebble_core::warn!("voices", "voices engine: {e}"); *self.failed.lock().unwrap_or_else(|e| e.into_inner()) = e.clone(); }
        }
        self.installing.store(false, Ordering::Relaxed);
        (self.on_change)();
    }

    fn unpack(&self, url: &str, sha256: &str) -> Result<(), String> {
        let zip = fetch(url, Duration::from_secs(600))?;
        if hex(&Sha256::digest(&zip)) != sha256 { return Err(pebble_core::t("x.voice.mismatch", &[])) }
        let io = |e: std::io::Error| e.to_string();
        std::fs::create_dir_all(&self.dir).map_err(io)?;
        let (file, out) = (self.dir.join("piper.zip"), self.dir.join("piper-unzip"));
        std::fs::write(&file, &zip).map_err(io)?;
        let _ = std::fs::remove_dir_all(&out);
        let q = |p: &Path| format!("'{}'", p.display().to_string().replace('\'', "''"));
        let ok = Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", &format!("Expand-Archive -LiteralPath {} -DestinationPath {} -Force", q(&file), q(&out))])
            .creation_flags(NO_WINDOW).status().is_ok_and(|s| s.success());
        if !ok { return Err(pebble_core::t("x.voice.unpack", &[])) }
        let _ = std::fs::remove_dir_all(&self.engine);
        std::fs::rename(out.join("piper"), &self.engine).map_err(io)?; // the zip holds one folder, piper/
        let _ = std::fs::remove_dir_all(&out);
        let _ = std::fs::remove_file(&file);
        Ok(())
    }

    /// That language's voice is already on this PC (else the first `speak` downloads it: tell the user).
    pub fn has(&self, lang: &str) -> bool {
        pick(self.catalog.lock().unwrap_or_else(|e| e.into_inner()).as_ref(), lang).is_some_and(|v| self.dir.join(format!("{v}.onnx")).exists())
    }

    /// Reads `text` in that language into a WAV file; Ok(false) when there is no voice for the language.
    pub fn speak(&self, text: &str, lang: &str, wav: &Path) -> Result<bool, String> {
        self.load_catalog()?;
        let Some(voice) = pick(self.catalog.lock().unwrap_or_else(|e| e.into_inner()).as_ref(), lang) else { return Ok(false) };
        let model = self.download(&voice)?;
        let mut p = Command::new(self.engine.join("piper.exe")).arg("--model").arg(&model).arg("--output_file").arg(wav)
            .current_dir(&self.engine).creation_flags(NO_WINDOW).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped())
            .spawn().map_err(|e| format!("piper: {e}"))?;
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut stdin = p.stdin.take().expect("piped");
        let writer = std::thread::spawn(move || { let _ = stdin.write_all(text.as_bytes()); });
        let out = p.wait_with_output().map_err(|e| format!("piper: {e}"))?;
        let _ = writer.join();
        if out.status.success() { return Ok(true) }
        let err = String::from_utf8_lossy(&out.stderr);
        let tail: String = err.trim().chars().rev().take(500).collect::<Vec<_>>().into_iter().rev().collect();
        Err(format!("piper {}: {tail}", out.status.code().unwrap_or(-1)))
    }

    /// The list of voices (once; kept on disk, and fetched again after a month).
    fn load_catalog(&self) -> Result<(), String> {
        let mut catalog = self.catalog.lock().unwrap_or_else(|e| e.into_inner());
        if catalog.is_some() { return Ok(()) }
        let file = self.dir.join("voices.json");
        let fresh = std::fs::metadata(&file).and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|age| age < Duration::from_secs(30 * 86_400)));
        if fresh && let Some(v) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()) { *catalog = Some(v); return Ok(()) }
        let data = fetch(&format!("{HUB}voices.json"), Duration::from_secs(30)).map_err(|e| format!("voices list: {e}"))?;
        *catalog = Some(serde_json::from_slice(&data).map_err(|e| format!("voices list: {e}"))?);
        let _ = std::fs::create_dir_all(&self.dir);
        let _ = std::fs::write(&file, data);
        Ok(())
    }

    /// The voice's model and its settings, each checked against the list's MD5; the model's path.
    fn download(&self, voice: &str) -> Result<PathBuf, String> {
        let model = self.dir.join(format!("{voice}.onnx"));
        let ready = || model.exists() && self.dir.join(format!("{voice}.onnx.json")).exists();
        if ready() { return Ok(model) }
        let _one = self.downloading.lock().unwrap_or_else(|e| e.into_inner());
        if ready() { return Ok(model) }
        let files: Vec<(String, String)> = self.catalog.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
            .and_then(|c| c[voice]["files"].as_object())
            .map(|f| f.iter().filter(|(k, _)| k.ends_with(".onnx") || k.ends_with(".onnx.json")).map(|(k, v)| (k.clone(), v["md5_digest"].as_str().unwrap_or("").to_string())).collect())
            .unwrap_or_default();
        if files.is_empty() { return Err(format!("{voice}: not in the voices list")) }
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        for (remote, md5) in files {
            let local = self.dir.join(remote.rsplit('/').next().unwrap_or(&remote));
            let dl = local.with_extension("download");
            fetch_to(&format!("{HUB}{remote}"), &dl).map_err(|e| format!("{voice}: {e}"))?;
            let data = std::fs::read(&dl).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_file(&dl);
            if hex(&Md5::digest(&data)) != md5 { return Err(format!("{voice}: {}", pebble_core::t("x.voice.mismatch", &[]))) }
            let part = local.with_extension("part");
            std::fs::write(&part, if remote.ends_with(".json") { for_this_engine(&data) } else { data }).map_err(|e| e.to_string())?;
            std::fs::rename(&part, &local).map_err(|e| e.to_string())?;
        }
        pebble_core::info!("voices", "voice {voice} ready");
        Ok(model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn two_letter_phonemes_go_for_the_2023_engine() {
        let out: Value = serde_json::from_slice(&for_this_engine(json!({ "audio": { "sample_rate": 22050 }, "phoneme_id_map": { "a": [1], "aɪ": [2], "ɪ": [3] } }).to_string().as_bytes())).unwrap();
        assert_eq!(out["phoneme_id_map"], json!({ "a": [1], "ɪ": [3] }));
        assert_eq!(out["audio"]["sample_rate"], 22050);
        assert_eq!(for_this_engine(b"{\"x\":1}"), b"{\"x\":1}");
    }

    #[test]
    fn a_voice_per_language() {
        assert_eq!(pick(None, "en").as_deref(), Some("en_US-kristin-medium"));
        assert_eq!(pick(None, "sv"), None);
        let c = json!({
            "sv_SE-a-low": { "language": { "family": "sv" }, "quality": "low" },
            "sv_SE-b-high": { "language": { "family": "sv" }, "quality": "high" },
            "sv_SE-c-medium": { "language": { "family": "sv" }, "quality": "medium" },
            "en_GB-x-medium": { "language": { "family": "en" }, "quality": "medium" },
            "fi_FI-z-low": { "language": { "family": "fi" }, "quality": "low" }
        });
        assert_eq!(pick(Some(&c), "sv").as_deref(), Some("sv_SE-c-medium"));
        assert_eq!(pick(Some(&c), "en").as_deref(), Some("en_GB-x-medium")); // the chosen one is not in this list
        assert_eq!(pick(Some(&c), "fi").as_deref(), Some("fi_FI-z-low"));
        assert_eq!(pick(Some(&c), "xx"), None);
    }

    #[test]
    fn an_engine_download_that_does_not_match_its_hash_fails_and_says_so() {
        let d = tempfile::tempdir().unwrap();
        let (url, _) = crate::providers::tests::serve("HTTP/1.1 200 OK\r\ncontent-length: 4\r\nconnection: close\r\n\r\nnope");
        let changes = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let c = changes.clone();
        let v = Voices::new(d.path(), move || { c.fetch_add(1, Ordering::Relaxed); });
        assert_eq!(v.state(), EngineState::Missing);
        v.install_from(&url, ENGINE_SHA256);
        assert_eq!((v.state(), v.failed().as_str()), (EngineState::Failed, "the download does not match"));
        assert_eq!(changes.load(Ordering::Relaxed), 2);
        assert!(!v.has("en"));
        assert_eq!(hex(&Sha256::digest(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(&Md5::digest(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
    }
}
