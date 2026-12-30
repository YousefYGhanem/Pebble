// Watch a value (plugins/watch): one value from a JSON API (a dotted path) or a page (a regular expression with one
// group), as a chip and a card; a notification when it changes, or only when it goes past the limits you set.
// Its regular expressions are Rust's (no look-around); "Find values" writes ones that work.
use super::*;

pub(crate) const DEF: Def = Def {
    id: "watch", name: "Watch a value", icon: "agents",
    description: "Watches one value on the web (a price, a status, a count) as a chip and a card. A notification when it changes, or only when it goes above or below the limits you set (a price alert).",
    secrets: &[],
    fields: || vec![
        field("url", "Address of the page or API (https://…)", FieldKind::Text, true, Value::Null),
        FieldDef { pick: Some("url"), ..field("path", "The value to watch (press Find values and pick it)", FieldKind::Text, true, Value::Null) },
        field("label", "What it is, e.g. BTC", FieldKind::Text, false, Value::Null),
        field("every", "How often: 30s, 5m, 1h", FieldKind::Text, false, json!("5m")),
        field("above", "Tell me when it goes above (optional)", FieldKind::Text, false, Value::Null),
        field("below", "Tell me when it goes below (optional)", FieldKind::Text, false, Value::Null),
    ],
    make: || Box::new(Watch),
};

pub(crate) fn pick(text: &str, path: &str) -> Option<String> { crate::pick::read_value(text, path) }

/// A value as a number ("$1,234.50" → 1234.5), or NaN; "" is 0 (JS Number).
fn num(v: &str) -> f64 {
    let s: String = v.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    if s.is_empty() { 0.0 } else { s.parse().unwrap_or(f64::NAN) }
}

/// Did the value just go past a limit you set? "above", "below", or None (also the first reading, or no limits).
pub(crate) fn crossed(before: Option<&str>, value: &str, above: &str, below: &str) -> Option<&'static str> {
    let before = before?;
    let (a, b, hi, lo) = (num(before), num(value), num(above), num(below));
    if !a.is_finite() || !b.is_finite() { return None }
    if !above.is_empty() && hi.is_finite() && a <= hi && b > hi { return Some("above") }
    if !below.is_empty() && lo.is_finite() && a >= lo && b < lo { return Some("below") }
    None
}

pub(crate) struct Watch;

fn every_of(cx: &Cx) -> String { let e = cx.str("every"); if e.is_empty() { "5m".into() } else { e } }

impl Connector for Watch {
    fn every(&self, cx: &Cx) -> Option<Duration> { Some(crate::api::interval(&every_of(cx)).unwrap_or(Duration::from_secs(300))) }
    fn run(&mut self, cx: &mut Cx) -> Result<(), String> {
        crate::api::interval(&every_of(cx))?;
        let (url, path, above, below) = (cx.str("url"), cx.str("path"), cx.str("above"), cx.str("below"));
        let label = match cx.str("label") { l if l.is_empty() => t("x.watch.value", &[]), l => l };
        let limits = !above.is_empty() || !below.is_empty();
        let value = pick(&cx.text(&url, &[])?, &path).ok_or_else(|| t("x.watch.nothing", &[("path", &path), ("url", &url)]))?;
        let before = cx.stored("value").and_then(Value::as_str).map(String::from);
        let outside = limits && ((!above.is_empty() && num(&value) > num(&above)) || (!below.is_empty() && num(&value) < num(&below)));
        let tone = if outside { Tone::Warn } else { Tone::Plain };
        cx.show("value", Widget { value: Some(value.clone()), ..widget(Kind::Chip, "", format!("{label} {value}"), "", tone) });
        let mut items = vec![];
        if let Some(b) = before.as_deref().filter(|b| *b != value) { items.push(t("x.watch.was", &[("value", b)])) }
        if limits {
            let parts: Vec<String> = [(!above.is_empty()).then(|| t(if below.is_empty() { "x.watch.aboveTell" } else { "x.watch.above" }, &[("value", &above)])), (!below.is_empty()).then(|| t("x.watch.belowTell", &[("value", &below)]))].into_iter().flatten().collect();
            items.push(parts.join(" · "));
        }
        cx.show("card", Widget { items: lines(items), link: Some(url.clone()), value: Some(value.clone()), ..widget(Kind::Card, &label, value.clone(), "agents", tone) });
        // with limits: only when it goes past one; without: every change
        let b = before.clone().unwrap_or_default();
        if let Some(went) = crossed(before.as_deref(), &value, &above, &below) {
            let (key, limit) = if went == "above" { ("x.watch.isAbove", &above) } else { ("x.watch.isBelow", &below) };
            cx.notify(&t(key, &[("label", &label), ("value", limit)]), &format!("{b} → {value}"), Some(url.clone()));
        } else if !limits && before.is_some() && b != value {
            cx.notify(&t("x.watch.changed", &[("label", &label)]), &format!("{b} → {value}"), Some(url.clone()));
        }
        cx.set_stored("value", json!(value));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::test::{cx, fake, notices, shown};

    #[test]
    fn a_json_path_or_a_regular_expression() {
        assert_eq!(pick(r#"{"data":{"price":42.5}}"#, "data.price").as_deref(), Some("42.5"));
        assert_eq!(pick(r#"{"items":[{"status":"ok"}]}"#, "items.0.status").as_deref(), Some("ok"));
        assert_eq!(pick("<p>Price: 1299 EUR</p>", r"Price: (\d+)").as_deref(), Some("1299"));
        assert_eq!(pick("<p>x</p>", "(unclosed"), None);
    }

    #[test]
    fn price_alerts_only_when_the_value_goes_past_a_limit() {
        assert_eq!(crossed(Some("$99.50"), "$101.20", "100", ""), Some("above"));
        assert_eq!(crossed(Some("101"), "102", "100", ""), None, "already above: told before");
        assert_eq!(crossed(Some("1,050"), "980", "", "1000"), Some("below"));
        assert_eq!(crossed(None, "120", "100", ""), None, "the first reading is no news");
        assert_eq!(crossed(Some("99"), "101", "", ""), None, "no limits");
    }

    #[test]
    fn chip_card_and_a_notification_on_change() {
        let mut c = cx("watch", json!({ "url": "https://x.io/p", "path": "price", "label": "BTC" }), fake(vec![("https://x.io/p", 200, r#"{"price":"100"}"#)]).0);
        Watch.run(&mut c).unwrap();
        assert_eq!(shown(&c, "value").unwrap().text, "BTC 100");
        assert!(notices(&c).is_empty());
        c.net.fetch = fake(vec![("https://x.io/p", 200, r#"{"price":"101"}"#)]).0;
        Watch.run(&mut c).unwrap();
        assert_eq!(notices(&c), [("BTC changed".to_string(), "100 → 101".to_string())]);
        assert_eq!(shown(&c, "card").unwrap().items[0].text, "was 100");
        assert_eq!(Watch.every(&c), Some(Duration::from_secs(300)));
        c.settings.insert("path".into(), json!("nothing.here"));
        assert!(Watch.run(&mut c).unwrap_err().contains("found nothing"));
    }
}
