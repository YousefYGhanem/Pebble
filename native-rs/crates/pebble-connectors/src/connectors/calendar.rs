// Calendar (plugins/calendar): the next events from an iCal (.ics) link. The address itself is a secret (anyone who
// has it can read your calendar), so it is kept encrypted.
// shortcut: a repeating event (RRULE) shows only its first date, and named time zones are read as this PC's local
// time, as in Electron; a full iCal engine would handle both.
use super::*;
use crate::api::{js_round, local_to_utc};
use regex::Regex;
use std::sync::LazyLock;

pub(crate) const DEF: Def = Def {
    id: "calendar", name: "Calendar", icon: "focus",
    description: "Your next event from a calendar link (the secret iCal address of Google Calendar or Outlook), a heads-up a few minutes before, and Join on the island for Teams, Zoom, Meet and Webex meetings.",
    secrets: &["ics"],
    fields: || vec![
        field("ics", "The calendar's secret iCal (.ics) address (stored encrypted)", FieldKind::Text, true, Value::Null),
        field("remindMinutes", "Remind me this many minutes before", FieldKind::Number, false, json!(5)),
    ],
    make: || Box::new(Calendar::default()),
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Ev { pub title: String, pub start: i64, pub all_day: bool, pub join: String }

static FOLD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\r?\n[ \t]").unwrap());
static EVENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)BEGIN:VEVENT.*?END:VEVENT").unwrap());
static WHEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{4})(\d{2})(\d{2})(?:T(\d{2})(\d{2})(\d{2})(Z)?)?$").unwrap());
// an online meeting's address in the event (Teams, Zoom, Meet, Webex): the island offers to join it
static JOIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)https://(?:teams\.microsoft\.com/l/meetup-join|teams\.live\.com/meet|[\w.-]*zoom\.us/(?:j|my|w)|meet\.google\.com|[\w.-]*webex\.com/(?:meet|join|[\w.-]+/j\.php))[^\s"<>\\,;]*"#).unwrap());

/// "20261103T090000Z" (UTC), "20261103T090000" (local) or "20261103" (a local day) → ms
fn when(v: &str) -> Option<i64> {
    let c = WHEN.captures(v.trim())?;
    let n = |i: usize| c.get(i).map_or(0, |m| m.as_str().parse::<u32>().unwrap_or(0));
    let (y, mo, d, h, mi, s) = (i64::from(n(1)), n(2), n(3), n(4), n(5), n(6));
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) { return None }
    Some(if c.get(7).is_some() {
        (pebble_core::time::days_from_civil(y, mo, d) * 86_400 + i64::from(h * 3600 + mi * 60 + s)) * 1000
    } else { local_to_utc(y, mo, d, h, mi, s) })
}

pub(crate) fn join_link(block: &str) -> String {
    let b = block.replace("\\n", " ").replace("\\,", ",");
    JOIN.find(&b).map(|m| m.as_str().to_string()).unwrap_or_default()
}

fn value_after_params(rest: &str) -> Option<&str> {
    let mut quoted = false;
    for (i, c) in rest.char_indices() {
        match c { '"' => quoted = !quoted, ':' if !quoted => return Some(&rest[i + 1..]), _ => {} }
    }
    None
}

/// Still worth showing: an all-day event all its day, others until a minute after they start.
fn live(e: &Ev, now: i64) -> bool { e.start > now - if e.all_day { 86_400_000 } else { 60_000 } }

pub(crate) fn parse_ics(text: &str) -> Vec<Ev> {
    let text = FOLD.replace_all(text, "");
    EVENT.find_iter(&text).filter_map(|m| {
        let b = m.as_str();
        let get = |k: &str| b.lines().find_map(|l| {
            let rest = l.strip_prefix(k)?;
            // the value starts at the first ':' outside quotes (Outlook: DTSTART;TZID="(UTC+01:00) Amsterdam":2026…)
            let value = if rest.starts_with(';') { value_after_params(rest)? } else { rest.strip_prefix(':')? };
            Some(value.trim().to_string())
        }).unwrap_or_default();
        let title = get("SUMMARY").replace("\\,", ",").replace("\\n", " ");
        Some(Ev {
            title: if title.is_empty() { "(no title)".into() } else { title },
            start: when(&get("DTSTART"))?,
            all_day: b.contains("DTSTART;VALUE=DATE:"),
            join: join_link(b),
        })
    }).collect()
}

#[derive(Default)]
pub(crate) struct Calendar { events: Vec<Ev>, fetched: i64 }

impl Calendar {
    /// a minute or two before an online meeting until ten minutes into it: "Join" on the island
    fn join_now(&self, cx: &mut Cx) {
        let now = cx.now;
        match self.events.iter().find(|e| !e.join.is_empty() && !e.all_day && e.start - now <= 120_000 && now - e.start <= 600_000) {
            Some(m) => cx.show("join", Widget { link: Some(m.join.clone()), started_ms: Some(m.start), ends_ms: Some(m.start + 600_000), ..widget(Kind::Activity, &m.title, "Join the meeting", "jump", Tone::Plain) }),
            None => cx.remove("join"),
        }
    }

    fn remind_of(next: &Ev, cx: &mut Cx) {
        let remind = cx.num("remindMinutes", 5.0) as i64;
        let key = format!("{}{}", next.title, next.start);
        let mins = js_round((next.start - cx.now) as f64 / 60_000.0);
        if !next.all_day && mins <= remind && mins >= 0 && cx.stored("reminded").and_then(Value::as_str) != Some(&key) {
            let join = (!next.join.is_empty()).then(|| next.join.clone());
            cx.notify(&next.title, &format!("Starts in {mins} minute{}", if mins == 1 { "" } else { "s" }), join);
            cx.set_stored("reminded", json!(key));
        }
    }
}

impl Connector for Calendar {
    fn every(&self, _: &Cx) -> Option<Duration> { Some(Duration::from_secs(300)) }
    fn run(&mut self, cx: &mut Cx) -> Result<(), String> {
        let now = cx.now;
        // a run between the five-minute fetches (a meeting's two-minute mark, a reminder) uses the events it has
        if self.fetched == 0 || now - self.fetched >= 290_000 {
            let secret = cx.secret("ics")?.to_string();
            let url = match secret.get(..7) { Some(p) if p.eq_ignore_ascii_case("webcal:") => format!("https:{}", &secret[7..]), _ => secret.clone() };
            // the address never shows in an error (it is the secret)
            let text = cx.text(&url, &[]).map_err(|e| format!("could not read the calendar: {}", e.replace(&url, "(its address)")))?;
            let mut events: Vec<Ev> = parse_ics(&text).into_iter().filter(|e| live(e, now) || (!e.join.is_empty() && e.start > now - 600_000)).collect();
            events.sort_by_key(|e| e.start);
            self.events = events;
            self.fetched = now;
        }
        self.join_now(cx);
        // the next look is at a meeting's two-minute mark and at its end of joining, not just every five minutes
        for e in self.events.iter().filter(|x| !x.join.is_empty() && !x.all_day).take(3) {
            for at in [e.start - 120_000, e.start + 601_000] { if at > now && at - now < 300_000 { cx.wake_in(at - now) } }
        }
        self.events.retain(|e| live(e, now) || !e.join.is_empty());
        let Some(next) = self.events.iter().find(|e| live(e, now)).cloned() else { cx.remove("card"); cx.remove("next"); return Ok(()) };
        let mins = js_round((next.start - now) as f64 / 60_000.0);
        let soon = mins < 60 && !next.all_day;
        let at = if next.all_day { pebble_core::time::long_date(next.start) } else { pebble_core::time::clock_time(next.start) };
        let first = if soon { format!("in {mins} min") } else { at.clone() };
        let items = lines(std::iter::once(first).chain(self.events.iter().skip(1).take(2).map(|e| e.title.clone())));
        cx.show("card", Widget { items, ..widget(Kind::Card, "Next", next.title.clone(), "focus", Tone::Plain) });
        let chip = if soon { format!("{} · {mins}m", crate::api::cut(&next.title, 18)) } else { at };
        cx.show("next", widget(Kind::Chip, "", chip, "", Tone::Plain));
        let due = next.start - (cx.num("remindMinutes", 5.0) * 60_000.0) as i64;
        if !next.all_day && due > now && due - now < 300_000 { cx.wake_in(due - now + 1000) }
        Self::remind_of(&next, cx);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::test::{cx, fake, notices, shown};

    #[test]
    fn utc_local_and_all_day_starts_folded_lines() {
        let ev = parse_ics("BEGIN:VEVENT\r\nSUMMARY:Design\r\n  review\r\nDTSTART:20261103T090000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Holiday\r\nDTSTART;VALUE=DATE:20261224\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Local\r\nDTSTART;TZID=Europe/Amsterdam:20261103T143000\r\nEND:VEVENT");
        assert_eq!(ev[0].title, "Design review");
        assert_eq!(pebble_core::time::iso(ev[0].start), "2026-11-03T09:00:00.000Z");
        assert_eq!((ev[1].title.as_str(), ev[1].all_day), ("Holiday", true));
        assert_eq!(ev[1].start, local_to_utc(2026, 12, 24, 0, 0, 0));
        assert_eq!(ev[2].start, local_to_utc(2026, 11, 3, 14, 30, 0), "a named zone is read as local time");
        assert!(!ev[2].all_day);
        // Outlook quotes a zone name with a colon in it
        let outlook = parse_ics("BEGIN:VEVENT\nSUMMARY:Sync\nDTSTART;TZID=\"(UTC+01:00) Amsterdam, Berlin\":20261103T143000\nEND:VEVENT");
        assert_eq!(outlook[0].start, local_to_utc(2026, 11, 3, 14, 30, 0));
        // an all-day event stays all its day
        let day = Ev { title: "Holiday".into(), start: 0, all_day: true, join: String::new() };
        assert!(live(&day, 23 * 3_600_000) && !live(&day, 25 * 3_600_000));
    }

    #[test]
    fn recurring_shows_its_first_date_and_a_bad_start_is_left_out() {
        let ev = parse_ics("BEGIN:VEVENT\nSUMMARY:Weekly\nRRULE:FREQ=WEEKLY\nDTSTART:20260105T080000Z\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:Broken\nDTSTART:soon\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:20260105T080000Z\nEND:VEVENT");
        assert_eq!(ev.len(), 2);
        assert_eq!(pebble_core::time::iso(ev[0].start), "2026-01-05T08:00:00.000Z");
        assert_eq!(ev[1].title, "(no title)");
    }

    #[test]
    fn an_online_meetings_address_becomes_its_join_link() {
        let ics = ["BEGIN:VEVENT", "SUMMARY:Standup", "DTSTART:20261103T090000Z",
            "DESCRIPTION:Join: https://teams.microsoft.com/l/meetup-join/19%3ameeting_x%40thread.v2/0?context=y\\nBye", "END:VEVENT",
            "BEGIN:VEVENT", "SUMMARY:Call", "DTSTART:20261103T100000Z", "LOCATION:https://us02web.zoom.us/j/123?pwd=abc", "END:VEVENT",
            "BEGIN:VEVENT", "SUMMARY:Lunch", "DTSTART:20261103T120000Z", "END:VEVENT"].join("\r\n");
        let joins: Vec<String> = parse_ics(&ics).into_iter().map(|e| e.join).collect();
        assert_eq!(joins, ["https://teams.microsoft.com/l/meetup-join/19%3ameeting_x%40thread.v2/0?context=y", "https://us02web.zoom.us/j/123?pwd=abc", ""]);
        assert_eq!(join_link("LOCATION:https://meet.google.com/abc-defg-hij"), "https://meet.google.com/abc-defg-hij");
        assert_eq!(join_link("URL:https://acme.webex.com/meet/sam"), "https://acme.webex.com/meet/sam");
    }

    fn stamp(ms: i64) -> String {
        let (y, m, d) = pebble_core::time::civil(ms.div_euclid(86_400_000));
        let s = ms.rem_euclid(86_400_000) / 1000;
        format!("{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z", s / 3600, s / 60 % 60, s % 60)
    }

    #[test]
    fn next_event_card_chip_join_and_one_reminder() {
        let now = 1_796_385_600_000; // the test cx's now
        let ics = format!("BEGIN:VEVENT\nSUMMARY:Standup\nDTSTART:{}\nLOCATION:https://meet.google.com/abc\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:Lunch\nDTSTART:{}\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:Old\nDTSTART:{}\nEND:VEVENT",
            stamp(now + 4 * 60_000), stamp(now + 3 * 3_600_000), stamp(now - 3_600_000));
        let (f, asked) = fake(vec![("https://cal.io/me.ics", 200, &ics)]);
        let mut c = cx("calendar", json!({ "remindMinutes": 5 }), f);
        c.secrets.insert("ics".into(), "webcal://cal.io/me.ics".into());
        let mut cal = Calendar::default();
        cal.run(&mut c).unwrap();
        assert_eq!(shown(&c, "card").unwrap().text, "Standup");
        assert_eq!(shown(&c, "card").unwrap().items[0].text, "in 4 min");
        assert_eq!(shown(&c, "next").unwrap().text, "Standup · 4m");
        assert!(shown(&c, "join").is_none(), "Join shows from two minutes before");
        assert_eq!(c.wake, Some(2 * 60_000), "it looks again at the two-minute mark");
        assert_eq!(notices(&c), [("Standup".to_string(), "Starts in 4 minutes".to_string())]);

        c.out.clear();
        c.now += 2 * 60_000;
        cal.run(&mut c).unwrap();
        let j = shown(&c, "join").unwrap();
        assert_eq!((j.kind, j.link.as_deref(), j.ends_ms), (Kind::Activity, Some("https://meet.google.com/abc"), Some(now + 14 * 60_000)));
        assert!(notices(&c).is_empty(), "reminded once");
        assert_eq!(asked.lock().unwrap().len(), 1, "between the five-minute fetches it uses what it has");

        let mut gone = cx("calendar", json!({}), fake(vec![("https://cal.io/me.ics", 403, "")]).0);
        gone.secrets.insert("ics".into(), "https://cal.io/me.ics".into());
        let e = Calendar::default().run(&mut gone).unwrap_err();
        assert!(!e.contains("me.ics"), "the secret address never shows: {e}");
    }
}
