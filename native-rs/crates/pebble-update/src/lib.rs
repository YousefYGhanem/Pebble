// Updates for Pebble Native: find a newer `native-v*` GitHub pre-release, download its installer, check the ed25519
// signature, and run the installer once the app has quit.
//
// Signature format: `PebbleNative-Setup-<version>.exe.sig2` holds the 64-byte ed25519 signature of `release_message`
// (the product, the version and the installer's SHA-256), as 128 hex characters (like the keys, so everything is plain
// text): an older signed installer can't pass for a newer release. The `.sig` next to it signs the bytes alone; it is
// only for copies from before 0.7.1 and is no longer read here. The public key is compiled in from
// `update-key.pub`, so updates are verified even before the installer is code-signed.
use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use std::fmt;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const RELEASES_URL: &str = "https://api.github.com/repos/YousefYGhanem/Pebble/releases?per_page=30";
const TAG_PREFIX: &str = "native-v";
const PUBLIC_KEY: &str = include_str!("../update-key.pub");
pub const PRODUCT: &str = "pebble-native";

/// What a `.sig2` signs: never a valid installer (those start with "MZ"), so the two kinds of signature can't stand
/// in for each other.
pub fn release_message(product: &str, version: &str, installer: &[u8]) -> Vec<u8> {
    format!("pebble-update\n{product}\n{version}\n{}", hex_encode(&Sha256::digest(installer))).into_bytes()
}

#[derive(Debug)]
pub struct Error(String);
pub type Result<T> = std::result::Result<T, Error>;

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}

fn err<T>(msg: impl Into<String>) -> Result<T> {
    Err(Error(msg.into()))
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error(e.to_string())
    }
}
impl From<ureq::Error> for Error {
    fn from(e: ureq::Error) -> Self {
        Error(e.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub installer_url: String,
    pub sig_url: String,
}

#[derive(serde::Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}
#[derive(serde::Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

/// The newest native release above `current`, or None when up to date.
pub fn latest(current: &str) -> Result<Option<Release>> {
    let body = agent()
        .get(RELEASES_URL)
        .header("Accept", "application/vnd.github+json")
        .call()?
        .body_mut()
        .read_to_string()?;
    parse_latest(&body, current)
}

/// The pure half of `latest`: pick the highest `native-v` release above `current` from the API's JSON. Releases
/// without both the installer and its `.sig2` are skipped, so a half-uploaded release never offers a broken update.
pub fn parse_latest(json: &str, current: &str) -> Result<Option<Release>> {
    let current = semver::Version::parse(current).map_err(|e| Error(format!("bad current version {current}: {e}")))?;
    let releases: Vec<GhRelease> = serde_json::from_str(json).map_err(|e| Error(format!("bad releases JSON: {e}")))?;
    let mut best: Option<(semver::Version, Release)> = None;
    for r in releases.into_iter().filter(|r| !r.draft) {
        let Some(tag) = r.tag_name.strip_prefix(TAG_PREFIX) else { continue };
        let Ok(version) = semver::Version::parse(tag) else { continue };
        if version <= current || best.as_ref().is_some_and(|(b, _)| *b >= version) {
            continue;
        }
        let find = |name: &str| r.assets.iter().find(|a| a.name == name).map(|a| a.browser_download_url.clone());
        let installer = format!("PebbleNative-Setup-{tag}.exe");
        let (Some(installer_url), Some(sig_url)) = (find(&installer), find(&format!("{installer}.sig2"))) else {
            continue;
        };
        let release = Release { version: tag.to_string(), notes: r.body.unwrap_or_default(), installer_url, sig_url };
        best = Some((version, release));
    }
    Ok(best.map(|(_, r)| r))
}

fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .user_agent("PebbleNative")
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
}

/// Download the installer and its signature into `dir`, check it against the compiled-in public key, and return the
/// installer's path. On a bad signature the file is deleted and this errors. `progress(done, total)` is called as
/// bytes arrive.
pub fn download(release: &Release, dir: &Path, progress: impl FnMut(u64, Option<u64>)) -> Result<PathBuf> {
    download_with_key(release, dir, &parse_key_file(PUBLIC_KEY)?, progress)
}

fn download_with_key(release: &Release, dir: &Path, key: &VerifyingKey, progress: impl FnMut(u64, Option<u64>)) -> Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let agent = agent();
    let sig = agent.get(&release.sig_url).call()?.body_mut().read_to_string()?;
    let mut resp = agent.get(&release.installer_url).call()?;
    let total = resp.body().content_length();
    // the installer is tens of MB at most; ureq's 10 MB default read limit doesn't apply to a streaming reader
    let reader = resp.body_mut().with_config().limit(u64::MAX).reader();
    let path = dir.join(format!("PebbleNative-Setup-{}.exe", release.version));
    save_verified(reader, total, &path, &release.version, &sig, key, progress)?;
    Ok(path)
}

/// Stream `reader` to `path`, verifying before it appears under its final name; a bad file is deleted.
fn save_verified(mut reader: impl Read, total: Option<u64>, path: &Path, version: &str, sig: &str, key: &VerifyingKey, mut progress: impl FnMut(u64, Option<u64>)) -> Result<()> {
    let part = path.with_extension("exe.part");
    let result = (|| {
        let mut out = std::fs::File::create(&part)?;
        let (mut buf, mut done) = (vec![0u8; 64 * 1024], 0u64);
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
            done += n as u64;
            progress(done, total);
        }
        drop(out);
        verify(&release_message(PRODUCT, version, &std::fs::read(&part)?), sig, key)?;
        std::fs::rename(&part, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

/// Check a hex ed25519 signature of `data`.
pub fn verify(data: &[u8], sig_hex: &str, key: &VerifyingKey) -> Result<()> {
    let bytes = hex_decode(sig_hex.trim())?;
    let sig = Signature::from_slice(&bytes).map_err(|_| Error("signature is not 64 bytes".into()))?;
    key.verify_strict(data, &sig).map_err(|_| Error("the installer's signature does not match".into()))
}

/// A public key file: hex, with `#` comment lines allowed.
pub fn parse_key_file(text: &str) -> Result<VerifyingKey> {
    let hex: String = text.lines().filter(|l| !l.trim_start().starts_with('#')).collect::<String>().split_whitespace().collect();
    let bytes: [u8; 32] = hex_decode(&hex)?.try_into().map_err(|_| Error("public key is not 32 bytes".into()))?;
    VerifyingKey::from_bytes(&bytes).map_err(|_| Error("public key is not a valid ed25519 key".into()))
}

pub fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hex_decode(s: &str) -> Result<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return err("not valid hex");
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|_| Error("not valid hex".into()))).collect()
}

/// Run the installer silently once the app has gone. Call this right before quitting. A hidden `cmd` waits about three
/// seconds (ping, because `timeout` needs a console) so the app's exe is unlocked, then runs `installer /S`; it is
/// detached, so it outlives us. The installer also asks a running copy to quit, as a second line of defence.
pub fn install_on_quit(installer: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x8;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x200;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("cmd")
        .raw_arg(install_command_line(installer)?)
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
        .spawn()?;
    Ok(())
}

// cmd strips the outer quotes of the /c string, leaving the inner quoted path intact
fn install_command_line(installer: &Path) -> Result<String> {
    let p = installer.display().to_string();
    if p.contains('"') {
        return err("installer path contains a quote");
    }
    Ok(format!("/c \"ping -n 4 127.0.0.1 >nul & \"{p}\" /S\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    const FIXTURE: &str = include_str!("../tests/releases.json");

    #[test]
    fn picks_the_highest_native_release_above_current() {
        let r = parse_latest(FIXTURE, "0.1.0").unwrap().unwrap();
        // 0.3.0-rc.1 < 0.3.0, the draft 0.9.0 and the Electron v0.5.3 are ignored, 0.4.0 has no signature and 0.5.0
        // only the old one
        assert_eq!(r.version, "0.3.0");
        assert_eq!(r.notes, "Third.");
        assert!(r.installer_url.ends_with("/PebbleNative-Setup-0.3.0.exe"));
        assert!(r.sig_url.ends_with("/PebbleNative-Setup-0.3.0.exe.sig2"));
    }

    #[test]
    fn prerelease_suffixes_order_correctly() {
        assert_eq!(parse_latest(FIXTURE, "0.2.0-beta.1").unwrap().unwrap().version, "0.3.0");
        assert_eq!(parse_latest(FIXTURE, "0.3.0-rc.1").unwrap().unwrap().version, "0.3.0");
    }

    #[test]
    fn nothing_when_up_to_date() {
        assert_eq!(parse_latest(FIXTURE, "0.3.0").unwrap(), None);
        assert_eq!(parse_latest(FIXTURE, "1.0.0").unwrap(), None);
        assert!(parse_latest("not json", "0.1.0").is_err());
        assert!(parse_latest("[]", "x").is_err());
    }

    fn key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    #[test]
    fn hex_round_trips() {
        assert_eq!(hex_decode(&hex_encode(&[0, 15, 255])).unwrap(), [0, 15, 255]);
        assert!(hex_decode("abc").is_err());
        assert!(hex_decode("zz").is_err());
    }

    #[test]
    fn key_files_allow_comments() {
        let k = key().verifying_key();
        let text = format!("# the real key replaces this\n{}\n", hex_encode(k.as_bytes()));
        assert_eq!(parse_key_file(&text).unwrap(), k);
        assert!(parse_key_file("# nothing").is_err());
        parse_key_file(PUBLIC_KEY).expect("the checked-in key parses");
    }

    #[test]
    fn verify_accepts_good_and_rejects_bad() {
        let sig = hex_encode(&key().sign(b"data").to_bytes());
        let vk = key().verifying_key();
        verify(b"data", &format!("{sig}\n"), &vk).unwrap();
        assert!(verify(b"other", &sig, &vk).is_err());
        assert!(verify(b"data", "abcd", &vk).is_err());
        assert!(verify(b"data", &sig, &SigningKey::from_bytes(&[8u8; 32]).verifying_key()).is_err());
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pebble-update-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn save_verified_keeps_a_good_file_and_reports_progress() {
        let dir = temp("good");
        let path = dir.join("PebbleNative-Setup-1.exe");
        let data = vec![5u8; 200_000];
        let sig = hex_encode(&key().sign(&release_message(PRODUCT, "1.0.0", &data)).to_bytes());
        let mut last = (0, None);
        save_verified(&data[..], Some(200_000), &path, "1.0.0", &sig, &key().verifying_key(), |d, t| last = (d, t)).unwrap();
        assert_eq!(last, (200_000, Some(200_000)));
        assert_eq!(std::fs::read(&path).unwrap(), data);
        assert!(!path.with_extension("exe.part").exists());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn save_verified_deletes_a_bad_file() {
        let dir = temp("bad");
        let path = dir.join("PebbleNative-Setup-1.exe");
        let sig = hex_encode(&key().sign(&release_message(PRODUCT, "1.0.0", b"the real installer")).to_bytes());
        assert!(save_verified(&b"tampered"[..], None, &path, "1.0.0", &sig, &key().verifying_key(), |_, _| {}).is_err());
        assert!(!path.exists() && !path.with_extension("exe.part").exists());
        // the right installer, offered as another version (an old signed installer passed off as new): refused
        assert!(save_verified(&b"the real installer"[..], None, &path, "2.0.0", &sig, &key().verifying_key(), |_, _| {}).is_err());
        assert!(!path.exists());
        // a signature over the bytes alone (the old .sig) doesn't pass either
        let old = hex_encode(&key().sign(b"the real installer").to_bytes());
        assert!(save_verified(&b"the real installer"[..], None, &path, "1.0.0", &old, &key().verifying_key(), |_, _| {}).is_err());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn install_command_runs_the_installer_silently_after_a_delay() {
        let c = install_command_line(Path::new(r"C:\Users\A B\Setup.exe")).unwrap();
        assert_eq!(c, r#"/c "ping -n 4 127.0.0.1 >nul & "C:\Users\A B\Setup.exe" /S""#);
        assert!(install_command_line(Path::new("a\"b")).is_err());
    }
}
