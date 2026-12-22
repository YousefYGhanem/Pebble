//! What Pip can do when you ask him in the chat (app/main/ai/actions.ts): the nine tools as the AI sees them, and its
//! input checked into an `Act`. The app does it (pebble-app/src/day/pip.rs).
//! Never here: agents' permissions, the clipboard, note texts, files, screen time, commands, settings. A window you
//! show Pip can carry text that tries to give orders; the worst it may reach is this list.
use pebble_core::time::{civil, local_to_utc, utc_offset_minutes};
use serde_json::{Value, json};

/// Who can do things in Pebble, not only talk.
pub const CAN_ACT: [&str; 2] = ["anthropic", "claude-cli"];
/// A card with no answer counts as no after this long.
pub const CARD: std::time::Duration = std::time::Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Song { Pause, Play, Next, Previous }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Round { Start, Pause, Resume, Stop }

/// One thing the AI asks for, its values checked.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Status,
    StartTimer { seconds: i64, name: String },
    AddTask { text: String, due: Option<i64>, daily: bool },
    AddNote(String),
    Music(Song),
    Volume { level: Option<f32>, muted: Option<bool> },
    Focus { what: Round, minutes: i64 },
    FinishTask(String),
    StopTimer(String),
}

impl Act {
    /// It takes something away: you say yes first.
    pub fn asks(&self) -> bool { matches!(self, Act::FinishTask(_) | Act::StopTimer(_) | Act::Focus { what: Round::Stop, .. }) }
}

/// What the chat shows of it: `i.act.<key>` and what fills it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Label { pub key: &'static str, pub name: String, pub n: i64, pub at: Option<i64>, pub seconds: i64 }

impl Label {
    pub fn of(key: &'static str) -> Label { Label { key, ..Default::default() } }
    pub fn named(key: &'static str, name: &str) -> Label { Label { key, name: name.into(), ..Default::default() } }
}

/// How to take it back.
#[derive(Clone, Debug, PartialEq)]
pub enum Undo { Timer(String), Task(String), Note { id: String, text: String }, Volume(f32, bool) }

/// `said`: what the AI is told. `label`: what the chat shows (none: only looked).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done { pub said: String, pub label: Option<Label>, pub undo: Option<Undo> }

/// The app's side: does it, or (false) only says whether it can be done now, with its label. An error is in words for the AI.
pub type World<'a> = dyn Fn(&Act, bool) -> Result<Done, String> + Sync + 'a;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { Waiting, Done, Undone, Declined, Failed }

impl State {
    pub fn key(self) -> &'static str { match self { State::Waiting => "waiting", State::Done => "done", State::Undone => "undone", State::Declined => "declined", State::Failed => "failed" } }
}

/// Something Pip did, or asks to do (`Waiting`), under his answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Did {
    pub id: u64,
    pub label: Label,
    pub state: State,
    pub undo: bool,
    /// the same in words for the AI: your next message tells it what became of it
    pub said: String,
}

/// 2026-12-22T18:00, on this PC's clock: how the AI reads and writes times.
pub fn local_time(ms: i64) -> String {
    let min = ms.div_euclid(60_000) + i64::from(utc_offset_minutes(ms));
    let (y, m, d) = civil(min.div_euclid(1440));
    let min = min.rem_euclid(1440);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}", min / 60, min % 60)
}

/// The other way; an error for a day that does not exist and for the past.
pub fn future_time(s: &str, now: i64) -> Result<i64, String> {
    let shape = s.len() == 16 && s.bytes().enumerate().all(|(i, b)| match i { 4 | 7 => b == b'-', 10 => b == b'T', 13 => b == b':', _ => b.is_ascii_digit() });
    let seconds = s.len() == 19 && s.is_ascii() && s.as_bytes()[16] == b':' && s[17..].bytes().all(|b| b.is_ascii_digit());
    if seconds { return future_time(&s[..16], now) }
    let wrong = || format!("\"{s}\" is not a local time like {}", local_time(now));
    if !shape { return Err(wrong()) }
    let n = |a: usize, b: usize| s[a..b].parse::<u32>().unwrap_or(99);
    let (mo, d, h, mi) = (n(5, 7), n(8, 10), n(11, 13), n(14, 16));
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 { return Err(wrong()) }
    let t = local_to_utc(i64::from(n(0, 4)), mo, d, h, mi, 0);
    if local_time(t)[..10] != s[..10] { return Err(wrong()) }
    if t <= now { return Err(format!("{s} has passed: it is {} now", local_time(now))) }
    Ok(t)
}

/// The tools as the AI sees them; `schema`: how its API calls the input's schema (`input_schema`, MCP `inputSchema`).
pub fn tools(schema: &str) -> Value {
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| json!({ "name": name, "description": description,
        schema: { "type": "object", "properties": properties, "required": required, "additionalProperties": false } });
    json!([
        tool("get_status", "Reads what is in Pebble now: tasks, timers, the focus round, the song, the volume, the calendar's next events and the coding agents. Use it for questions about these, and to find the id of a task or timer.", json!({}), &[]),
        tool("start_timer", "Starts a countdown. For a time of day use add_task.", json!({
            "seconds": { "type": "integer", "minimum": 1, "maximum": 604800 },
            "name": { "type": "string", "maxLength": 60, "description": "what it is for, in the words of the user" } }), &["seconds"]),
        tool("add_task", "Adds a task to the list. With a time, Pebble reminds the user then.", json!({
            "text": { "type": "string", "minLength": 1, "maxLength": 300 },
            "at": { "type": "string", "description": "when to remind, local time, like 2026-12-22T18:00" },
            "daily": { "type": "boolean", "description": "every day at that time; needs at" } }), &["text"]),
        tool("add_note", "Writes a new note. It never changes an old one.", json!({ "text": { "type": "string", "minLength": 1, "maxLength": 20000 } }), &["text"]),
        tool("control_music", "Controls the song that plays on this PC.", json!({ "action": { "type": "string", "enum": ["pause", "play", "next", "previous"] } }), &["action"]),
        tool("set_volume", "Sets the volume of the speakers, or mutes them.", json!({ "level": { "type": "number", "minimum": 0, "maximum": 100 }, "muted": { "type": "boolean" } }), &[]),
        tool("focus", "The focus round (a pomodoro). stop asks the user first.", json!({
            "action": { "type": "string", "enum": ["start", "pause", "resume", "stop"] },
            "minutes": { "type": "integer", "minimum": 1, "maximum": 1440, "description": "for start; 25 if left out" } }), &["action"]),
        tool("finish_task", "Ticks an open task. The user confirms it first.", json!({ "id": { "type": "string" } }), &["id"]),
        tool("stop_timer", "Stops a running timer. The user confirms it first.", json!({ "id": { "type": "string" } }), &["id"]),
    ])
}

/// The AI's input, checked; an error is in words for the AI.
pub fn parse(name: &str, input: &Value, now: i64) -> Result<Act, String> {
    let has = |k: &str| input.get(k).filter(|v| !v.is_null());
    let text = |k: &str, max: usize| -> Result<Option<String>, String> {
        let Some(v) = has(k) else { return Ok(None) };
        let s = v.as_str().map(str::trim).ok_or(format!("{k} must be text"))?;
        if s.chars().count() > max { return Err(format!("{k} is too long: at most {max} characters")) }
        Ok(Some(s.to_string()).filter(|s| !s.is_empty()))
    };
    let number = |k: &str, min: f64, max: f64, whole: bool| -> Result<Option<f64>, String> {
        let Some(v) = has(k) else { return Ok(None) };
        v.as_f64().filter(|n| (min..=max).contains(n) && (!whole || n.fract() == 0.0)).map(Some)
            .ok_or(format!("{k} must be a {}number from {min} to {max}", if whole { "whole " } else { "" }))
    };
    let flag = |k: &str| has(k).map(|v| v.as_bool().ok_or(format!("{k} must be true or false"))).transpose();
    let need = |k: &str| format!("{k} is needed");
    Ok(match name {
        "get_status" => Act::Status,
        "start_timer" => Act::StartTimer { seconds: number("seconds", 1.0, 604_800.0, true)?.ok_or(need("seconds"))? as i64, name: text("name", 60)?.unwrap_or_default() },
        "add_task" => {
            let (at, daily) = (text("at", 40)?, flag("daily")?.unwrap_or(false));
            if daily && at.is_none() { return Err("a daily task needs a time".into()) }
            Act::AddTask { text: text("text", 300)?.ok_or(need("text"))?, due: at.map(|s| future_time(&s, now)).transpose()?, daily }
        }
        "add_note" => Act::AddNote(text("text", 20_000)?.ok_or(need("text"))?),
        "control_music" => Act::Music(match text("action", 20)?.as_deref() {
            Some("pause") => Song::Pause, Some("play") => Song::Play, Some("next") => Song::Next, Some("previous") => Song::Previous,
            _ => return Err("action must be pause, play, next or previous".into()),
        }),
        "set_volume" => {
            let (level, muted) = (number("level", 0.0, 100.0, false)?.map(|n| n as f32), flag("muted")?);
            if level.is_none() && muted.is_none() { return Err("give a level or muted".into()) }
            Act::Volume { level, muted }
        }
        "focus" => Act::Focus { minutes: number("minutes", 1.0, 1440.0, true)?.unwrap_or(25.0) as i64, what: match text("action", 20)?.as_deref() {
            Some("start") => Round::Start, Some("pause") => Round::Pause, Some("resume") => Round::Resume, Some("stop") => Round::Stop,
            _ => return Err("action must be start, pause, resume or stop".into()),
        } },
        "finish_task" => Act::FinishTask(text("id", 100)?.ok_or(need("id"))?),
        "stop_timer" => Act::StopTimer(text("id", 100)?.ok_or(need("id"))?),
        _ => return Err(format!("there is no tool {name}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_local_real_and_still_to_come() {
        let now = local_to_utc(2026, 12, 22, 10, 15, 0);
        assert_eq!(local_time(now), "2026-12-22T10:15");
        assert_eq!(future_time("2026-12-22T18:00", now), Ok(local_to_utc(2026, 12, 22, 18, 0, 0)));
        assert_eq!(future_time("2026-12-22T18:00:00", now), Ok(local_to_utc(2026, 12, 22, 18, 0, 0)));
        assert!(future_time("2026-12-22T10:00", now).unwrap_err().contains("has passed"));
        for bad in ["2026-02-30T10:00", "6pm", "2027-01-01T10:00Z", "2027-01-01T25:00", "2027-01-01T10:0é", ""] {
            assert!(future_time(bad, now).unwrap_err().contains("not a local time"), "{bad}");
        }
    }

    #[test]
    fn wrong_values_are_refused_in_words() {
        let now = local_to_utc(2026, 12, 22, 10, 15, 0);
        let err = |name: &str, v: Value| parse(name, &v, now).unwrap_err();
        assert!(err("add_task", json!({ "text": "a", "daily": true })).contains("needs a time"));
        assert!(err("add_task", json!({ "text": "  " })).contains("text is needed"));
        assert!(err("set_volume", json!({ "level": 400 })).contains("0 to 100"));
        assert!(err("set_volume", json!({})).contains("give a level"));
        assert!(err("start_timer", json!({ "seconds": 1.5 })).contains("whole number"));
        assert!(err("start_timer", json!({})).contains("seconds is needed"));
        assert!(err("focus", json!({ "action": "explode" })).contains("must be start"));
        assert!(err("delete_everything", json!({})).contains("no tool"));
        assert_eq!(parse("start_timer", &json!({ "seconds": 60.0, "name": " tea " }), now), Ok(Act::StartTimer { seconds: 60, name: "tea".into() }));
        assert_eq!(parse("focus", &json!({ "action": "start" }), now), Ok(Act::Focus { what: Round::Start, minutes: 25 }));
        // every tool the AI is offered is one parse knows
        for t in tools("input_schema").as_array().unwrap() {
            assert!(!parse(t["name"].as_str().unwrap(), &json!({}), now).is_err_and(|e| e.contains("no tool")), "{t}");
            assert_eq!(t["input_schema"]["type"], "object");
        }
    }

    #[test]
    fn only_what_takes_something_away_asks_first() {
        let asks = |name: &str, v: Value| parse(name, &v, 0).unwrap().asks();
        assert!(asks("finish_task", json!({ "id": "1" })) && asks("stop_timer", json!({ "id": "1" })) && asks("focus", json!({ "action": "stop" })));
        assert!(!asks("focus", json!({ "action": "pause" })) && !asks("add_note", json!({ "text": "x" })) && !asks("set_volume", json!({ "level": 5 })));
    }
}
