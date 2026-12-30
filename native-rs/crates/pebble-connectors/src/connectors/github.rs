// GitHub (plugins/github) every 2 minutes: review requests, unread notifications, and the checks of your own open pull
// requests. While CI runs on one of them, the island shows it live (checks done of all) and looks every 30 seconds;
// when it ends you hear whether it passed or failed.
use super::*;
use crate::api::{enc, text_of};
use std::collections::HashMap;

pub(crate) const DEF: Def = Def {
    id: "github", name: "GitHub", icon: "agents",
    description: "Reviews waiting for you, your notifications, and your pull requests' CI: live on the island while it runs, then passed or failed. Approve, merge or run failed checks again from the card.",
    secrets: &["token"],
    fields: || vec![field("token", "A GitHub token: reads notifications and pull requests; the buttons need write access (stored encrypted)", FieldKind::Text, true, Value::Null)],
    make: || Box::<GitHub>::default(),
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

/// repo: "owner/name". mergeable: GitHub says so; all: every check is on the page we read; draft
struct Pr { title: String, number: String, repo: String, url: String, sha: String, ci: Ci, mergeable: bool, all: bool, draft: bool }

/// "pebble #7"
fn name(repo: &str, number: &str) -> String { format!("{} #{number}", repo.split('/').nth(1).unwrap_or(repo)) }

/// GitHub would merge it, and nothing speaks against it: "unstable" is a failed or waiting status that is no check run.
fn can_merge(pr: &Value) -> bool { pr["mergeable"] == true && !["unstable", "blocked", "behind"].iter().any(|s| pr["mergeable_state"] == *s) }

/// What you can do with one of your own pull requests: run failed checks again, or merge once everything passed.
fn buttons_for(p: &Pr) -> Vec<Button> {
    let button = |id: &str, label: &str, sure| vec![Button { id: id.into(), label: label.into(), sure }];
    if p.ci.running { return vec![] }
    if p.ci.failed > 0 { return button("rerun", "Run again", false) }
    // more checks than one page shows: not known to have passed
    if p.mergeable && p.all && !p.draft { button("merge", "Merge", true) } else { vec![] }
}

/// GitHub's no, in words.
fn why(status: u16, message: String) -> String {
    match status {
        401 | 403 | 404 => t("x.github.token", &[]),
        409 => t("x.github.moved", &[]),
        _ if message.is_empty() => t("x.github.answered", &[("n", &status.to_string())]),
        _ => message,
    }
}

/// A pull request a row stands for, as the card shows it.
#[derive(Clone)]
struct Known { repo: String, number: String, sha: String }

#[derive(Default)]
pub(crate) struct GitHub {
    known: HashMap<String, Known>,
    /// when you approved it: GitHub's search still lists it for a while
    approved: HashMap<String, i64>,
}

const APPROVED_MS: i64 = 180_000;

fn headers(auth: &str) -> [(&'static str, &str); 3] { [("Authorization", auth), ("Accept", "application/vnd.github+json"), ("X-GitHub-Api-Version", "2022-11-28")] }

fn change(cx: &Cx, h: &[(&str, &str)], method: &str, path: &str, body: &Value) -> Result<(), String> {
    let r = cx.send(method, &format!("{API}/repos/{path}"), h, body)?;
    if (200..300).contains(&r.status) { return Ok(()) }
    let said: Value = serde_json::from_str(&r.text).unwrap_or_default();
    let errors = said["errors"].as_array().into_iter().flatten().map(|e| if e.is_string() { text_of(Some(e)) } else { text_of(e.get("message")) });
    Err(why(r.status, std::iter::once(text_of(said.get("message"))).chain(errors).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(": ")))
}


impl Connector for GitHub {
    fn every(&self, _: &Cx) -> Option<Duration> { Some(Duration::from_secs(120)) }
    fn run(&mut self, cx: &mut Cx) -> Result<(), String> {
        let auth = format!("Bearer {}", cx.secret("token")?);
        let h = headers(&auth);
        let search = |q: &str| format!("{API}/search/issues?q={}&per_page=5", enc(q));
        let reviews = cx.json(&search("is:open is:pr review-requested:@me archived:false"), &h)?;
        // a fine-grained token may not read notifications (GitHub only lets classic ones): the rest still works
        let notes = cx.json(&format!("{API}/notifications?per_page=50"), &h).ok();
        let mine = cx.json(&search("is:open is:pr author:@me archived:false"), &h)?;

        // CI of your own pull requests: the head commit's check runs (at most 5 PRs)
        let mut prs = vec![];
        for pr in mine["items"].as_array().into_iter().flatten() {
            let repo = text_of(pr.get("repository_url")).replace(&format!("{API}/repos/"), "");
            let number = text_of(pr.get("number"));
            let full = cx.json(&format!("{API}/repos/{repo}/pulls/{number}"), &h)?;
            if full["state"] == "closed" { continue } // merged a moment ago: the search still lists it
            let sha = text_of(full["head"].get("sha"));
            let runs = cx.json(&format!("{API}/repos/{repo}/commits/{sha}/check-runs?per_page=100"), &h)?;
            let list = runs["check_runs"].as_array().map_or(&[][..], Vec::as_slice);
            prs.push(Pr {
                title: text_of(pr.get("title")), number, repo, url: text_of(pr.get("html_url")), sha, ci: ci_state(list),
                mergeable: can_merge(&full), all: runs["total_count"].as_u64().is_none_or(|n| n as usize <= list.len()), draft: pr["draft"] == true,
            });
        }
        let failing: Vec<&Pr> = prs.iter().filter(|p| p.ci.failed > 0).collect();
        let running: Vec<&Pr> = prs.iter().filter(|p| p.ci.running && p.ci.total > 0).collect();

        // live on the island while CI runs (the first one; the card lists the rest)
        if let Some(r) = running.first() {
            let failed = if r.ci.failed > 0 { format!(" · {}", t("x.github.failed", &[("n", &r.ci.failed.to_string())])) } else { String::new() };
            cx.show("ci", Widget {
                progress: Some((r.ci.done as f32 / r.ci.total as f32 * 100.0).round()), link: Some(format!("{}/checks", r.url)),
                ..widget(Kind::Activity, &name(&r.repo, &r.number), format!("CI {}/{}{failed}", r.ci.done, r.ci.total), "run", if r.ci.failed > 0 { Tone::Error } else { Tone::Info })
            });
            cx.wake_in(30_000);
        } else { cx.remove("ci") }

        // waiting for your review, without those you just approved
        let review_items = reviews["items"].as_array().cloned().unwrap_or_default();
        self.approved.retain(|_, at| cx.now - *at < APPROVED_MS);
        let asked: Vec<(String, Known, &Value)> = review_items.iter().map(|i| {
            let (repo, number) = (text_of(i.get("repository_url")).replace(&format!("{API}/repos/"), ""), text_of(i.get("number")));
            (format!("{repo}#{number}"), Known { repo, number, sha: String::new() }, i)
        }).filter(|(id, ..)| !self.approved.contains_key(id)).collect();
        let row = |p: &Pr| {
            let state = if p.ci.failed > 0 { format!(" · {}", count_of("x.github.bad1", "x.github.bad", p.ci.failed)) }
                else if p.ci.running { format!(" · {}", t("x.github.checks", &[("done", &format!("{}/{}", p.ci.done, p.ci.total))])) } else if p.ci.total > 0 { format!(" · {}", t("x.github.passed", &[])) } else { String::new() };
            Row {
                id: format!("{}#{}", p.repo, p.number), text: p.title.clone(), sub: format!("{}{}{state}", name(&p.repo, &p.number), if p.draft { format!(" · {}", t("x.github.draft", &[])) } else { String::new() }),
                tone: if p.ci.failed > 0 { Tone::Error } else if p.ci.running { Tone::Info } else { Tone::Ok }, link: Some(p.url.clone()), buttons: buttons_for(p), ..Default::default()
            }
        };
        let rows: Vec<Row> = asked.iter().take(3).map(|(id, k, i)| Row {
            id: id.clone(), text: text_of(i.get("title")), sub: format!("{} · {}", name(&k.repo, &k.number), t("x.github.waits", &[])), tone: Tone::Warn, link: Some(text_of(i.get("html_url"))),
            buttons: vec![Button { id: "approve".into(), label: "Approve".into(), sure: true }], ..Default::default()
        }).chain(prs.iter().map(row)).collect();
        self.known = prs.iter().map(|p| (format!("{}#{}", p.repo, p.number), Known { repo: p.repo.clone(), number: p.number.clone(), sha: p.sha.clone() }))
            .chain(asked.iter().map(|(id, k, _)| (id.clone(), k.clone()))).collect();

        let n = (reviews["total_count"].as_u64().unwrap_or(0) as usize).saturating_sub(review_items.len() - asked.len());
        let unread = notes.as_ref().and_then(Value::as_array).map_or(0, Vec::len);
        let tone = if !failing.is_empty() { Tone::Error } else if n > 0 { Tone::Warn } else { Tone::Ok };
        let count = if n > 0 { count_of("x.github.review1", "x.github.reviews", n) } else { "✓".into() };
        let unread_part = if unread > 0 { format!(" · {}", t("x.github.unread", &[("n", &unread.to_string())])) } else { String::new() };
        cx.show("count", Widget { value: Some(n.to_string()), ..widget(Kind::Chip, "", format!("{count}{unread_part}"), "", tone) });
        let items = lines(notes.map(|_| count_of("x.github.note1", "x.github.notes", unread)));
        let text = if n > 0 { count_of("x.github.forYou1", "x.github.forYou", n) } else { t("x.github.none", &[]) };
        let link = if n > 0 { "https://github.com/pulls/review-requested" } else { "https://github.com/notifications" };
        cx.show("card", Widget { rows, items, link: Some(link.into()), ..widget(Kind::Card, "GitHub", text, "agents", tone) });

        // tell once per new review request, per failed commit, and when CI you watched run has passed
        let list = |cx: &Cx, k: &str| cx.stored(k).and_then(Value::as_array).cloned().unwrap_or_default();
        let (seen, was_running) = (list(cx, "seen"), list(cx, "running"));
        for i in &review_items {
            if !seen.contains(&json!(format!("r{}", text_of(i.get("id"))))) { cx.notify(&t("x.github.requested", &[]), &text_of(i.get("title")), Some(text_of(i.get("html_url")))) }
        }
        for f in &failing {
            if !seen.contains(&json!(format!("f{}", f.sha))) && !f.ci.running { cx.notify(&t("x.github.ciFailed", &[]), &f.title, Some(format!("{}/checks", f.url))) }
        }
        for p in &prs {
            if was_running.contains(&json!(p.sha)) && !p.ci.running && p.ci.failed == 0 { cx.notify(&t("x.github.ciPassed", &[]), &p.title, Some(p.url.clone())) }
        }
        cx.set_stored("running", json!(running.iter().map(|p| p.sha.clone()).collect::<Vec<_>>()));
        let mut seen: Vec<String> = review_items.iter().map(|i| format!("r{}", text_of(i.get("id"))))
            .chain(failing.iter().filter(|f| !f.ci.running).map(|f| format!("f{}", f.sha))).collect();
        let skip = seen.len().saturating_sub(100);
        cx.set_stored("seen", json!(seen.split_off(skip)));
        Ok(())
    }

    fn act(&mut self, cx: &mut Cx, row: &str, button: &str) -> Result<(), String> {
        let pr = self.known.get(row).cloned().ok_or_else(|| t("x.github.closed", &[]))?;
        let (repo, number) = (&pr.repo, &pr.number);
        let auth = format!("Bearer {}", cx.secret("token")?);
        let h = headers(&auth);
        match button {
            "approve" => {
                change(cx, &h, "POST", &format!("{repo}/pulls/{number}/reviews"), &json!({ "event": "APPROVE" }))?;
                self.approved.insert(row.into(), cx.now);
            }
            "merge" => {
                let r = cx.json(&format!("{API}/repos/{repo}"), &h)?;
                let method = if r["allow_merge_commit"] != false { "merge" } else if r["allow_squash_merge"] != false { "squash" } else { "rebase" };
                change(cx, &h, "PUT", &format!("{repo}/pulls/{number}/merge"), &json!({ "sha": pr.sha, "merge_method": method }))?; // only the commit the card showed
            }
            "rerun" => {
                let runs = cx.json(&format!("{API}/repos/{repo}/actions/runs?head_sha={}&per_page=50", pr.sha), &h)?;
                let failed: Vec<String> = runs["workflow_runs"].as_array().into_iter().flatten()
                    .filter(|r| ["failure", "timed_out", "cancelled"].iter().any(|c| r["conclusion"] == *c)).map(|r| text_of(r.get("id"))).collect();
                if failed.is_empty() { return Err(t("x.github.elsewhere", &[])) }
                for id in failed { change(cx, &h, "POST", &format!("{repo}/actions/runs/{id}/rerun-failed-jobs"), &json!({}))?; }
                if !cfg!(test) { std::thread::sleep(Duration::from_secs(3)) } // GitHub needs a moment to say they run
            }
            _ => return Err("unknown button".into()),
        }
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
            (reviews, 200, r#"{"total_count":1,"items":[{"id":11,"number":3,"repository_url":"https://api.github.com/repos/a/b","title":"Fix the island","html_url":"https://github.com/a/b/pull/3"}]}"#.into()),
            (format!("{API}/notifications?per_page=50"), 200, "[{},{}]".into()),
            (mine, 200, r#"{"items":[{"repository_url":"https://api.github.com/repos/me/pebble","number":7,"title":"Widgets","html_url":"https://github.com/me/pebble/pull/7"}]}"#.into()),
            (format!("{API}/repos/me/pebble/pulls/7"), 200, r#"{"head":{"sha":"abc"},"mergeable":true}"#.into()),
            (format!("{API}/repos/me/pebble/commits/abc/check-runs?per_page=100"), 200, check_runs.into()),
        ]
    }

    fn run_with(c: &mut Cx, check_runs: &str) -> GitHub {
        let mut g = GitHub::default();
        again(&mut g, c, check_runs);
        g
    }

    fn again(g: &mut GitHub, c: &mut Cx, check_runs: &str) {
        let mut r = routes(check_runs);
        r.push((format!("{API}/repos/me/pebble"), 200, r#"{"allow_merge_commit":false}"#.into()));
        r.push((format!("{API}/repos/me/pebble/actions/runs?head_sha=abc&per_page=50"), 200, r#"{"workflow_runs":[{"id":5,"conclusion":"failure"},{"id":6,"conclusion":"success"}]}"#.into()));
        c.net.fetch = fake(r.iter().map(|(u, s, b)| (u.as_str(), *s, b.as_str())).collect()).0;
        g.run(c).unwrap();
    }

    /// Answers every change with this status and remembers what was asked.
    fn changes(c: &mut Cx, status: u16, text: &'static str) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
        let log = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        let l = log.clone();
        c.net.send = std::sync::Arc::new(move |method, url, h, body| {
            assert!(h.iter().any(|(k, v)| *k == "Authorization" && *v == "Bearer ghp_x"));
            l.lock().unwrap().push(format!("{method} {} {body}", url.trim_start_matches(API)));
            Ok(crate::Resp { status, text: text.into() })
        });
        log
    }

    #[test]
    fn approve_merge_and_run_again_from_the_card() {
        let mut c = cx("github", json!({}), fake(vec![]).0);
        c.secrets.insert("token".into(), "ghp_x".into());
        let labels = |c: &Cx| shown(c, "card").unwrap().rows.iter().map(|r| (r.id.clone(), r.sub.clone(), r.buttons.iter().map(|b| b.label.clone()).collect::<String>())).collect::<Vec<_>>();
        let passed = r#"{"total_count":1,"check_runs":[{"status":"completed","conclusion":"success"}]}"#;
        let mut g = run_with(&mut c, passed);
        assert_eq!(labels(&c), [("a/b#3".into(), "b #3 · waits for your review".into(), "Approve".into()), ("me/pebble#7".to_string(), "pebble #7 · checks passed".to_string(), "Merge".to_string())]);
        let log = changes(&mut c, 200, "{}");
        g.act(&mut c, "a/b#3", "approve").unwrap();
        g.act(&mut c, "me/pebble#7", "merge").unwrap();
        assert_eq!(*log.lock().unwrap(), [r#"POST /repos/a/b/pulls/3/reviews {"event":"APPROVE"}"#, r#"PUT /repos/me/pebble/pulls/7/merge {"sha":"abc","merge_method":"squash"}"#]);
        again(&mut g, &mut c, passed);
        assert_eq!(labels(&c).len(), 1, "approved: gone, though GitHub still lists it");
        assert_eq!(shown(&c, "count").unwrap().text, "✓ · 2 unread");

        again(&mut g, &mut c, r#"{"check_runs":[{"status":"completed","conclusion":"failure"}]}"#);
        assert_eq!(labels(&c)[0].2, "Run again");
        let log = changes(&mut c, 201, "");
        g.act(&mut c, "me/pebble#7", "rerun").unwrap();
        assert_eq!(*log.lock().unwrap(), ["POST /repos/me/pebble/actions/runs/5/rerun-failed-jobs {}"], "only the failed ones");
        for (status, text, want) in [(403, "{}", "write access"), (409, "{}", "New commits"), (405, r#"{"message":"Not mergeable"}"#, "Not mergeable"), (422, r#"{"message":"No","errors":["Can not approve your own pull request"]}"#, "No: Can not approve"), (500, "", "answered 500")] {
            changes(&mut c, status, text);
            assert!(g.act(&mut c, "me/pebble#7", "merge").unwrap_err().contains(want), "{status}");
        }
        assert!(g.act(&mut c, "x/y#1", "merge").is_err());
    }

    #[test]
    fn a_token_without_notifications_still_shows_the_rest_and_a_merged_one_is_gone() {
        let mut c = cx("github", json!({}), fake(vec![]).0);
        c.secrets.insert("token".into(), "ghp_x".into());
        let mut r = routes(r#"{"total_count":0,"check_runs":[]}"#);
        r[1].1 = 403;
        r[3].2 = r#"{"head":{"sha":"abc"},"mergeable":true,"state":"closed"}"#.into();
        c.net.fetch = fake(r.iter().map(|(u, s, b)| (u.as_str(), *s, b.as_str())).collect()).0;
        GitHub::default().run(&mut c).unwrap();
        let card = shown(&c, "card").unwrap();
        assert_eq!((card.rows.len(), card.items.len()), (1, 0), "only the review");
        assert!(can_merge(&json!({ "mergeable": true, "mergeable_state": "clean" })));
        assert!(!can_merge(&json!({ "mergeable": true, "mergeable_state": "unstable" })));
    }

    #[test]
    fn no_merge_while_checks_run_for_a_draft_or_with_more_checks_than_a_page() {
        let ok = Ci { total: 1, done: 1, failed: 0, running: false };
        let pr = |ci, mergeable, all, draft| Pr { title: String::new(), number: "1".into(), repo: "a/b".into(), url: String::new(), sha: String::new(), ci, mergeable, all, draft };
        assert_eq!(buttons_for(&pr(ok, true, true, false)).len(), 1);
        for p in [pr(ok, false, true, false), pr(ok, true, false, false), pr(ok, true, true, true), pr(Ci { done: 0, running: true, ..ok }, true, true, false)] { assert!(buttons_for(&p).is_empty()); }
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
