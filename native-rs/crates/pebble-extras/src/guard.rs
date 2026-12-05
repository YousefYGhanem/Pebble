//! The focus guard (app/main/extras/guard.ts): when a site or app from your list comes to the front while a focus
//! round runs, the app shows the calm screen. This decides whether to: the match, the snooze after "Open anyway".
//! The window and the minimizing are the app's; nothing is kept but today's counts, in memory.
use regex::Regex;
pub use pebble_core::settings::FocusGuard as Settings;
use std::collections::HashMap;
use std::sync::LazyLock;

static BROWSERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(chrome|msedge|firefox|brave|opera|vivaldi|arc|chromium|zen|floorp|waterfox|librewolf)$").expect("fixed pattern"));

/// Which of your distracting sites/apps this window is (the entry as you wrote it): an app by its program name; a site
/// only in a browser, by the tab title (browsers put the page title in the window title). None: not one of yours.
pub fn match_site(process: &str, title: &str, sites: &[String]) -> Option<String> {
    let title = title.to_lowercase();
    let lower = process.to_lowercase();
    let proc = lower.strip_suffix(".exe").unwrap_or(&lower);
    for raw in sites {
        let low = raw.trim().to_lowercase();
        let site = low.strip_prefix("https://").or_else(|| low.strip_prefix("http://")).unwrap_or(&low);
        let site = site.strip_prefix("www.").unwrap_or(site);
        if site.is_empty() { continue }
        if proc == site { return Some(raw.clone()) }
        // "youtube.com" also matches a "YouTube" title
        let name = [".com", ".org", ".net", ".tv", ".io", ".app"].iter().find_map(|t| site.strip_suffix(t)).unwrap_or(site);
        if BROWSERS.is_match(proc) && Regex::new(&format!(r"\b{}\b", regex::escape(name))).is_ok_and(|r| r.is_match(&title)) { return Some(raw.clone()) }
    }
    None
}

/// Whether the guard acts now: switched on, and while a focus round runs (a breath before distractions is for focus time).
pub fn active(g: &Settings, focusing: bool) -> bool { g.enabled && focusing }

/// What the guard remembers: the "Open anyway" snoozes, today's counts, and the screen it is showing.
#[derive(Debug, Default)]
pub struct Guard {
    snoozed: HashMap<String, i64>,
    /// how many times the calm screen came up today, by entry (memory only)
    pub today: HashMap<String, u32>,
    shown: Option<String>,
}

impl Guard {
    /// The window in front changed (or each look): Some(entry) when the calm screen should come up for it. Nothing
    /// while one is already up, while the entry is snoozed, or when the guard is off or no round runs.
    pub fn decide(&mut self, g: &Settings, process: &str, title: &str, focusing: bool, now: i64) -> Option<String> {
        if !active(g, focusing) || self.shown.is_some() { return None }
        let site = match_site(process, title, &g.sites)?;
        if self.snoozed.get(&site).copied().unwrap_or(0) > now { return None }
        *self.today.entry(site.clone()).or_default() += 1;
        self.shown = Some(site.clone());
        Some(site)
    }

    /// "Open anyway": that entry is left alone for the snooze minutes. Returns it (None if no screen was up).
    pub fn open_anyway(&mut self, g: &Settings, now: i64) -> Option<String> {
        let site = self.shown.take()?;
        self.snoozed.insert(site.clone(), now + g.snooze_minutes * 60_000);
        Some(site)
    }

    /// "Go back" (or Escape): the screen is gone; the app minimizes the window. No snooze.
    pub fn go_back(&mut self) -> Option<String> { self.shown.take() }

    /// The entry whose screen is up, if any.
    pub fn showing(&self) -> Option<&str> { self.shown.as_deref() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sites(s: &[&str]) -> Vec<String> { s.iter().map(|s| s.to_string()).collect() }

    #[test]
    fn apps_by_program_sites_only_by_a_browser_tab_title() {
        let s = sites(&["youtube", "tiktok.com", "Discord"]);
        assert_eq!(match_site("chrome", "Funny cats - YouTube - Google Chrome", &s).as_deref(), Some("youtube"));
        assert_eq!(match_site("firefox", "TikTok - Make Your Day — Mozilla Firefox", &s).as_deref(), Some("tiktok.com"));
        assert_eq!(match_site("Discord", "General", &s).as_deref(), Some("Discord"));
        assert_eq!(match_site("discord.exe", "General", &s).as_deref(), Some("Discord"));
        assert_eq!(match_site("notepad", "youtube-dl notes.txt - Notepad", &s), None); // not a browser
        assert_eq!(match_site("chrome", "YouTubers I like - Google Docs - Google Chrome", &s), None); // whole words only
        assert_eq!(match_site("msedge", "x", &sites(&["", "  ", "https://www.reddit.com"])), None);
        assert_eq!(match_site("msedge", "Reddit - dive in", &sites(&["https://www.reddit.com"])).as_deref(), Some("https://www.reddit.com"));
    }

    #[test]
    fn only_while_a_focus_round_runs() {
        let g = Settings { enabled: true, sites: vec![], snooze_minutes: 5 };
        assert!(!active(&g, false) && active(&g, true) && !active(&Settings { enabled: false, ..g }, true));
    }

    #[test]
    fn the_calm_screen_once_then_snoozed_after_open_anyway() {
        let g = Settings { enabled: true, sites: sites(&["youtube"]), snooze_minutes: 5 };
        let mut gd = Guard::default();
        let tab = "Cats - YouTube - Google Chrome";
        assert_eq!(gd.decide(&g, "chrome", tab, false, 0), None); // no round running
        assert_eq!(gd.decide(&g, "chrome", "Docs", true, 0), None);
        assert_eq!(gd.decide(&g, "chrome", tab, true, 0).as_deref(), Some("youtube"));
        assert_eq!(gd.decide(&g, "chrome", tab, true, 1), None); // already showing
        assert_eq!(gd.go_back().as_deref(), Some("youtube"));
        assert_eq!(gd.decide(&g, "chrome", tab, true, 2).as_deref(), Some("youtube")); // asked again
        assert_eq!(gd.open_anyway(&g, 1000).as_deref(), Some("youtube"));
        assert_eq!(gd.decide(&g, "chrome", tab, true, 1000 + 299_999), None); // snoozed 5 minutes
        assert_eq!(gd.decide(&g, "chrome", tab, true, 1000 + 300_000).as_deref(), Some("youtube"));
        assert_eq!(gd.today["youtube"], 3);
        assert_eq!(gd.open_anyway(&g, 0).as_deref(), Some("youtube")); // pending one resolved
        assert_eq!((gd.open_anyway(&g, 0), gd.showing()), (None, None));
    }
}
