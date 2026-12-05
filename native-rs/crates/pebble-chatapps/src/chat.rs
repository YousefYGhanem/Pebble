// What a chat app shows, turned into an island session (app/shared/chatapps.ts). Pure, so it is testable.
use pebble_state::{Agent, Session, Status};

/// One report from a chat: a browser tab (the extension) or a desktop app's window (UI Automation).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatUpdate {
    /// "claude.ai", "ChatGPT", "Claude (desktop)"…
    pub app: String,
    /// the chat's title (the tab or window title)
    pub title: String,
    pub streaming: bool,
    /// the last answer, as text
    pub answer: String,
}

pub(crate) fn first_chars(s: &str, n: usize) -> String { s.chars().take(n).collect() }

pub(crate) fn last_chars(s: &str, n: usize) -> String {
    let skip = s.chars().count().saturating_sub(n);
    s.chars().skip(skip).collect()
}

/// The answer ends by asking you something: its last line is a short question (a long paragraph ending in "?" is not).
pub fn asks_you(answer: &str) -> bool {
    let last = answer.trim().split('\n').map(str::trim).rfind(|l| !l.is_empty()).unwrap_or("");
    last.ends_with('?') && last.chars().count() <= 200
}

/// The next session state, and whether an answer just finished.
pub fn apply_chat(prev: Option<&Session>, id: &str, u: &ChatUpdate, now: i64) -> (Session, bool) {
    let mut s = prev.cloned().unwrap_or_else(|| Session {
        id: id.into(), agent: Agent::Web, project: u.app.clone(), status: Status::Ready, detail: u.title.clone(), replyable: true, ..Default::default()
    });
    s.at = now;
    if u.streaming {
        if s.status != Status::Running {
            s.status = Status::Running;
            s.started_at = Some(now);
            s.message = None;
            s.seen_at = None;
        }
        let last = first_chars(u.answer.trim().split('\n').next_back().unwrap_or(""), 140);
        s.detail = if last.is_empty() { "Answering…".into() } else { last };
        return (s, false);
    }
    let finished = prev.is_some_and(|p| p.status == Status::Running);
    if finished || (prev.is_none() && !u.answer.is_empty()) {
        let answer = u.answer.trim();
        let first = first_chars(answer.split('\n').next().unwrap_or(""), 140);
        s.status = Status::Done;
        s.message = Some(answer.into());
        s.detail = if first.is_empty() { u.title.clone() } else { first };
    }
    s.project = u.app.clone();
    (s, finished)
}

/// What UI Automation reads in a desktop chat app's window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Text, Button, Input }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item { pub t: Kind, pub n: String }

/// n starts with the word w (any case), as /^w\b/i does.
fn word(n: &str, w: &str) -> bool {
    let b = n.as_bytes();
    b.len() >= w.len() && b[..w.len()].eq_ignore_ascii_case(w.as_bytes()) && b.get(w.len()).is_none_or(|c| !(c.is_ascii_alphanumeric() || *c == b'_'))
}

/// A desktop chat app's items → (streaming, the last answer). Beta: their layout can change with any update.
pub fn read_chat(items: &[Item]) -> (bool, String) {
    let body = match items.iter().rposition(|i| i.t == Kind::Input) { Some(i) if i > 0 => &items[..i], _ => items };
    let streaming = items.iter().any(|i| i.t == Kind::Button && word(&i.n, "stop"));
    // each answer ends with its action buttons (Copy, Retry…): the texts just before the last "Copy" are the last answer
    let copy = body.iter().rposition(|i| i.t == Kind::Button && word(&i.n, "copy"));
    let end = if streaming { body.len() } else { copy.unwrap_or(body.len()) };
    let mut texts = Vec::new();
    for it in body[..end].iter().rev() {
        if texts.len() >= 60 { break }
        if it.t == Kind::Button && ["copy", "edit", "retry"].iter().any(|w| word(&it.n, w)) { break } // the message before
        if it.t == Kind::Text { texts.push(it.n.trim()) }
    }
    texts.reverse();
    texts.retain(|t| !t.is_empty());
    (streaming, last_chars(&texts.join("\n"), 4000))
}
