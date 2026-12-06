// Report a problem: a new issue on GitHub (.github/ISSUE_TEMPLATE/problem-native.yml, labelled bug and rust) filled in
// through the link. Nothing is posted from the app: the person reads it on GitHub and presses Create there.
use regex::{NoExpand, Regex};
use std::path::Path;

/// Pip's free AI: a title for the issue, and the description with its spelling fixed (the same words as Electron Pebble's
/// app/main/report.ts).
pub const TIDY_PROMPT: &str = r#"You tidy bug reports for Pebble, a Windows app. Reply with JSON only, no other words: {"title": "...", "text": "..."}.
title: a short, specific issue title in English that says what goes wrong (at most 70 characters, no period at the end, no "Bug:" or kind prefix).
text: the user's description with spelling, grammar, capital letters and punctuation fixed, in the language it was written in. Keep its meaning, every detail, its line breaks, and any file paths, error messages, numbers and code exactly as written. Add nothing and leave nothing out."#;

/// The AI's answer, checked: a title only if it is one short line, the fixed text only if it is still about as long as
/// the person's own. Returns (title, text).
pub fn parse_tidy(answer: &str, text: &str) -> (Option<String>, String) {
    let text = text.trim();
    let j = match (answer.find('{'), answer.rfind('}')) {
        (Some(a), Some(b)) if a < b => serde_json::from_str::<serde_json::Value>(&answer[a..=b]).unwrap_or_default(),
        _ => serde_json::Value::Null,
    };
    let title = j["title"].as_str().unwrap_or("").trim().trim_start_matches(['"', '\'']).trim_end_matches(['"', '\'', '.']).trim().to_string();
    let fixed = j["text"].as_str().unwrap_or("").trim();
    let (n, m) = (text.chars().count() as f32, fixed.chars().count() as f32);
    let title = (!title.is_empty() && !title.contains('\n') && title.chars().count() <= 90).then_some(title);
    let fixed = if !fixed.is_empty() && m >= n * 0.6 && m <= n * 1.6 + 20.0 { fixed } else { text };
    (title, fixed.to_string())
}

/// The person's user folder as ~ (the AI and the report never see it).
pub fn hide_home(s: &str) -> String { hider(&std::env::var("USERPROFILE").unwrap_or_default())(s) }

/// GitHub refuses very long new-issue links; the log is trimmed to keep the whole link under this.
pub const MAX_URL: usize = 7500;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Crash, Slow, Broken, Other }

impl Kind {
    fn title(self) -> &'static str {
        match self { Kind::Crash => "Crash", Kind::Slow => "Slow or stutters", Kind::Broken => "Doesn't work", Kind::Other => "Problem" }
    }
}

/// Percent-encodes every byte but the unreserved ones.
fn enc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { o.push(b as char) } else { o.push_str(&format!("%{b:02X}")) }
    }
    o
}

/// The user folder (either slash) becomes ~; Windows paths ignore case.
fn hider(home: &str) -> impl Fn(&str) -> String {
    let home = home.trim_end_matches(['\\', '/']);
    let re = (!home.is_empty()).then(|| {
        let fwd = home.replace('\\', "/");
        Regex::new(&format!("(?i)({}|{})", regex::escape(home), regex::escape(&fwd))).unwrap()
    });
    move |s: &str| match &re { Some(re) => re.replace_all(s, NoExpand("~")).into_owned(), None => s.to_string() }
}

pub(crate) fn windows_version() -> String {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
    let mut v = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    // SAFETY: v is a valid, sized OSVERSIONINFOW.
    if unsafe { RtlGetVersion(&mut v) }.is_ok() { format!("{}.{}.{}", v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber) } else { "unknown".into() }
}

/// The GitHub problem form link. `version` is Native's, e.g. "0.6.0"; `title` is the one Pip's free AI wrote.
pub fn url(kind: Kind, title: Option<&str>, description: &str, diagnostics: Option<&str>, log_lines: Option<&[String]>, version: &str) -> String {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    build(kind, title, description, diagnostics, log_lines, &format!("Pebble Native {version} on Windows {}", windows_version()), &home)
}

fn build(kind: Kind, title: Option<&str>, description: &str, diagnostics: Option<&str>, log_lines: Option<&[String]>, app: &str, home: &str) -> String {
    let hide = hider(home);
    let mut what = hide(description.trim());
    let first: String = match title { Some(t) => hide(t), None => what.lines().next().unwrap_or("").chars().take(80).collect() };
    let title = format!("{}: {}", kind.title(), if first.is_empty() { "describe it here" } else { &first });
    let mut diag = hide(diagnostics.unwrap_or(""));
    let mut lines: Vec<String> = log_lines.unwrap_or(&[]).iter().map(|l| hide(l)).collect();
    let make = |what: &str, diag: &str, log: &str| format!(
        "https://github.com/YousefYGhanem/Pebble/issues/new?template=problem-native.yml&title={}&what={}&version={}&diagnostics={}&log={}",
        enc(&title), enc(what), enc(app), enc(diag), enc(log));
    // the newest lines matter most: drop the oldest until the link fits
    while lines.len() > 1 && make(&what, &diag, &lines.join("\n")).len() > MAX_URL { lines.drain(..lines.len().div_ceil(8)); }
    let full = make(&what, &diag, &lines.join("\n"));
    if full.len() <= MAX_URL { return full }
    // still too long: the description stays, the rest can be pasted on GitHub
    diag.clear();
    // shortcut: cuts the description word-blind, fine for a link that only has to open
    while make(&what, "", "").len() > MAX_URL && !what.is_empty() { what = what.chars().take(what.chars().count() * 9 / 10).collect(); }
    make(&what, "", "")
}

/// The log's last lines (already free of tokens and keys: pebble_core::log masks them when writing).
pub fn recent_log(log_file: &Path, n: usize) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(log_file) else { return vec![] };
    let all: Vec<&str> = text.trim_end().lines().collect();
    all[all.len().saturating_sub(n)..].iter().map(|s| s.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(n: usize) -> Vec<String> { (0..n).map(|i| format!("2026-01-01T00:00:{i:02} INFO [hub] line number {i} with some padding to make it longer")).collect() }

    #[test]
    fn fields_and_label() {
        let u = build(Kind::Crash, None, "It closes\nwhen I drag", None, None, "Pebble Native 0.6.0 on Windows 10.0.1", "");
        assert!(u.starts_with("https://github.com/YousefYGhanem/Pebble/issues/new?template=problem-native.yml&"));
        assert!(u.contains("title=Crash%3A%20It%20closes&"));
        assert!(u.contains("what=It%20closes%0Awhen%20I%20drag&"));
        assert!(u.contains("version=Pebble%20Native%200.6.0%20on%20Windows%2010.0.1&"));
    }

    #[test]
    fn empty_description_title() {
        assert!(build(Kind::Other, None, "  ", None, None, "x", "").contains("title=Problem%3A%20describe%20it%20here"));
    }

    #[test]
    fn encodes_non_ascii_and_reserved() {
        assert_eq!(enc("a b&c=é~"), "a%20b%26c%3D%C3%A9~");
    }

    #[test]
    fn home_becomes_tilde() {
        let h = r"C:\Users\Sam";
        let u = build(Kind::Slow, None, r"see c:\users\sam\x and C:/Users/Sam/y", Some(r"dir C:\USERS\SAM"), Some(&[r"open C:\Users\Sam\log".to_string()]), "x", h);
        let dec = u.replace("%5C", "\\");
        assert!(!dec.to_lowercase().contains("sam"), "{dec}");
        assert!(u.contains("what=see%20~%5Cx%20and%20~%2Fy"), "{u}");
    }

    #[test]
    fn long_log_drops_oldest_and_fits() {
        let log = lines(400);
        let u = build(Kind::Broken, None, "x", Some("diag"), Some(&log), "x", "");
        assert!(u.len() <= MAX_URL);
        assert!(u.contains("line%20number%20399"), "newest kept");
        assert!(!u.contains("line%20number%200%20"), "oldest dropped");
    }

    #[test]
    fn dropping_is_oldest_first_and_contiguous() {
        let u = build(Kind::Broken, None, "x", None, Some(&lines(100)), "x", "");
        let kept = (0..100).filter(|i| u.contains(&format!("line%20number%20{i}%20"))).collect::<Vec<_>>();
        assert!(!kept.is_empty() && kept.len() < 100);
        assert_eq!(*kept.last().unwrap(), 99);
        assert!(kept.windows(2).all(|w| w[1] == w[0] + 1));
    }

    #[test]
    fn huge_description_still_fits() {
        let u = build(Kind::Other, None, &"word ".repeat(5000), Some("d"), Some(&lines(5)), "x", "");
        assert!(u.len() <= MAX_URL);
        assert!(!u.contains("log=line"));
    }

    #[test]
    fn ai_title_after_the_kind() {
        let u = build(Kind::Crash, Some("Island disappears when opening Music"), "x", None, None, "x", "");
        assert!(u.contains("title=Crash%3A%20Island%20disappears%20when%20opening%20Music&"), "{u}");
    }

    #[test]
    fn tidy_used_only_when_it_looks_right() {
        let text = "the iland dissapears when i open musik";
        let (t, x) = parse_tidy(r#"Sure! {"title": "Island disappears when opening Music.", "text": "The island disappears when I open Music."}"#, text);
        assert_eq!((t.as_deref(), x.as_str()), (Some("Island disappears when opening Music"), "The island disappears when I open Music."));
        // not JSON, a rewrite far longer, a title over two lines: the person's own words stay
        assert_eq!(parse_tidy("I cannot help with that", text), (None, text.to_string()));
        assert_eq!(parse_tidy(&serde_json::json!({ "title": "x", "text": "word ".repeat(80) }).to_string(), text).1, text);
        assert_eq!(parse_tidy(&serde_json::json!({ "title": "one\ntwo", "text": text }).to_string(), text).0, None);
    }

    #[test]
    fn recent_log_takes_the_tail() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("pebble.log");
        std::fs::write(&f, "a\nb\nc\nd\n").unwrap();
        assert_eq!(recent_log(&f, 2), ["c", "d"]);
        assert_eq!(recent_log(&f, 60).len(), 4);
        assert!(recent_log(&d.path().join("none"), 5).is_empty());
    }
}
