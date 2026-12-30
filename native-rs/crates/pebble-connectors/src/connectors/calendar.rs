// Calendar (plugins/calendar): the next events from an iCal (.ics) link. The address itself is a secret (anyone who
// has it can read your calendar), so it is kept encrypted.
// shortcut: repeating events (RRULE) expand for DAILY, WEEKLY (with BYDAY), MONTHLY and YEARLY with INTERVAL, COUNT,
// UNTIL and EXDATE; other rules (BYMONTHDAY, BYSETPOS, monthly BYDAY) show their first date, a moved single meeting
// (RECURRENCE-ID) shows next to its series, and named time zones are read as this PC's local time, as in Electron. A
// full iCal engine would handle all of it.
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

/// A moment as this PC's local (days since 1970, ms into the day).
fn local_parts(ms: i64) -> (i64, i64) {
    let l = ms + i64::from(pebble_core::time::utc_offset_minutes(ms)) * 60_000;
    (l.div_euclid(86_400_000), l.rem_euclid(86_400_000))
}

/// The first time a repeating event happens after `after`, from its first `start`; None when the series has ended.
/// Local dates, so a 9:00 meeting stays at 9:00 across a daylight-saving change.
fn next_of(start: i64, rrule: &str, exdates: &[i64], after: i64) -> Option<i64> {
    let r: std::collections::HashMap<&str, &str> = rrule.split(';').filter_map(|p| p.split_once('=')).collect();
    let step = r.get("INTERVAL").and_then(|v| v.parse::<i64>().ok()).unwrap_or(1).max(1);
    let count = r.get("COUNT").and_then(|v| v.parse::<u32>().ok()).unwrap_or(u32::MAX);
    let until = r.get("UNTIL").and_then(|v| when(v));
    let freq = r.get("FREQ").copied().unwrap_or("");
    const DAYS: [&str; 7] = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];
    let byday: Option<Vec<i64>> = r.get("BYDAY").map(|v| v.split(',').filter_map(|d| DAYS.iter().position(|x| d.ends_with(x)).map(|i| i as i64)).collect());
    if ["BYMONTHDAY", "BYSETPOS", "BYMONTH"].iter().any(|k| r.contains_key(k)) || (byday.is_some() && freq != "WEEKLY")
        || !["DAILY", "WEEKLY", "MONTHLY", "YEARLY"].contains(&freq) { return Some(start) }
    let (day0, tod) = local_parts(start);
    let (y0, m0, d0) = pebble_core::time::civil(day0);
    let weekday = |day: i64| (day + 4).rem_euclid(7); // 1970-01-01 was a Thursday; 0 = Sunday
    let week0 = day0 - weekday(day0);
    let at = |y: i64, m: u32, d: u32| crate::api::local_to_utc(y, m, d, (tod / 3_600_000) as u32, (tod / 60_000 % 60) as u32, (tod / 1000 % 60) as u32);
    let mut seen = 0u32;
    for i in 0..20_000i64 {
        let (y, m, d) = match freq {
            "DAILY" => pebble_core::time::civil(day0 + i * step),
            "WEEKLY" if byday.is_some() => {
                let day = day0 + i;
                if ((day - week0) / 7) % step != 0 || !byday.as_ref().is_some_and(|b| b.contains(&weekday(day))) { continue }
                pebble_core::time::civil(day)
            }
            "WEEKLY" => pebble_core::time::civil(day0 + i * 7 * step),
            "MONTHLY" => {
                let months = i64::from(m0) - 1 + i * step;
                let (y, m) = (y0 + months.div_euclid(12), (months.rem_euclid(12) + 1) as u32);
                if pebble_core::time::civil(pebble_core::time::days_from_civil(y, m, d0)).2 != d0 { continue } // no 31 February
                (y, m, d0)
            }
            _ => {
                let y = y0 + i * step;
                if pebble_core::time::civil(pebble_core::time::days_from_civil(y, m0, d0)).1 != m0 { continue }
                (y, m0, d0)
            }
        };
        let t = at(y, m, d);
        seen += 1;
        if until.is_some_and(|u| t > u) || seen > count { return None }
        if t > after && !exdates.contains(&t) { return Some(t) }
    }
    None
}

/// The events of an .ics file; a repeating one at its next time after `now` (one still worth showing: today's all-day
/// event, a meeting you may still join).
pub(crate) fn parse_ics(text: &str, now: i64) -> Vec<Ev> {
    let text = FOLD.replace_all(text, "");
    EVENT.find_iter(&text).filter_map(|m| {
        let b = m.as_str();
        let all = |k: &str| b.lines().filter_map(|l| {
            let rest = l.strip_prefix(k)?;
            // the value starts at the first ':' outside quotes (Outlook: DTSTART;TZID="(UTC+01:00) Amsterdam":2026…)
            let value = if rest.starts_with(';') { value_after_params(rest)? } else { rest.strip_prefix(':')? };
            Some(value.trim().to_string())
        }).collect::<Vec<_>>();
        let get = |k: &str| all(k).into_iter().next().unwrap_or_default();
        let title = get("SUMMARY").replace("\\,", ",").replace("\\n", " ");
        let all_day = b.contains("DTSTART;VALUE=DATE:");
        let mut start = when(&get("DTSTART"))?;
        let rule = get("RRULE");
        if !rule.is_empty() {
            let ex: Vec<i64> = all("EXDATE").iter().flat_map(|v| v.split(',').filter_map(when).collect::<Vec<_>>()).collect();
            start = next_of(start, &rule, &ex, now - if all_day { 86_400_000 } else { 600_000 })?;
        }
        Some(Ev {
            title: if title.is_empty() { t("x.calendar.untitled", &[]) } else { title },
            start,
            all_day,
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
            Some(m) => cx.show("join", Widget { link: Some(m.join.clone()), started_ms: Some(m.start), ends_ms: Some(m.start + 600_000), ..widget(Kind::Activity, &m.title, t("x.calendar.join", &[]), "jump", Tone::Plain) }),
            None => cx.remove("join"),
        }
    }

    fn remind_of(next: &Ev, cx: &mut Cx) {
        let remind = cx.num("remindMinutes", 5.0) as i64;
        let key = format!("{}{}", next.title, next.start);
        let mins = js_round((next.start - cx.now) as f64 / 60_000.0);
        if !next.all_day && mins <= remind && mins >= 0 && cx.stored("reminded").and_then(Value::as_str) != Some(&key) {
            let join = (!next.join.is_empty()).then(|| next.join.clone());
            cx.notify(&next.title, &count_of("x.calendar.starts1", "x.calendar.starts", mins as usize), join);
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
            let mut events: Vec<Ev> = parse_ics(&text, now).into_iter().filter(|e| live(e, now) || (!e.join.is_empty() && e.start > now - 600_000)).collect();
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
        let first = if soon { t("x.calendar.in", &[("n", &mins.to_string())]) } else { at.clone() };
        let items = lines(std::iter::once(first).chain(self.events.iter().skip(1).take(2).map(|e| e.title.clone())));
        let events = self.events.iter().filter(|e| !e.all_day).map(|e| (e.title.clone(), e.start)).collect();
        cx.show("card", Widget { items, events, ..widget(Kind::Card, &t("x.calendar.next", &[]), next.title.clone(), "focus", Tone::Plain) });
        let chip = if soon { format!("{} · {}", crate::api::cut(&next.title, 18), t("x.calendar.in", &[("n", &mins.to_string())])) } else { at };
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
        let ev = parse_ics("BEGIN:VEVENT\r\nSUMMARY:Design\r\n  review\r\nDTSTART:20261103T090000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Holiday\r\nDTSTART;VALUE=DATE:20261224\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nSUMMARY:Local\r\nDTSTART;TZID=Europe/Amsterdam:20261103T143000\r\nEND:VEVENT", 0);
        assert_eq!(ev[0].title, "Design review");
        assert_eq!(pebble_core::time::iso(ev[0].start), "2026-11-03T09:00:00.000Z");
        assert_eq!((ev[1].title.as_str(), ev[1].all_day), ("Holiday", true));
        assert_eq!(ev[1].start, local_to_utc(2026, 12, 24, 0, 0, 0));
        assert_eq!(ev[2].start, local_to_utc(2026, 11, 3, 14, 30, 0), "a named zone is read as local time");
        assert!(!ev[2].all_day);
        // Outlook quotes a zone name with a colon in it
        let outlook = parse_ics("BEGIN:VEVENT\nSUMMARY:Sync\nDTSTART;TZID=\"(UTC+01:00) Amsterdam, Berlin\":20261103T143000\nEND:VEVENT", 0);
        assert_eq!(outlook[0].start, local_to_utc(2026, 11, 3, 14, 30, 0));
        // an all-day event stays all its day
        let day = Ev { title: "Holiday".into(), start: 0, all_day: true, join: String::new() };
        assert!(live(&day, 23 * 3_600_000) && !live(&day, 25 * 3_600_000));
    }

    #[test]
    fn recurring_shows_its_first_date_and_a_bad_start_is_left_out() {
        let ev = parse_ics("BEGIN:VEVENT\nSUMMARY:Weekly\nRRULE:FREQ=WEEKLY\nDTSTART:20260105T080000Z\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:Broken\nDTSTART:soon\nEND:VEVENT\nBEGIN:VEVENT\nDTSTART:20260105T080000Z\nEND:VEVENT", 0);
        assert_eq!(ev.len(), 2);
        assert_eq!(pebble_core::time::iso(ev[0].start), "2026-01-05T08:00:00.000Z");
        assert_eq!(ev[1].title, "(no title)");
    }

    #[test]
    fn a_repeating_meeting_shows_its_next_time() {
        use crate::api::local_to_utc;
        // first on Monday 5 Jan 2026 at 9:00; now is Wednesday 21 Jan at noon
        let now = local_to_utc(2026, 1, 21, 12, 0, 0);
        let next = |rule: &str, extra: &str| parse_ics(&format!("BEGIN:VEVENT\nSUMMARY:Stand-up\nDTSTART:20260105T090000\nRRULE:{rule}\n{extra}END:VEVENT"), now).first().map(|e| e.start);
        let day = |m, d| Some(local_to_utc(2026, m, d, 9, 0, 0));
        assert_eq!(next("FREQ=DAILY", ""), day(1, 22));
        assert_eq!(next("FREQ=WEEKLY", ""), day(1, 26));
        assert_eq!(next("FREQ=WEEKLY;BYDAY=MO,WE,FR", ""), day(1, 23));
        assert_eq!(next("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO", ""), day(2, 2));
        assert_eq!(next("FREQ=DAILY", "EXDATE:20260122T090000\n"), day(1, 23));
        assert_eq!(next("FREQ=MONTHLY", ""), day(2, 5));
        assert_eq!(next("FREQ=WEEKLY;COUNT=2", ""), None); // ended
        assert_eq!(next("FREQ=DAILY;UNTIL=20260110T000000Z", ""), None);
    }

    #[test]
    fn an_online_meetings_address_becomes_its_join_link() {
        let ics = ["BEGIN:VEVENT", "SUMMARY:Standup", "DTSTART:20261103T090000Z",
            "DESCRIPTION:Join: https://teams.microsoft.com/l/meetup-join/19%3ameeting_x%40thread.v2/0?context=y\\nBye", "END:VEVENT",
            "BEGIN:VEVENT", "SUMMARY:Call", "DTSTART:20261103T100000Z", "LOCATION:https://us02web.zoom.us/j/123?pwd=abc", "END:VEVENT",
            "BEGIN:VEVENT", "SUMMARY:Lunch", "DTSTART:20261103T120000Z", "END:VEVENT"].join("\r\n");
        let joins: Vec<String> = parse_ics(&ics, 0).into_iter().map(|e| e.join).collect();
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
        assert_eq!(shown(&c, "card").unwrap().events, [("Standup".to_string(), now + 4 * 60_000), ("Lunch".to_string(), now + 3 * 3_600_000)]);
        assert_eq!(shown(&c, "next").unwrap().text, "Standup · in 4 min");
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
