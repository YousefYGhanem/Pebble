// What your agents did: the last 40 finished turns (app/main/history.ts), pure; the app saves them.
use crate::*;

pub const MAX: usize = 40;

fn cut(s: &str, n: usize) -> String { s.chars().take(n).collect() }

/// The history with this finished session first; unchanged for sessions with no prompt and for scripts.
pub fn add(items: &[HistoryItem], s: &Session, now: i64) -> Vec<HistoryItem> {
    let Some(prompt) = s.prompt.as_deref().filter(|p| !p.is_empty()).filter(|_| s.agent != Agent::Cli) else { return items.to_vec() };
    let item = HistoryItem {
        at: now, agent: s.agent, project: s.project.clone(), cwd: s.cwd.clone(), prompt: cut(prompt, 500),
        result: cut(s.message.as_deref().unwrap_or(""), 1000), files: s.files.len() as u32,
        // like JS Math.round: halves go up
        seconds: s.started_at.map_or(0, |t| (((now - t) as f64) / 1000.0 + 0.5).floor().max(0.0) as u32),
    };
    std::iter::once(item).chain(items.iter().cloned()).take(MAX).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_capped_and_scripts_skipped() {
        let s = Session { agent: Agent::Claude, project: "p".into(), prompt: Some("fix".into()), message: Some("ok".into()), files: vec!["a".into()], started_at: Some(1_000), ..Default::default() };
        let mut h = add(&[], &s, 4_600);
        assert_eq!((h[0].prompt.as_str(), h[0].result.as_str(), h[0].files, h[0].seconds, h[0].at), ("fix", "ok", 1, 4, 4_600));
        for _ in 0..50 { h = add(&h, &s, 5_000) }
        assert_eq!(h.len(), MAX);
        assert_eq!(add(&h, &Session { agent: Agent::Cli, ..s.clone() }, 1), h);
        assert_eq!(add(&h, &Session { prompt: None, ..s }, 1), h);
    }
}
