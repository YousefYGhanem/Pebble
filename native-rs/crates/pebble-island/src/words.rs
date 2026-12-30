// Times and phrases the pages show (app/renderer/island/pages.ts), in the app's language.
use pebble_core::{t, t_or};

use pebble_state::{Step, StepKind};

/// "3:07" / "1:02:07"
pub fn clock(ms: i64) -> String {
    let t = (ms.max(0) as f64 / 1000.0).round() as i64;
    let (h, m, s) = (t / 3600, (t % 3600) / 60, t % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

/// The Agents page's turn timer: "4:05", or "1:02:00" past an hour in the languages that don't write "1h 2m".
pub fn turn_clock(ms: i64) -> String {
    let t = (ms.max(0) as f64 / 1000.0).round() as i64;
    let (m, s) = (t / 60, t % 60);
    if m < 60 { format!("{m}:{s:02}") } else if pebble_core::i18n::language() == "en" { format!("{}h {}m", m / 60, m % 60) } else { clock(ms) }
}

/// "just now", "4 min ago", "2 h ago", or the day.
pub fn ago(at: i64, now: i64) -> String {
    let m = ((now - at) as f64 / 60_000.0).round() as i64;
    if m < 1 { t("i.time.justNow", &[]) }
    else if m < 60 { t("i.time.minAgo", &[("n", &m.to_string())]) }
    else if m < 1440 { t("i.time.hAgo", &[("n", &((m as f64 / 60.0).round() as i64).to_string())]) }
    else { pebble_core::time::day_time(at) }
}

/// "read 3 · edited 2 · ran 1" for this turn.
pub fn steps_summary(steps: &[Step]) -> String {
    [(StepKind::Read, "read"), (StepKind::Edit, "edit"), (StepKind::Run, "run"), (StepKind::Search, "search")].iter()
        .map(|(k, name)| (name, steps.iter().filter(|s| s.kind == *k).count()))
        .filter(|(_, n)| *n > 0)
        .map(|(name, n)| t(&format!("i.steps.{name}"), &[("n", &n.to_string())]))
        .collect::<Vec<_>>().join(" · ")
}

/// A session's detail line: the fixed phrases the reducer writes (in English), in the app's language.
pub fn detail_text(d: &str) -> String {
    match d {
        "Session started" => return t("i.detail.started", &[]),
        "Done" => return t("i.detail.done", &[]),
        "Stopped with an error" => return t("i.detail.error", &[]),
        "Working" => return t("i.detail.working", &[]),
        "Answering…" => return t("i.detail.answering", &[]),
        "Not signed in: run /login in Claude Code" => return t("x.agent.signIn", &[]),
        "A billing problem with your Claude account" => return t("x.agent.billing", &[]),
        "Usage limit reached" => return t("x.agent.limit", &[]),
        "Claude refused the request" => return t("x.agent.refused", &[]),
        "Claude's servers had a problem" => return t("x.agent.server", &[]),
        "The answer was too long" => return t("x.agent.long", &[]),
        _ => {}
    }
    if let Some(rest) = d.strip_prefix("Done: ") { return t("i.detail.doneWith", &[("text", rest)]) }
    if let Some(rest) = d.strip_prefix("Sent: ") { return t("i.detail.sent", &[("text", rest)]) }
    if let Some(tool) = d.strip_suffix(" failed").filter(|x| !x.contains(char::is_whitespace)) { return t("i.detail.failed", &[("tool", tool)]) }
    d.into()
}

/// A lyric line lights up word by word (Words.svelte): the words not sung yet at `elapsed` ms, as (UTF-16 position,
/// length, opacity). `length`: how long the line lasts. A long word takes longer; slow lines are not stretched.
pub fn sung(text: &str, length: i64, elapsed: i64) -> Vec<(u32, u32, f32)> {
    let total = text.chars().filter(|c| !c.is_whitespace()).count().max(1) as f32;
    let time = (length as f32 * 0.88).min(total * 90.0);
    let (mut at, mut letters, mut out) = (0u32, 0.0, vec![]);
    for word in text.split(' ') {
        let n = word.encode_utf16().count() as u32;
        let k = ((elapsed as f32 - letters / total * time) / 320.0).clamp(0.0, 1.0);
        if n > 0 && k < 1.0 { out.push((at, n, 0.42 + 0.58 * k)); }
        letters += word.chars().count() as f32;
        at += n + 1;
    }
    out
}

/// A detail on one line: a multi-line command (a script, a heredoc) would spill out of the small island.
pub fn one_line(d: &str) -> String { d.split_whitespace().collect::<Vec<_>>().join(" ") }

/// "Control+Alt+Y" reads "Ctrl+Alt+Y" on a button.
pub fn keys(accel: &str) -> String { accel.replace("Control", "Ctrl").replace("CommandOrControl", "Ctrl") }

/// A status in words ("Working").
pub fn status(s: pebble_state::Status) -> String {
    let id = serde_json::to_value(s).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default();
    t_or(&format!("i.status.{id}")).map_or(id, String::from)
}

/// "15:20" when that is within 20 hours, else "Mon 15:20".
pub fn soon_or_day(at: i64, now: i64) -> String { if at - now < 20 * 3_600_000 { pebble_core::time::clock_time(at) } else { pebble_core::time::day_time(at) } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clocks_and_phrases() {
        assert_eq!(sung("ab cd", 10_000, 0), [(0, 2, 0.42), (3, 2, 0.42)]);
        assert_eq!(sung("ab cd", 10_000, 320).len(), 1, "the first word is sung");
        assert!(sung("ab cd", 10_000, 500).is_empty());
        assert_eq!(clock(187_000), "3:07");
        assert_eq!(clock(3_727_000), "1:02:07");
        assert_eq!(turn_clock(3_720_000), "1h 2m");
        assert_eq!(detail_text("Bash failed"), "Bash failed");
        assert_eq!(detail_text("Done"), "Done");
        assert_eq!(detail_text("a b failed"), "a b failed");
        assert_eq!(one_line("Bash: p=1\n  s=open(p)\r\nx"), "Bash: p=1 s=open(p) x");
        assert_eq!(keys("Control+Alt+Y"), "Ctrl+Alt+Y");
    }
}
