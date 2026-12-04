// One log file (logs\pebble.log, the previous one kept as pebble.old.log once it passes 1 MB), as in app/main/log.ts.
// Secrets never reach it: tokens, API keys and bearer headers are masked before writing.
use regex::Regex;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const MAX: u64 = 1024 * 1024;
static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn redact(text: &str) -> String {
    static RULES: OnceLock<[(Regex, &str); 4]> = OnceLock::new();
    let rules = RULES.get_or_init(|| [
        (Regex::new(r"\b[a-f0-9]{48}\b").unwrap(), "[token]"),
        (Regex::new(r"\b(sk|ghp|gho|github_pat)[-_][A-Za-z0-9_-]{8,}").unwrap(), "[key]"),
        (Regex::new(r"(?i)\bBearer\s+\S+").unwrap(), "Bearer [hidden]"),
        (Regex::new(r#"(?i)((?:api[_-]?key|token|authorization|password)["']?\s*[=:]\s*["']?)[^\s"',;&]+"#).unwrap(), "${1}[hidden]"),
    ]);
    let mut out = text.to_string();
    for (re, with) in rules { out = re.replace_all(&out, *with).into_owned(); }
    out
}

pub fn init(dir: &Path) -> PathBuf {
    let _ = std::fs::create_dir_all(dir);
    let file = dir.join("pebble.log");
    if std::fs::metadata(&file).is_ok_and(|m| m.len() > MAX) { let _ = std::fs::rename(&file, dir.join("pebble.old.log")); }
    *FILE.lock().unwrap() = Some(file.clone());
    file
}

pub fn write(level: &str, scope: &str, text: &str) {
    let line = redact(&format!("{} {level} [{scope}] {text}", crate::time::iso_now()));
    eprintln!("{line}");
    if let Some(f) = FILE.lock().unwrap().as_ref()
        && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f) { let _ = writeln!(f, "{line}"); }
}

#[macro_export]
macro_rules! info { ($scope:expr, $($a:tt)*) => { $crate::log::write("INFO", $scope, &format!($($a)*)) } }
#[macro_export]
macro_rules! warn { ($scope:expr, $($a:tt)*) => { $crate::log::write("WARN", $scope, &format!($($a)*)) } }
#[macro_export]
macro_rules! error { ($scope:expr, $($a:tt)*) => { $crate::log::write("ERROR", $scope, &format!($($a)*)) } }

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn secrets_are_masked() {
        assert_eq!(redact(&format!("hub token {}", "ab".repeat(24))), "hub token [token]");
        assert_eq!(redact("key ghp_abcdefgh12345"), "key [key]");
        assert_eq!(redact("sent Bearer xyz.123"), "sent Bearer [hidden]");
        assert_eq!(redact(r#"{"apiKey": "s3cret"}"#), r#"{"apiKey": "[hidden]"}"#);
        assert_eq!(redact("password=hunter2&x=1"), "password=[hidden]&x=1");
        assert_eq!(redact("nothing here"), "nothing here");
    }
}
