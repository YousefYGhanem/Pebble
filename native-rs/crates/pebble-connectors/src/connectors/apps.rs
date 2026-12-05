// Windows apps (plugins/apps): every 15 s, which open windows match your list. A match shows as an activity with how
// long it has been open (a call timer). Nothing leaves this PC.
use super::*;

pub(crate) const DEF: Def = Def {
    id: "apps", name: "Windows apps", icon: "focus",
    description: "Shows when an app you list is open (a call in Teams or Zoom, a recording in OBS…), from the titles of open windows. Nothing leaves this PC.",
    secrets: &[],
    fields: || vec![field("watch", "Words to look for: \"program\" or \"program: words in the title\", e.g. \"zoom\", \"teams: meeting\", \"obs64\"", FieldKind::List, false, json!(["teams: meeting", "zoom: meeting", "obs64"]))],
    make: || Box::new(Apps::default()),
};

#[derive(Default)]
pub(crate) struct Apps { current: String, since: i64 }

/// "teams: meeting" → ("teams", "meeting"); "obs64" → ("obs64", "")
pub(crate) fn rules(list: &[String]) -> Vec<(String, String)> {
    list.iter().map(|r| {
        let mut p = r.split(':').map(|s| s.trim().to_lowercase());
        (p.next().unwrap_or_default(), p.next().unwrap_or_default())
    }).collect()
}

/// The first window (topmost first) that matches a rule.
pub(crate) fn matching<'a>(wins: &'a [(String, String)], rules: &[(String, String)]) -> Option<&'a (String, String)> {
    wins.iter().find(|(process, title)| {
        let (p, t) = (process.to_lowercase(), title.to_lowercase());
        rules.iter().any(|(proc, words)| p.contains(proc.as_str()) && (words.is_empty() || t.contains(words.as_str())))
    })
}

impl Connector for Apps {
    fn every(&self, _: &Cx) -> Option<Duration> { Some(Duration::from_secs(15)) }
    fn run(&mut self, cx: &mut Cx) -> Result<(), String> {
        let wins = (cx.windows)();
        match matching(&wins, &rules(&cx.list("watch"))) {
            Some((process, title)) => {
                if *process != self.current { self.current = process.clone(); self.since = cx.now; }
                let text = if title.is_empty() { process.clone() } else { title.clone() };
                cx.show("open", Widget { started_ms: Some(self.since), ..widget(Kind::Activity, process, text, "focus", Tone::Plain) });
            }
            None => { self.current.clear(); cx.remove("open"); }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::test::{cx, fake, shown};
    use std::sync::Arc;

    #[test]
    fn a_listed_app_shows_with_how_long_it_has_been_open() {
        let mut c = cx("apps", json!({ "watch": ["teams: meeting", "obs64"] }), fake(vec![]).0);
        c.windows = Arc::new(|| vec![("explorer.exe".into(), "Files".into()), ("ms-teams.exe".into(), "Chat | Teams".into()), ("ms-teams.exe".into(), "Meeting with Sam | Teams".into())]);
        let mut a = Apps::default();
        a.run(&mut c).unwrap();
        let w = shown(&c, "open").unwrap();
        assert_eq!((w.kind, w.title.as_str(), w.text.as_str(), w.started_ms), (Kind::Activity, "ms-teams.exe", "Meeting with Sam | Teams", Some(c.now)));
        let since = c.now;
        c.now += 60_000;
        a.run(&mut c).unwrap();
        assert_eq!(shown(&c, "open").unwrap().started_ms, Some(since), "the timer keeps counting");
        c.windows = Arc::new(Vec::new);
        a.run(&mut c).unwrap();
        assert!(matches!(c.out.last(), Some(crate::api::Out::Remove(id)) if id == "open"));
    }

    #[test]
    fn rules_from_words() {
        assert_eq!(rules(&["Zoom: Meeting".into(), "obs64".into()]), [("zoom".into(), "meeting".into()), ("obs64".into(), String::new())]);
    }
}
