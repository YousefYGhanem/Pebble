//! Pip's chat back end (app/main/ai/* and app/main/voices.ts): which AI answers, the answer streamed piece by piece,
//! the models to pick from, API keys kept encrypted, and the natural (Piper) voices. Everything here blocks: the app
//! calls it from worker threads, and stops an answer through the flag it hands in.
use serde::{Deserialize, Serialize};
use std::fmt;

pub mod actions;
pub mod chat;
pub mod keys;
pub mod models;
pub mod providers;
mod tool_server;
pub mod voices;
pub mod word;

/// An AI Pip can ask: `key` when it needs your API key, `model` the one used when Settings leaves it empty.
#[derive(Debug, PartialEq, Eq)]
pub struct Provider { pub id: &'static str, pub name: &'static str, pub key: bool, pub model: &'static str }

impl Provider {
    /// Its name in the app's language (the brands have one name everywhere).
    pub fn label(&self) -> &'static str { pebble_core::t_or(&format!("p.{}", self.id)).unwrap_or(self.name) }
}

/// The same list and order as app/shared/chat.ts (and `pebble_core::settings::PROVIDER_IDS`).
pub const PROVIDERS: &[Provider] = &[
    // free and keyless: Pollinations (an open model; limits per address). The default, so Pip answers from the first minute
    Provider { id: "free", name: "Free AI (Pollinations, no key)", key: false, model: "openai" },
    Provider { id: "claude-cli", name: "Claude Code (your plan)", key: false, model: "" },
    Provider { id: "codex-cli", name: "Codex (your ChatGPT login)", key: false, model: "" },
    Provider { id: "anthropic", name: "Anthropic API", key: true, model: "claude-opus-5-5" },
    Provider { id: "openai", name: "OpenAI API", key: true, model: "gpt-5-mini" },
    Provider { id: "gemini", name: "Gemini API", key: true, model: "gemini-2.5-flash" },
    Provider { id: "deepseek", name: "DeepSeek API", key: true, model: "deepseek-chat" },
];

/// The provider with that id; an unknown id (a hand-edited settings file) falls back to the free one.
pub fn provider(id: &str) -> &'static Provider { PROVIDERS.iter().find(|p| p.id == id).unwrap_or(&PROVIDERS[0]) }

/// A window you showed Pip: `image` is a PNG file name in the chat folder, `text` what OCR read on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Look { pub title: String, pub process: String, pub image: String, pub text: String }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role { User, Assistant }

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub role: Role,
    pub text: String,
    pub at: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// what Pip did, or asks to do, under this answer
    #[serde(skip)]
    pub actions: Vec<actions::Did>,
}

impl Message {
    pub fn user(text: &str) -> Message { Message { role: Role::User, text: text.into(), at: pebble_core::time::now_ms(), look: None, actions: vec![] } }
}

/// What went wrong, as the island shows it. `SignIn`: the claude or codex command is not signed in (the island offers
/// its sign-in; `/login` in the box opens it too).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiError {
    NeedsKey(&'static str),
    SignIn(String),
    Network(String),
    Provider(String),
}

impl AiError {
    /// A CLI's failure: a missing login is told apart (the Claude desktop app's own sign-in does not count).
    pub fn cli(msg: impl Into<String>) -> AiError {
        let msg = msg.into();
        let l = msg.to_lowercase();
        if ["not logged in", "login", "log in", "signin", "sign in", "auth"].iter().any(|w| l.contains(w)) { AiError::SignIn(msg) } else { AiError::Provider(msg) }
    }
}

impl fmt::Display for AiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AiError::NeedsKey(name) => f.write_str(&pebble_core::t("x.chat.needsKey", &[("provider", name)])),
            AiError::Network(m) => f.write_str(&pebble_core::t("x.chat.offline", &[("why", m)])),
            AiError::SignIn(m) | AiError::Provider(m) => f.write_str(m),
        }
    }
}
impl std::error::Error for AiError {}

/// Pip's instructions, with the time it is.
pub fn system(name: &str, now: i64) -> String {
    let day = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][pebble_core::time::local(now).2 as usize % 7];
    format!("You are {name}, a small friendly helper who lives in Pebble, an island at the top of the user's Windows screen. \
             Answer briefly and plainly. Use Markdown only when it helps (lists, code). It is {day} {}, the user's local time.", actions::local_time(now))
}

/// A message as text: a window you showed comes first, with what OCR read on it (models that cannot see images get only this).
pub fn text_of(m: &Message, note: &str) -> String {
    let Some(look) = &m.look else { return m.text.clone() };
    let ocr = if look.text.is_empty() { String::new() } else { format!(" Its text, read by OCR:\n{}", js_slice(&look.text, 6000)) };
    format!("[I am showing you a window: \"{}\" ({}).{note}{ocr}]\n\n{}", look.title, look.process, m.text)
}

/// The CLIs take one prompt: the conversation so far, written out. `note` may hold `{file}`, the screenshot's name.
pub fn transcript(system: &str, messages: &[Message], note: &str) -> String {
    let turns: Vec<String> = messages.iter().map(|m| {
        let note = match &m.look { Some(l) if !note.is_empty() => note.replace("{file}", &l.image), _ => String::new() };
        format!("{}: {}", if m.role == Role::User { "User" } else { "You" }, text_of(m, &note))
    }).collect();
    format!("{system}\n\n{}\n\nYou:", turns.join("\n\n"))
}

/// The first `n` UTF-16 units, as JS `slice(0, n)` (never splitting a character).
fn js_slice(s: &str, n: usize) -> &str {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        units += c.len_utf16();
        if units > n { return &s[..i] }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: Role, text: &str) -> Message { Message { role, text: text.into(), at: 0, look: None, actions: vec![] } }

    #[test]
    fn the_clis_get_the_conversation_written_out() {
        let m = [msg(Role::User, "a"), msg(Role::Assistant, "b"), msg(Role::User, "c")];
        assert_eq!(transcript("Be Pip.", &m, ""), "Be Pip.\n\nUser: a\n\nYou: b\n\nUser: c\n\nYou:");
    }

    #[test]
    fn a_window_you_show_goes_first_with_its_ocr_text_and_the_note() {
        let mut m = msg(Role::User, "what is this?");
        m.look = Some(Look { title: "Error".into(), process: "code".into(), image: "look-1.png".into(), text: "x".repeat(7000) });
        let t = text_of(&m, "");
        assert!(t.starts_with("[I am showing you a window: \"Error\" (code). Its text, read by OCR:\nxxx"));
        assert!(t.ends_with(&format!("{}]\n\nwhat is this?", "x".repeat(10))));
        assert_eq!(t.split("OCR:
").nth(1).unwrap().matches('x').count(), 6000);
        let p = transcript("S", &[m], " A screenshot of it is the file {file} in the current folder: look at it.");
        assert!(p.contains("(code). A screenshot of it is the file look-1.png in the current folder: look at it. Its text"));
        assert_eq!(text_of(&msg(Role::User, "hi"), " note"), "hi");
    }

    #[test]
    fn providers_and_errors() {
        assert_eq!(PROVIDERS.iter().map(|p| p.id).collect::<Vec<_>>(), pebble_core::settings::PROVIDER_IDS);
        assert_eq!(provider("nope").id, "free");
        assert!(matches!(AiError::cli("Claude Code: Not logged in · Please run /login"), AiError::SignIn(_)));
        assert!(matches!(AiError::cli("claude: not logged in"), AiError::SignIn(_)));
        assert!(matches!(AiError::cli("rate limited"), AiError::Provider(_)));
        assert_eq!(AiError::NeedsKey("DeepSeek API").to_string(), "DeepSeek API needs a key (Settings)");
    }
}
