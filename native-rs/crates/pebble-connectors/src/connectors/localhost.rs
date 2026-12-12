// Local servers (plugins/localhost): every 15 seconds, which of your dev servers answer on this PC. Any answer (even a
// 404) means it is up; no answer means it is not running. Nothing leaves the PC.
use super::*;
use regex::Regex;
use std::sync::LazyLock;

pub(crate) const DEF: Def = Def {
    id: "localhost", name: "Local servers", icon: "web",
    description: "Your dev servers on this PC (localhost:3000, 5173…): which are up, as a chip and a card you click to open, and a notification when one stops.",
    secrets: &[],
    fields: || vec![
        field("ports", "Ports to watch", FieldKind::List, false, json!(["3000", "5173", "8080", "4200", "8000"])),
        field("stopped", "Tell me when one stops", FieldKind::Bool, false, json!(true)),
    ],
    make: || Box::<Localhost>::default(),
};

static PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(https?://)?(localhost|127\.0\.0\.1)?:?").unwrap());

/// The ports to watch, as people write them ("5173", ":5173", "localhost:5173"): 1–65535, each once, at most 12.
pub(crate) fn ports(list: &[String]) -> Vec<u16> {
    let mut out = vec![];
    for p in list {
        let s = PREFIX.replace(p.trim(), "");
        let s = s.split('/').next().unwrap_or("");
        if let Ok(n) = s.trim().parse::<u16>() && n > 0 && !out.contains(&n) { out.push(n) }
    }
    out.truncate(12);
    out
}

/// what answered at the last look, since Pebble started (not kept: after a reboot every server is gone, and you know)
#[derive(Default)]
pub(crate) struct Localhost { was: Option<Vec<u16>> }

impl Connector for Localhost {
    fn every(&self, _: &Cx) -> Option<Duration> { Some(Duration::from_secs(15)) }
    fn run(&mut self, cx: &mut Cx) -> Result<(), String> {
        let watch = ports(&cx.list("ports"));
        let up: Vec<u16> = watch.iter().copied().filter(|p| cx.get(&format!("http://localhost:{p}/"), &[]).is_ok()).collect();
        let open = up.first().map(|p| format!("http://localhost:{p}/"));
        if up.is_empty() { cx.remove("chip") } else {
            let text = format!("● {}", up.iter().map(|p| format!(":{p}")).collect::<Vec<_>>().join(" "));
            cx.show("chip", Widget { link: open.clone(), ..widget(Kind::Chip, "", text, "", Tone::Ok) });
        }
        let text = if up.is_empty() { "None running".into() } else { format!("{} running", up.len()) };
        let items = lines(watch.iter().map(|p| format!("{} localhost:{p}", if up.contains(p) { "●" } else { "○" })));
        cx.show("card", Widget { items, link: open, ..widget(Kind::Card, "Local servers", text, "web", if up.is_empty() { Tone::Info } else { Tone::Ok }) });
        // one that was up and stopped answering
        if let Some(was) = &self.was && cx.flag("stopped", true) {
            for p in was.iter().filter(|p| !up.contains(p)) { cx.notify("A local server stopped", &format!("localhost:{p} is not answering any more"), None) }
        }
        self.was = Some(up);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::test::{cx, fake, notices, shown};

    #[test]
    fn ports_as_people_write_them_each_once_nothing_odd() {
        let l: Vec<String> = ["3000", ":5173", "localhost:8080", "http://127.0.0.1:4200/", "3000", "abc", "70000", "0"].map(String::from).into();
        assert_eq!(ports(&l), [3000, 5173, 8080, 4200]);
        assert_eq!(ports(&[]), [] as [u16; 0]);
    }

    #[test]
    fn up_ones_as_chip_and_card_and_a_notification_when_one_stops() {
        let mut c = cx("localhost", json!({ "ports": ["3000", "5173"] }), fake(vec![("http://localhost:3000/", 404, ""), ("http://localhost:5173/", 200, "")]).0);
        let mut l = Localhost::default();
        l.run(&mut c).unwrap();
        let chip = shown(&c, "chip").unwrap();
        assert_eq!((chip.text.as_str(), chip.link.as_deref()), ("● :3000 :5173", Some("http://localhost:3000/")));
        c.fetch = fake(vec![("http://localhost:5173/", 200, "")]).0;
        l.run(&mut c).unwrap();
        assert_eq!(notices(&c), [("A local server stopped".to_string(), "localhost:3000 is not answering any more".to_string())]);
        assert_eq!(shown(&c, "card").unwrap().items[0].text, "○ localhost:3000");
        // a fresh start (after a reboot) never tells about servers from before it
        let mut fresh = cx("localhost", json!({ "ports": ["3000"] }), fake(vec![]).0);
        Localhost::default().run(&mut fresh).unwrap();
        assert!(notices(&fresh).is_empty());
    }
}
