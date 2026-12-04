// Plan usage the status line doesn't bring: Codex's from its session files (app/main/agents/codex-usage.ts), Claude's
// straight from Anthropic (claude-usage.ts).
use pebble_state::{ExtraWindow, Usage, Window};
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

// ---- Codex: every session file (~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl) records "token_count" events with the
// account's rate limits, a 5-hour window and a weekly one (used_percent 0-100, resets_at in seconds). The newest wins.

const TAIL: u64 = 512 * 1024;

/// The usage in the last token_count event of these JSON lines that has rate limits.
pub fn usage_from_lines(text: &str, now: i64) -> Option<Usage> {
    for line in text.lines().rev() {
        if !line.contains("\"rate_limits\"") { continue; }
        let Ok(o) = serde_json::from_str::<Value>(line) else { continue };
        let holder = if o.get("payload").is_some_and(|p| !p.is_null()) { &o["payload"] } else if o.get("msg").is_some_and(|p| !p.is_null()) { &o["msg"] } else { &o };
        let rl = &holder["rate_limits"];
        if rl.is_null() { continue; }
        let mut windows: Vec<&Value> = [&rl["primary"], &rl["secondary"]].into_iter().filter(|w| w["used_percent"].is_number()).collect();
        let minutes = |w: &Value, d: f64| w["window_minutes"].as_f64().unwrap_or(d);
        windows.sort_by(|a, b| minutes(a, 0.0).total_cmp(&minutes(b, 0.0)));
        let at = |w: &Value| match (w["resets_at"].as_f64(), w["resets_in_seconds"].as_f64()) {
            (Some(s), _) if s != 0.0 => (s * 1000.0) as i64,
            (_, Some(s)) if s != 0.0 => now + (s * 1000.0) as i64,
            _ => 0,
        };
        let win = |w: &&Value| Window { used: w["used_percent"].as_f64().unwrap_or(0.0), resets_at: at(w) };
        // the 5-hour window is the shorter one; the weekly one is about 10 080 minutes
        let short = windows.iter().find(|w| minutes(w, 300.0) < 1440.0).map(win);
        let long = windows.iter().find(|w| minutes(w, 0.0) >= 1440.0).map(win);
        if short.is_none() && long.is_none() { continue; }
        return Some(Usage { five_hour: short, seven_day: long, ..Default::default() });
    }
    None
}

fn codex_sessions() -> PathBuf {
    std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| crate::config::home().join(".codex")).join("sessions")
}

/// The newest session file, in the newest day folder that has one (YYYY/MM/DD sort by name).
fn newest(sessions: &Path) -> Option<PathBuf> {
    let sorted = |d: &Path| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort_by(|a, b| b.cmp(a));
        v
    };
    for year in sorted(sessions) { for month in sorted(&year) { for day in sorted(&month) {
        let best = sorted(&day).into_iter().filter(|f| f.extension().is_some_and(|x| x == "jsonl"))
            .filter_map(|f| Some((std::fs::metadata(&f).ok()?.modified().ok()?, f))).max_by_key(|x| x.0);
        if let Some((_, f)) = best { return Some(f); }
    } } }
    None
}

fn tail(f: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(f)?;
    let size = file.metadata()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(TAIL)))?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Codex's current plan usage, from its newest session file.
pub fn codex() -> Option<Usage> { usage_from_lines(&tail(&newest(&codex_sessions())?).ok()?, pebble_core::time::now_ms()) }

// ---- Claude: plan usage from Anthropic, with the sign-in Claude Code keeps on this PC (~/.claude/.credentials.json).
// The status line only reports usage from terminal sessions; this works for the Claude app's sessions too.
// On purpose unlike Electron Pebble: Native never renews an expired sign-in and never writes that file. A refresh token
// works once; two apps rotating the same one would break each other's (and Claude Code's) sign-in. Expired → note
// "expired", until Claude Code (or Electron Pebble) renews it.

const URL: &str = "https://api.anthropic.com/api/oauth/usage";

/// ISO 8601 (2026-11-13T18:00:00.123+00:00 / ...Z) → ms since 1970.
fn parse_iso(s: &str) -> Option<i64> {
    let n = |a: usize, b: usize| s.get(a..b)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, sec) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let mut rest = &s[19..];
    let mut ms = 0;
    if let Some(f) = rest.strip_prefix('.') {
        let digits = f.find(|c: char| !c.is_ascii_digit()).unwrap_or(f.len());
        ms = format!("{:0<3}", &f[..digits.min(3)]).parse().ok()?;
        rest = &f[digits..];
    }
    let offset = match rest {
        "Z" | "" => 0,
        o => { let sign = if o.starts_with('-') { -1 } else { 1 }; sign * (o.get(1..3)?.parse::<i64>().ok()? * 60 + o.get(4..6)?.parse::<i64>().ok()?) }
    };
    // days from civil (Howard Hinnant)
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if mo > 2 { mo - 3 } else { mo + 9 }) + 2) / 5 + d - 1;
    let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468;
    Some(((days * 86400 + h * 3600 + mi * 60 + sec - offset * 60) * 1000) + ms)
}

/// Anthropic's answer → usage: the 5-hour session, the week, and any other weekly limit (Opus, Sonnet…).
pub fn parse_plan_usage(j: &Value) -> Option<Usage> {
    let win = |w: &Value| w["utilization"].as_f64().map(|used| Window { used, resets_at: w["resets_at"].as_str().and_then(parse_iso).unwrap_or(0) });
    let five_hour = win(&j["five_hour"]);
    let seven_day = win(&j["seven_day"]);
    let extra: Vec<ExtraWindow> = j.as_object().into_iter().flatten()
        .filter_map(|(k, v)| {
            let name = k.strip_prefix("seven_day_").filter(|n| !n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '_'))?;
            let w = win(v)?;
            let name = match name { "opus" => "Opus", "sonnet" => "Sonnet", "oauth_apps" => "Apps", n => n };
            Some(ExtraWindow { name: name.into(), used: w.used, resets_at: w.resets_at })
        }).collect();
    if five_hour.is_none() && seven_day.is_none() && extra.is_empty() { return None; }
    Some(Usage { five_hour, seven_day, extra, ..Default::default() })
}

fn expired() -> Usage { Usage { note: Some("expired".into()), ..Default::default() } }

/// The access token in Claude Code's credentials file, or why there is none: Err(true) expired, Err(false) none.
fn token(file: &Path, now: i64) -> Result<String, bool> {
    let j: Value = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).ok_or(false)?;
    let o = &j["claudeAiOauth"];
    let token = o["accessToken"].as_str().ok_or(false)?;
    if o["expiresAt"].as_f64().is_some_and(|t| (t as i64) < now + 60_000) { return Err(true); }
    Ok(token.to_string())
}

/// Claude's plan usage now; None when there is no sign-in here or Anthropic did not answer.
pub fn claude_plan() -> Option<Usage> {
    claude_plan_from(&crate::config::home().join(".claude").join(".credentials.json"))
}

fn claude_plan_from(file: &Path) -> Option<Usage> {
    let token = match token(file, pebble_core::time::now_ms()) { Ok(t) => t, Err(true) => return Some(expired()), Err(false) => return None };
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent("PebbleNative")
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .build().into();
    let mut r = agent.get(URL).header("Authorization", &format!("Bearer {token}")).header("anthropic-beta", "oauth-2025-04-20").call().ok()?;
    if r.status() == 401 { return Some(expired()); }
    if !r.status().is_success() { return None; }
    parse_plan_usage(&serde_json::from_str(&r.body_mut().read_to_string().ok()?).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn anthropics_plan_usage_the_session_the_week_and_the_other_weekly_limits() {
        let u = parse_plan_usage(&json!({
            "five_hour": { "utilization": 42, "resets_at": "2026-11-13T18:00:00Z" },
            "seven_day": { "utilization": 18.5, "resets_at": "2026-11-18T09:00:00.500+00:00" },
            "seven_day_opus": { "utilization": 61, "resets_at": "2026-11-18T11:00:00+02:00" },
            "seven_day_oauth_apps": null
        })).unwrap();
        assert_eq!(u.five_hour, Some(Window { used: 42.0, resets_at: 1_794_592_800_000 }));
        assert_eq!(u.seven_day, Some(Window { used: 18.5, resets_at: 1_794_992_400_500 }));
        assert_eq!(u.extra, [ExtraWindow { name: "Opus".into(), used: 61.0, resets_at: 1_794_992_400_000 }]);
        assert_eq!(parse_plan_usage(&json!({ "something": "else" })), None);
    }

    #[test]
    fn no_sign_in_or_an_expired_one_is_reported_without_asking_anthropic() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(claude_plan_from(&d.path().join("missing.json")), None);
        let file = d.path().join(".credentials.json");
        std::fs::write(&file, json!({ "claudeAiOauth": { "accessToken": "x", "refreshToken": "r", "expiresAt": pebble_core::time::now_ms() - 1000 } }).to_string()).unwrap();
        let before = std::fs::read_to_string(&file).unwrap();
        assert_eq!(claude_plan_from(&file), Some(expired()));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before, "never renewed nor written");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1);
    }

    #[test]
    fn codex_the_session_and_weekly_windows_from_the_newest_token_count_event() {
        let line = |used: f64| json!({ "type": "event_msg", "payload": { "type": "token_count", "info": {}, "rate_limits": {
            "primary": { "used_percent": used, "window_minutes": 300, "resets_at": 1800000000 },
            "secondary": { "used_percent": 40, "window_minutes": 10080, "resets_at": 1800500000 } } } }).to_string();
        let text = [line(10.0), json!({ "type": "response_item" }).to_string(), line(23.5), r#"{"type":"event_msg","payload":{"type":"agent_message"}}"#.into()].join("\n");
        let u = usage_from_lines(&text, 0).unwrap();
        assert_eq!(u.five_hour, Some(Window { used: 23.5, resets_at: 1_800_000_000_000 }));
        assert_eq!(u.seven_day, Some(Window { used: 40.0, resets_at: 1_800_500_000_000 }));
        assert_eq!(usage_from_lines(r#"{"type":"session_meta"}"#, 0), None);
    }

    #[test]
    fn codex_reads_the_newest_file_of_the_newest_day() {
        let d = tempfile::tempdir().unwrap();
        let day = |p: &str| { let x = d.path().join(p); std::fs::create_dir_all(&x).unwrap(); x };
        let rl = |used: u32| json!({ "payload": { "rate_limits": { "primary": { "used_percent": used, "window_minutes": 300 } } } }).to_string();
        std::fs::write(day("2026/11/30").join("rollout-a.jsonl"), rl(5)).unwrap();
        std::fs::write(day("2026/12/01").join("rollout-b.jsonl"), rl(7)).unwrap();
        let f = newest(d.path()).unwrap();
        assert_eq!(usage_from_lines(&tail(&f).unwrap(), 0).unwrap().five_hour.unwrap().used, 7.0);
    }
}
