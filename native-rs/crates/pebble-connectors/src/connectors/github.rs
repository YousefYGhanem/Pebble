// GitHub (plugins/github) every 2 minutes: review requests, unread notifications, and the checks of your own open pull
// requests. While CI runs on one of them, the island shows it live (checks done of all) and looks every 30 seconds;
// when it ends you hear whether it passed or failed.
use super::*;
use crate::api::{enc, text_of};

pub(crate) const DEF: Def = Def {
    id: "github", name: "GitHub", icon: "agents",
    description: "Reviews waiting for you, your notifications, and your pull requests' CI: live on the island while it runs, then passed or failed.",
    secrets: &["token"],
    fields: || vec![field("token", "A GitHub token (read access to notifications and pull requests; stored encrypted)", FieldKind::Text, true, Value::Null)],
    make: || Box::new(GitHub),
};

const API: &str = "https://api.github.com";

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ci { pub total: usize, pub done: usize, pub failed: usize, pub running: bool }

/// A commit's check runs, summed up.
pub(crate) fn ci_state(runs: &[Value]) -> Ci {
    let total = runs.len();
    let done = runs.iter().filter(|r| r["status"] == "completed").count();
    let failed = runs.iter().filter(|r| ["failure", "timed_out", "cancelled", "action_required"].iter().any(|c| r["conclusion"] == *c)).count();
    Ci { total, done, failed, running: done < total }
}

struct Pr { title: String, number: String, repo: String, url: String, sha: String, ci: Ci }

pub(crate) struct GitHub;

fn plural(n: usize) -> &'static str { if n == 1 { "" } else { "s" } }

impl Connector for GitHub {
    fn every(&self, _: &Cx) -> Option<Duration> { Some(Duration::from_secs(120)) }
    fn run(&mut self, cx: &mut Cx) -> Result<(), String> {
        let auth = format!("Bearer {}", cx.secret("token")?);
        let h = [("Authorization", auth.as_str()), ("Accept", "application/vnd.github+json"), ("X-GitHub-Api-Version", "2022-11-28")];
        let search = |q: &str| format!("{API}/search/issues?q={}&per_page=5", enc(q));
        let reviews = cx.json(&search("is:open is:pr review-requested:@me archived:false"), &h)?;
        let notes = cx.json(&format!("{API}/notifications?per_page=50"), &h)?;
        let mine = cx.json(&search("is:open is:pr author:@me archived:false"), &h)?;

        // CI of your own pull requests: the head commit's check runs (at most 5 PRs)
        let mut prs = vec![];
        for pr in mine["items"].as_array().into_iter().flatten() {
            let repo = text_of(pr.get("repository_url")).replace(&format!("{API}/repos/"), "");
            let number = text_of(pr.get("number"));
            let full = cx.json(&format!("{API}/repos/{repo}/pulls/{number}"), &h)?;
            let sha = text_of(full["head"].get("sha"));
            let runs = cx.json(&format!("{API}/repos/{repo}/commits/{sha}/check-runs?per_page=100"), &h)?;
            let ci = ci_state(runs["check_runs"].as_array().map_or(&[][..], Vec::as_slice));
            prs.push(Pr { title: text_of(pr.get("title")), number, repo: repo.split('/').nth(1).unwrap_or(&repo).into(), url: text_of(pr.get("html_url")), sha, ci });
        }
        let failing: Vec<&Pr> = prs.iter().filter(|p| p.ci.failed > 0).collect();
        let running: Vec<&Pr> = prs.iter().filter(|p| p.ci.running && p.ci.total > 0).collect();

        // live on the island while CI runs (the first one; the card lists the rest)
        if let Some(r) = running.first() {
            let failed = if r.ci.failed > 0 { format!(" · {} failed", r.ci.failed) } else { String::new() };
            cx.show("ci", Widget {
                progress: Some((r.ci.done as f32 / r.ci.total as f32 * 100.0).round()), link: Some(format!("{}/checks", r.url)),
                ..widget(Kind::Activity, &format!("{} #{}", r.repo, r.number), format!("CI {}/{}{failed}", r.ci.done, r.ci.total), "run", if r.ci.failed > 0 { Tone::Error } else { Tone::Info })
            });
            cx.wake_in(30_000);
        } else { cx.remove("ci") }

        let n = reviews["total_count"].as_u64().unwrap_or(0) as usize;
        let unread = notes.as_array().map_or(0, Vec::len);
        let tone = if !failing.is_empty() { Tone::Error } else if n > 0 { Tone::Warn } else { Tone::Ok };
        let count = if n > 0 { format!("{n} review{}", plural(n)) } else { "✓".into() };
        let unread_part = if unread > 0 { format!(" · {unread} unread") } else { String::new() };
        cx.show("count", Widget { value: Some(n.to_string()), ..widget(Kind::Chip, "", format!("{count}{unread_part}"), "", tone) });
        let review_items = reviews["items"].as_array().cloned().unwrap_or_default();
        let items = lines(running.iter().map(|p| format!("CI running: {} ({}/{})", p.title, p.ci.done, p.ci.total))
            .chain(failing.iter().map(|f| format!("CI failed: {}", f.title)))
            .chain(review_items.iter().take(3).map(|i| format!("Review: {}", text_of(i.get("title")))))
            .chain([format!("{unread} unread notification{}", plural(unread))]));
        let text = if n > 0 { format!("{n} review{} for you", plural(n)) } else { "No reviews waiting".into() };
        let link = if n > 0 { "https://github.com/pulls/review-requested" } else { "https://github.com/notifications" };
        cx.show("card", Widget { items, link: Some(link.into()), ..widget(Kind::Card, "GitHub", text, "agents", tone) });

        // tell once per new review request, per failed commit, and when CI you watched run has passed
        let list = |cx: &Cx, k: &str| cx.stored(k).and_then(Value::as_array).cloned().unwrap_or_default();
        let (seen, was_running) = (list(cx, "seen"), list(cx, "running"));
        for i in &review_items {
            if !seen.contains(&json!(format!("r{}", text_of(i.get("id"))))) { cx.notify("Review requested", &text_of(i.get("title")), Some(text_of(i.get("html_url")))) }
        }
        for f in &failing {
            if !seen.contains(&json!(format!("f{}", f.sha))) && !f.ci.running { cx.notify("CI failed", &f.title, Some(format!("{}/checks", f.url))) }
        }
        for p in &prs {
            if was_running.contains(&json!(p.sha)) && !p.ci.running && p.ci.failed == 0 { cx.notify("CI passed", &p.title, Some(p.url.clone())) }
        }
        cx.set_stored("running", json!(running.iter().map(|p| p.sha.clone()).collect::<Vec<_>>()));
        let mut seen: Vec<String> = review_items.iter().map(|i| format!("r{}", text_of(i.get("id"))))
            .chain(failing.iter().filter(|f| !f.ci.running).map(|f| format!("f{}", f.sha))).collect();
        let skip = seen.len().saturating_sub(100);
        cx.set_stored("seen", json!(seen.split_off(skip)));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::test::{cx, fake, notices, shown};

    #[test]
    fn ci_checks_done_of_all_failures_still_running() {
        let runs = |v: Value| v.as_array().unwrap().clone();
        assert_eq!(ci_state(&runs(json!([{ "status": "completed", "conclusion": "success" }, { "status": "in_progress", "conclusion": null }, { "status": "queued", "conclusion": null }]))),
            Ci { total: 3, done: 1, failed: 0, running: true });
        assert_eq!(ci_state(&runs(json!([{ "status": "completed", "conclusion": "success" }, { "status": "completed", "conclusion": "failure" }]))),
            Ci { total: 2, done: 2, failed: 1, running: false });
        assert_eq!(ci_state(&[]), Ci { total: 0, done: 0, failed: 0, running: false });
    }

    fn routes(check_runs: &str) -> Vec<(String, u16, String)> {
        let reviews = format!("{API}/search/issues?q={}&per_page=5", enc("is:open is:pr review-requested:@me archived:false"));
        let mine = format!("{API}/search/issues?q={}&per_page=5", enc("is:open is:pr author:@me archived:false"));
        vec![
            (reviews, 200, r#"{"total_count":1,"items":[{"id":11,"title":"Fix the island","html_url":"https://github.com/a/b/pull/3"}]}"#.into()),
            (format!("{API}/notifications?per_page=50"), 200, "[{},{}]".into()),
            (mine, 200, r#"{"items":[{"repository_url":"https://api.github.com/repos/me/pebble","number":7,"title":"Widgets","html_url":"https://github.com/me/pebble/pull/7"}]}"#.into()),
            (format!("{API}/repos/me/pebble/pulls/7"), 200, r#"{"head":{"sha":"abc"}}"#.into()),
            (format!("{API}/repos/me/pebble/commits/abc/check-runs?per_page=100"), 200, check_runs.into()),
        ]
    }

    fn run_with(c: &mut Cx, check_runs: &str) {
        let r = routes(check_runs);
        c.fetch = fake(r.iter().map(|(u, s, b)| (u.as_str(), *s, b.as_str())).collect()).0;
        GitHub.run(c).unwrap();
    }

    #[test]
    fn reviews_unread_ci_live_then_passed() {
        let mut c = cx("github", json!({}), fake(vec![]).0);
        c.secrets.insert("token".into(), "ghp_x".into());
        run_with(&mut c, r#"{"check_runs":[{"status":"completed","conclusion":"success"},{"status":"in_progress","conclusion":null}]}"#);
        assert_eq!(shown(&c, "count").unwrap().text, "1 review · 2 unread");
        let ci = shown(&c, "ci").unwrap();
        assert_eq!((ci.title.as_str(), ci.text.as_str(), ci.progress, ci.kind), ("pebble #7", "CI 1/2", Some(50.0), Kind::Activity));
        assert_eq!(c.wake, Some(30_000), "a look every 30 s while CI runs");
        assert_eq!(notices(&c), [("Review requested".to_string(), "Fix the island".to_string())]);
        assert_eq!(shown(&c, "card").unwrap().items.last().unwrap().text, "2 unread notifications");

        c.out.clear();
        run_with(&mut c, r#"{"check_runs":[{"status":"completed","conclusion":"success"},{"status":"completed","conclusion":"success"}]}"#);
        assert_eq!(notices(&c), [("CI passed".to_string(), "Widgets".to_string())], "the review was told already");
        assert!(matches!(c.out.iter().find(|o| matches!(o, crate::api::Out::Remove(_))), Some(crate::api::Out::Remove(id)) if id == "ci"));

        c.out.clear();
        c.set_stored("seen", json!([]));
        run_with(&mut c, r#"{"check_runs":[{"status":"completed","conclusion":"failure"}]}"#);
        assert!(notices(&c).contains(&("CI failed".to_string(), "Widgets".to_string())));
        assert_eq!(shown(&c, "count").unwrap().tone, Tone::Error);
    }
}
