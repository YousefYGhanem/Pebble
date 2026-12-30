// Countdowns (plugins/countdowns): days until the dates you listed, worked out on this PC every hour and right after
// midnight. Nothing leaves this PC.
use super::*;
use crate::api::{local_day, local_to_utc};
use regex::Regex;
use std::sync::LazyLock;

pub(crate) const DEF: Def = Def {
    id: "countdowns", name: "Countdowns", icon: "focus",
    description: "Days until the dates you care about (a launch, a trip, Eid…): the nearest as a chip, all of them on a card, and a notification when one arrives. Nothing leaves this PC.",
    secrets: &[],
    fields: || vec![field("dates", "One per line, \"Name: 2026-12-31\" (a time too: \"Launch: 2026-12-01 09:00\")", FieldKind::List, true, Value::Null)],
    make: || Box::new(Countdowns),
};

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Day { pub name: String, pub at: i64 }

static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.*?)[:\-–]\s*(\d{4})-(\d{2})-(\d{2})(?:[ T](\d{1,2}):(\d{2}))?\s*$").unwrap());

/// "Name: 2026-12-31" or "Name: 2026-12-01 09:00" (local time), soonest first; lines that are not dates are left out.
pub(crate) fn parse(lines: &[String]) -> Vec<Day> {
    let mut out: Vec<Day> = lines.iter().filter_map(|l| {
        let c = LINE.captures(l.trim())?;
        let n = |i: usize| c.get(i).map_or(0, |m| m.as_str().parse::<u32>().unwrap_or(0));
        let (mo, d, h, mi) = (n(3), n(4), n(5), n(6));
        if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 { return None }
        let name = c[1].trim();
        Some(Day { name: if name.is_empty() { "–".into() } else { name.into() }, at: local_to_utc(i64::from(n(2)), mo, d, h, mi, 0) })
    }).collect();
    out.sort_by_key(|d| d.at);
    out
}

/// "today", "tomorrow", "in 12 days" (whole calendar days), or "in 3 h" on the day itself when a time was given.
pub(crate) fn left(at: i64, now: i64) -> String {
    let ((day_at, ms_at), (day_now, _)) = (local_day(at), local_day(now));
    let days = day_at - day_now;
    if days == 0 && at > now && ms_at >= 60_000 { return t("x.countdowns.hours", &[("n", &crate::api::js_round((at - now) as f64 / 3_600_000.0).max(1).to_string())]) }
    match days { 0 => t("x.countdowns.today", &[]), 1 => t("x.countdowns.tomorrow", &[]), n => t("x.countdowns.days", &[("n", &n.to_string())]) }
}

pub(crate) struct Countdowns;

impl Connector for Countdowns {
    fn every(&self, _: &Cx) -> Option<Duration> { Some(Duration::from_secs(3600)) }
    fn run(&mut self, cx: &mut Cx) -> Result<(), String> {
        let now = cx.now;
        // and right after midnight, so "tomorrow" turns into "today" on time
        cx.wake_in(86_400_000 - local_day(now).1 + 5000);
        let dates = parse(&cx.list("dates"));
        // a date stays "today" until its own day ends, not 24 h after its time
        let next: Vec<&Day> = dates.iter().filter(|d| local_day(d.at).0 >= local_day(now).0).collect();
        let Some(first) = next.first() else {
            cx.remove("chip");
            cx.show("card", Widget { items: lines([t("x.countdowns.add", &[])]), ..widget(Kind::Card, &t("x.countdowns.title", &[]), t("x.countdowns.none", &[]), "focus", Tone::Plain) });
            return Ok(());
        };
        let when = left(first.at, now);
        cx.show("chip", widget(Kind::Chip, "", format!("{} · {when}", first.name), "", if when == t("x.countdowns.today", &[]) { Tone::Ok } else { Tone::Info }));
        let items = lines(next.iter().skip(1).take(4).map(|d| format!("{}: {}", d.name, left(d.at, now))));
        cx.show("card", Widget { items, ..widget(Kind::Card, &t("x.countdowns.title", &[]), format!("{}: {when}", first.name), "focus", Tone::Plain) });
        // the day (or the moment) arrives: once
        let mut told: Vec<Value> = cx.stored("told").and_then(Value::as_array).cloned().unwrap_or_default();
        for d in &dates {
            let key = json!(format!("{}{}", d.name, d.at));
            if d.at <= now && now - d.at < 86_400_000 && !told.contains(&key) { cx.notify(&d.name, &t("x.countdowns.is", &[]), None); told.push(key); }
        }
        let skip = told.len().saturating_sub(50);
        cx.set_stored("told", Value::Array(told.split_off(skip)));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::test::{cx, fake, notices, shown};

    #[test]
    fn name_date_time_lines_soonest_first_in_whole_days() {
        let list = parse(&["Eid: 2027-03-10".into(), "Launch: 2026-12-01 09:00".into(), "nonsense".into(), "Trip - 2026-11-20".into()]);
        assert_eq!(list.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Trip", "Launch", "Eid"]);
        assert_eq!(list[1].at, local_to_utc(2026, 12, 1, 9, 0, 0));
        let now = local_to_utc(2026, 11, 17, 15, 0, 0);
        assert_eq!(left(local_to_utc(2026, 11, 20, 0, 0, 0), now), "in 3 days");
        assert_eq!(left(local_to_utc(2026, 11, 18, 0, 0, 0), now), "tomorrow");
        assert_eq!(left(local_to_utc(2026, 11, 17, 0, 0, 0), now), "today");
        assert_eq!(left(local_to_utc(2026, 11, 17, 18, 0, 0), now), "in 3 h");
        assert_eq!(parse(&["Party: 2026-12-31 18:00".into()])[0], Day { name: "Party".into(), at: local_to_utc(2026, 12, 31, 18, 0, 0) });
    }

    #[test]
    fn chip_card_and_a_notification_on_the_day_once() {
        let mut c = cx("countdowns", json!({ "dates": ["Trip: 2026-12-04", "Launch: 2027-01-10"] }), fake(vec![]).0);
        c.now = local_to_utc(2026, 12, 4, 10, 0, 0);
        Countdowns.run(&mut c).unwrap();
        let chip = shown(&c, "chip").unwrap();
        assert_eq!((chip.text.as_str(), chip.tone), ("Trip · today", Tone::Ok));
        assert_eq!(shown(&c, "card").unwrap().items[0].text, "Launch: in 37 days");
        assert_eq!(notices(&c), [("Trip".to_string(), "It is today!".to_string())]);
        c.out.clear();
        Countdowns.run(&mut c).unwrap();
        assert!(notices(&c).is_empty());
        assert!(c.wake.unwrap() <= 14 * 3_600_000 + 5000, "it looks again right after midnight");
    }
}
