// Webhook inbox (plugins/webhook): POST JSON to the address in Settings → Connectors → Webhook inbox:
//   {"title": "Deploy", "text": "Done"}                    → a notification
//   {"title": "Backup", "text": "Uploading", "progress": 40} → live in the island until progress reaches 100
use super::*;
use crate::api::{cut, js_round, text_of};

pub(crate) const DEF: Def = Def {
    id: "webhook", name: "Webhook inbox", icon: "agents",
    description: "A local web address anything can POST to (scripts, n8n, CI on this PC): {\"title\", \"text\"} becomes a notification; with \"progress\" (0-100) it shows live in the island.",
    secrets: &[],
    fields: Vec::new,
    make: || Box::new(Webhook),
};

pub(crate) struct Webhook;

/// "Nightly Backup!" → "in-nightly-backup-"
pub(crate) fn widget_id(title: &str) -> String {
    let mut slug = String::new();
    for c in title.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() { slug.push(c) } else if !slug.ends_with('-') { slug.push('-') }
    }
    format!("in-{}", cut(&slug, 30))
}

impl Connector for Webhook {
    fn every(&self, _: &Cx) -> Option<Duration> { None }
    fn run(&mut self, _: &mut Cx) -> Result<(), String> { Ok(()) }
    fn webhook(&mut self, cx: &mut Cx, body: &Value) {
        if !body.is_object() { return }
        let title = match text_of(body.get("title")) { t if t.is_empty() => "Webhook".into(), t => cut(&t, 60) };
        let text = cut(&text_of(body.get("text")), 200);
        let id = widget_id(&title);
        match body["progress"].as_f64() {
            Some(p) if p < 100.0 => {
                let text = if text.is_empty() { format!("{}%", js_round(p)) } else { text };
                cx.show(&id, Widget { progress: Some(p as f32), ..widget(Kind::Activity, &title, text, "agents", Tone::Plain) });
            }
            _ => {
                cx.remove(&id);
                cx.notify(&title, &if text.is_empty() { t("x.webhook.done", &[]) } else { text }, body["link"].as_str().map(String::from));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::test::{cx, fake, notices, shown};

    #[test]
    fn progress_shows_live_and_the_end_is_a_notification() {
        let mut c = cx("webhook", json!({}), fake(vec![]).0);
        Webhook.webhook(&mut c, &json!({ "title": "Nightly Backup", "progress": 40 }));
        let w = shown(&c, "in-nightly-backup").unwrap();
        assert_eq!((w.kind, w.text.as_str(), w.progress), (Kind::Activity, "40%", Some(40.0)));
        Webhook.webhook(&mut c, &json!({ "title": "Nightly Backup", "progress": 100, "link": "https://ci.io/1" }));
        assert_eq!(notices(&c), [("Nightly Backup".to_string(), "Done".to_string())]);
        Webhook.webhook(&mut c, &json!("not an object"));
        assert_eq!(widget_id("Deploy: prod!"), "in-deploy-prod-");
    }
}
