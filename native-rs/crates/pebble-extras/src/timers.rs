//! Named timers from the quick bar ("timer 10m pasta"): parsing the words (shared/quick.ts), the running list, stop,
//! and which ended. Kept in memory only, like Electron's.
use crate::new_id;
use regex::Regex;
use std::sync::LazyLock;

/// Most timers running at once.
pub const MAX: usize = 10;
/// The longest a timer may be, in seconds (a week).
pub const MAX_SECONDS: i64 = 7 * 86_400;
/// The longest name, in characters.
pub const MAX_NAME: usize = 60;

/// What the quick bar's words mean.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parsed {
    /// start a timer: `timer 10m pasta`, "set a timer for 10 minutes for pasta", "remind me in 5 min to stretch"
    Timer { seconds: i64, name: String },
    /// `timer` or `timers` alone: show the running ones
    List,
}

/// A running timer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timer { pub id: String, pub name: String, /** ms since 1970 */ pub ends_at: i64 }

fn re(p: &str) -> Regex { Regex::new(p).expect("fixed pattern") }
static OPENING: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:(?:hey|hi|ok|okay)\s+)?(?:pip[,:]?\s+)?(?:please\s+|pls\s+|(?:can|could|would) you\s+)?(?:please\s+)?"));
static SET_A: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:set |start )?(?:a |an )?timer (?:for |of )?(\d+(?:\.\d+)?)\s*([a-z]+)?(?:\s+(?:for|called|named)\s+(.+))?$"));
static A_MIN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:set |start )?(?:a |an )?(\d+(?:\.\d+)?)[ -]?(second|sec|minute|min|hour|hr)s? timer(?:\s+(?:for|called|named)\s+(.+))?$"));
static REMIND: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^remind me in (\d+(?:\.\d+)?)\s*([a-z]+)(?:\s+(?:to|about)\s+(.+))?$"));
static ARABIC: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:مؤقت|ذكرني بعد)\s+(\d+(?:\.\d+)?)?\s*(\S+)(?:\s+(?:لـ\s*|عن\s+)?(.+))?$"));
static SHORT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:timer|مؤقت)\s+(\d+(?:\.\d+)?)\s*(s|sec|secs|seconds?|m|min|mins|minutes?|h|hr|hrs|hours?)?\b\s*(.*)$"));

fn arabic_unit(w: &str) -> Option<char> {
    Some(match w { "ثانية" | "ثواني" | "ثوان" => 's', "دقيقة" | "دقائق" | "دقيقتين" => 'm', "ساعة" | "ساعات" | "ساعتين" => 'h', _ => return None })
}

/// Plain words rewritten into the short form `timer <n><unit> <name>`; anything else is returned as it was (cleaned up).
fn natural(input: &str) -> String {
    let s = input.trim().trim_end_matches(['?', '؟', '!', '.']).trim();
    let s = OPENING.replace(s, "");
    let polite = ["من فضلك", "لو سمحت"].iter().find_map(|p| s.strip_prefix(p).filter(|r| r.starts_with(char::is_whitespace)));
    let s = polite.map_or(&*s, str::trim_start);
    let short = |n: &str, unit: &str, name: Option<&str>| format!("timer {n}{} {}", unit.chars().next().unwrap_or('m'), name.unwrap_or("")).trim().to_string();
    if let Some(m) = SET_A.captures(s) { return short(&m[1], m.get(2).map_or("m", |u| u.as_str()), m.get(3).map(|n| n.as_str())) }
    if let Some(m) = A_MIN.captures(s) { return short(&m[1], &m[2], m.get(3).map(|n| n.as_str())) }
    if let Some(m) = REMIND.captures(s) { return short(&m[1], &m[2], m.get(3).map(|n| n.as_str())) }
    if let Some(m) = ARABIC.captures(s)
        && let Some(unit) = arabic_unit(&m[2])
    {
        let n = m.get(1).map_or(if m[2].ends_with("ين") { "2" } else { "1" }, |n| n.as_str());
        let name = m.get(3).map_or("", |n| n.as_str());
        // "للشاي" (for the tea): "الشاي"
        let name = match name.strip_prefix("لل") { Some(rest) if !rest.is_empty() => format!("ال{rest}"), _ => name.to_string() };
        return short(n, &unit.to_string(), Some(&name));
    }
    s.to_string()
}

/// "timer 10m pasta", "timer 90 s", "timer 1.5h deploy check", "timer 25" (minutes), plain words like "set a timer for
/// 10 minutes", and "timers" to list. None for anything else (or a length under a second or over a week).
pub fn parse(input: &str) -> Option<Parsed> {
    let s = natural(input);
    if matches!(s.to_lowercase().as_str(), "timer" | "timers" | "مؤقت") { return Some(Parsed::List) }
    let m = SHORT.captures(&s)?;
    let unit = m.get(2).map_or("m", |u| u.as_str()).to_lowercase();
    let per = match unit.chars().next() { Some('s') => 1.0, Some('h') => 3600.0, _ => 60.0 };
    let seconds = crate::round_js(m[1].parse::<f64>().ok()? * per);
    (1..=MAX_SECONDS).contains(&seconds).then(|| Parsed::Timer { seconds, name: m[3].trim().chars().take(MAX_NAME).collect() })
}

/// The running timers.
#[derive(Debug, Default)]
pub struct Timers {
    list: Vec<Timer>,
    seq: u32,
}

impl Timers {
    /// Starts a timer (None when ten already run or the length is not 1 s to a week); returns its id.
    pub fn start(&mut self, seconds: i64, name: &str, now: i64) -> Option<String> {
        if self.list.len() >= MAX || !(1..=MAX_SECONDS).contains(&seconds) { return None }
        let id = new_id(now, &mut self.seq);
        self.list.push(Timer { id: id.clone(), name: name.trim().chars().take(MAX_NAME).collect(), ends_at: now + seconds * 1000 });
        self.list.sort_by_key(|t| t.ends_at);
        Some(id)
    }

    /// The running timers, soonest first.
    pub fn running(&self) -> &[Timer] { &self.list }

    /// Stops one; false if it was not running.
    pub fn stop(&mut self, id: &str) -> bool {
        let n = self.list.len();
        self.list.retain(|t| t.id != id);
        self.list.len() != n
    }

    /// The timers that ran out by `now`, removed from the list: the island peeks the name of each.
    pub fn ended(&mut self, now: i64) -> Vec<Timer> {
        let (ended, left) = std::mem::take(&mut self.list).into_iter().partition(|t| t.ends_at <= now);
        self.list = left;
        ended
    }

    /// When the soonest ends (the app sleeps until then, at most a day).
    pub fn next_end(&self) -> Option<i64> { self.list.first().map(|t| t.ends_at) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timer(seconds: i64, name: &str) -> Option<Parsed> { Some(Parsed::Timer { seconds, name: name.into() }) }

    #[test]
    fn timer_words_from_the_quick_bar() {
        assert_eq!(parse("timer 10m tea"), timer(600, "tea"));
        assert_eq!(parse("timer 90 s"), timer(90, ""));
        assert_eq!(parse("timer 1.5h deploy check"), timer(5400, "deploy check"));
        assert_eq!(parse("timer 25"), timer(1500, ""));
        assert_eq!(parse("timers"), Some(Parsed::List));
        assert_eq!(parse("timer"), Some(Parsed::List));
        assert_eq!(parse("timer 0"), None);
        assert_eq!(parse("timer 999999h"), None);
        assert_eq!(parse("what is 2+2"), None);
    }

    #[test]
    fn plain_words_in_english_and_arabic() {
        assert_eq!(parse("set a timer for 10 minutes for tea"), timer(600, "tea"));
        assert_eq!(parse("Hey Pip, please start a timer for 5 minutes."), timer(300, ""));
        assert_eq!(parse("a 25 minute timer called focus"), timer(1500, "focus"));
        assert_eq!(parse("remind me in 5 min to stretch"), timer(300, "stretch"));
        assert_eq!(parse("مؤقت 10 دقائق"), timer(600, ""));
        assert_eq!(parse("مؤقت دقيقتين للشاي"), timer(120, "الشاي"));
        assert_eq!(parse("ذكرني بعد ساعة عن الغسيل"), timer(3600, "الغسيل"));
    }

    #[test]
    fn start_list_stop_and_ended() {
        let mut t = Timers::default();
        let late = t.start(600, " pasta ", 0).unwrap();
        let soon = t.start(30, "egg", 0).unwrap();
        assert_eq!(t.running().iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["egg", "pasta"]);
        assert_eq!((t.next_end(), t.start(0, "x", 0), t.start(MAX_SECONDS + 1, "x", 0)), (Some(30_000), None, None));
        assert!(t.ended(29_999).is_empty());
        assert_eq!(t.ended(30_000).iter().map(|x| x.id.clone()).collect::<Vec<_>>(), [soon]);
        assert!(t.stop(&late) && !t.stop(&late) && t.running().is_empty());
        for _ in 0..MAX { t.start(5, "", 0); }
        assert_eq!(t.start(5, "", 0), None);
    }
}
