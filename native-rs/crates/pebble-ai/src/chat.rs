//! Pip's chat (app/main/ai/chat.ts): the conversation lives in memory only (never on disk), Look's screenshots in the
//! `chat` folder until Clear. Share it as `Arc<Chat>`: `send` blocks on a worker while the UI reads `state()` and
//! calls `stop()` / `clear()` from its own thread.
use crate::keys::Keys;
use crate::models::{ModelChoice, list_models};
use crate::providers::{self, Ask};
use crate::{AiError, Look, Message, Role, provider};
use pebble_core::settings;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// How an answer is asked for: `providers::ask`, or a fake in tests.
pub type AskFn = Box<dyn Fn(&Ask, &mut dyn FnMut(&str)) -> Result<(), AiError> + Send + Sync>;

/// A stream that ended with no text and no error: never shown as nothing at all.
const COMPLETE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(180);
const NO_ANSWER: &str = "The AI sent no answer. Try again, or pick another model.";

/// What the island shows of the conversation.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatState {
    /// the provider's name
    pub provider: String,
    /// false while an API provider has no key yet ("Needs a key for {provider}")
    pub ready: bool,
    pub messages: Vec<Message>,
    /// the window that goes with your next message
    pub look: Option<Look>,
    pub busy: bool,
    pub error: Option<String>,
    /// the claude or codex command is not signed in: the island offers to open its sign-in
    pub sign_in: bool,
}

#[derive(Default)]
struct Inner { messages: Vec<Message>, look: Option<Look>, busy: bool, error: Option<String>, sign_in: bool, stop: Arc<AtomicBool> }

pub struct Chat { inner: Mutex<Inner>, keys: Mutex<Keys>, sandbox: PathBuf, ask: AskFn }

impl Chat {
    /// Keys from `data_dir\keys.secrets`; the CLIs and screenshots use `data_dir\chat`.
    pub fn new(data_dir: &Path) -> Chat { Chat::with_ask(data_dir, Box::new(providers::ask)) }

    pub fn with_ask(data_dir: &Path, ask: AskFn) -> Chat {
        let sandbox = data_dir.join("chat");
        if let Err(e) = std::fs::create_dir_all(&sandbox) { pebble_core::warn!("chat", "chat folder: {e}"); }
        Chat { inner: Mutex::default(), keys: Mutex::new(Keys::open(data_dir)), sandbox, ask }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> { self.inner.lock().unwrap_or_else(|e| e.into_inner()) }
    fn keys(&self) -> MutexGuard<'_, Keys> { self.keys.lock().unwrap_or_else(|e| e.into_inner()) }

    /// Where Look's screenshots go (`look-<n>.png`; Clear deletes them).
    pub fn folder(&self) -> &Path { &self.sandbox }

    pub fn has_key(&self, provider: &str) -> bool { self.keys().has(provider) }

    /// An empty key removes it; providers without keys refuse one.
    pub fn set_key(&self, provider: &str, key: &str) -> Result<(), String> { self.keys().set(provider, key) }

    pub fn state(&self, s: &settings::Chat) -> ChatState {
        let p = provider(&s.provider);
        let i = self.lock();
        ChatState { provider: p.name.into(), ready: !p.key || self.has_key(p.id), messages: i.messages.clone(), look: i.look.clone(), busy: i.busy, error: i.error.clone(), sign_in: i.sign_in }
    }

    /// Asks the chosen provider; `on_change` runs as the answer streams in (on this thread). Returns the whole answer
    /// when it finished (not stopped), for reading aloud. Blocking: call it from a worker.
    pub fn send(&self, s: &settings::Chat, name: &str, text: &str, on_change: &dyn Fn()) -> Option<String> {
        let p = provider(&s.provider);
        let key = self.keys().get(p.id);
        let (history, stop) = {
            let mut i = self.lock();
            if i.busy || text.trim().is_empty() { return None }
            i.sign_in = false;
            if p.key && key.is_none() { i.error = Some(AiError::NeedsKey(p.name).to_string()); drop(i); on_change(); return None }
            let look = i.look.take();
            i.messages.push(Message { look, ..Message::user(text.trim()) });
            let keep = i.messages.len().saturating_sub(40);
            i.messages.drain(..keep);
            let history = i.messages.clone();
            i.messages.push(Message { role: Role::Assistant, ..Message::user("") });
            i.busy = true;
            i.error = None;
            i.stop = Arc::new(AtomicBool::new(false));
            (history, i.stop.clone())
        };
        on_change();
        let model = if s.model.is_empty() { p.model } else { &s.model };
        let system = crate::system(if name.is_empty() { "Pip" } else { name });
        let a = Ask { provider: p.id, model, key: key.as_deref(), system: &system, messages: &history, sandbox: &self.sandbox, stop: &stop };
        let result = (self.ask)(&a, &mut |t| {
            if stop.load(Ordering::Relaxed) { return }
            if let Some(m) = self.lock().messages.last_mut().filter(|m| m.role == Role::Assistant) { m.text += t }
            on_change();
        });
        let stopped = stop.load(Ordering::Relaxed);
        let answer = {
            let mut i = self.lock();
            // a stream that ended with no text and no error: never shown as nothing at all
            let empty = i.messages.last().is_some_and(|m| m.role == Role::Assistant && m.text.is_empty());
            let result = if result.is_ok() && empty { Err(AiError::Provider(NO_ANSWER.into())) } else { result };
            if let Err(e) = result && !stopped {
                pebble_core::warn!("chat", "{}: {e}", p.id);
                i.sign_in = matches!(e, AiError::SignIn(_));
                i.error = Some(e.to_string());
            }
            let answer = if stopped { None } else { i.messages.last().filter(|m| m.role == Role::Assistant).map(|m| m.text.clone()) };
            if i.messages.last().is_some_and(|m| m.role == Role::Assistant && m.text.is_empty()) { i.messages.pop(); }
            i.busy = false;
            answer.filter(|t| !t.is_empty())
        };
        on_change();
        answer
    }

    /// Shows Pip a window: it goes with your next message (None takes it back).
    pub fn attach(&self, look: Option<Look>) { self.lock().look = look; }

    /// One whole answer outside the conversation (Fix in Word). Blocking.
    /// `stop` ends it early (its CLI too); it gives up after 3 minutes.
    pub fn complete(&self, s: &settings::Chat, system: &str, text: &str, stop: &AtomicBool) -> Result<String, AiError> {
        self.complete_within(s, system, text, stop, COMPLETE_TIMEOUT)
    }

    fn complete_within(&self, s: &settings::Chat, system: &str, text: &str, stop: &AtomicBool, limit: std::time::Duration) -> Result<String, AiError> {
        let p = provider(&s.provider);
        let key = self.keys().get(p.id);
        if p.key && key.is_none() { return Err(AiError::NeedsKey(p.name)) }
        let (ended, done, mut out) = (AtomicBool::new(false), AtomicBool::new(false), String::new());
        let messages = [Message::user(text)];
        let model = if s.model.is_empty() { p.model } else { &s.model };
        let start = std::time::Instant::now();
        let r = std::thread::scope(|sc| {
            // stopped, or too long: the provider is told to end (between lines of its answer)
            sc.spawn(|| while !done.load(Ordering::Relaxed) {
                if stop.load(Ordering::Relaxed) || start.elapsed() >= limit { ended.store(true, Ordering::Relaxed); break }
                std::thread::sleep(std::time::Duration::from_millis(100));
            });
            let r = (self.ask)(&Ask { provider: p.id, model, key: key.as_deref(), system, messages: &messages, sandbox: &self.sandbox, stop: &ended }, &mut |t| out += t);
            done.store(true, Ordering::Relaxed);
            r
        });
        if ended.load(Ordering::Relaxed) {
            return Err(AiError::Provider(if stop.load(Ordering::Relaxed) { "Stopped.".into() } else { "The AI took too long to answer (3 minutes). Try again, or pick another model.".into() }))
        }
        r?;
        if out.trim().is_empty() { return Err(AiError::Provider(NO_ANSWER.into())) }
        Ok(out)
    }

    /// The chosen provider's models (with its key). Blocking.
    pub fn models(&self, s: &settings::Chat) -> Result<Vec<ModelChoice>, AiError> {
        let p = provider(&s.provider);
        let key = self.keys().get(p.id);
        if p.key && key.is_none() { return Err(AiError::NeedsKey(p.name)) }
        list_models(p.id, key.as_deref())
    }

    /// Ends the answer being written (not an error).
    pub fn stop(&self) { self.lock().stop.store(true, Ordering::Relaxed); }

    /// Forgets the conversation; the screenshots go with it.
    pub fn clear(&self) {
        let mut i = self.lock();
        i.stop.store(true, Ordering::Relaxed);
        (i.messages, i.look, i.error) = (vec![], None, None);
        for f in std::fs::read_dir(&self.sandbox).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            let is_look = name.strip_prefix("look-").and_then(|r| r.strip_suffix(".png")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            if is_look { let _ = std::fs::remove_file(f.path()); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    fn settings(provider: &str) -> settings::Chat { settings::Chat { provider: provider.into(), model: String::new(), voice_send: true, read_aloud: false, voice: "windows".into() } }

    fn roles(c: &Chat, s: &settings::Chat) -> Vec<(Role, String)> { c.state(s).messages.into_iter().map(|m| (m.role, m.text)).collect() }

    #[test]
    fn a_question_that_hangs_is_stopped_or_times_out_and_an_empty_answer_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        // a provider that never answers until it is told to stop (as a CLI ends when killed)
        let chat = Chat::with_ask(d.path(), Box::new(|a, _| { while !a.stop.load(Ordering::Relaxed) { std::thread::sleep(std::time::Duration::from_millis(10)) } Ok(()) }));
        let s = settings("claude-cli");
        let stop = AtomicBool::new(true);
        assert_eq!(chat.complete(&s, "sys", "hi", &stop).unwrap_err().to_string(), "Stopped.");
        let err = chat.complete_within(&s, "sys", "hi", &AtomicBool::new(false), std::time::Duration::from_millis(200)).unwrap_err().to_string();
        assert!(err.contains("took too long"), "{err}");
        let empty = Chat::with_ask(d.path(), Box::new(|_, _| Ok(())));
        assert!(empty.complete(&s, "sys", "hi", &AtomicBool::new(false)).unwrap_err().to_string().contains("sent no answer"));
    }

    #[test]
    fn an_answer_streams_in_the_key_is_stored_encrypted_and_handed_only_to_its_provider() {
        let d = tempfile::tempdir().unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let chat = Chat::with_ask(d.path(), Box::new(move |a, on| {
            tx.lock().unwrap().send((a.provider.to_string(), a.model.to_string(), a.key.map(str::to_string), a.messages.to_vec())).unwrap();
            on("Hel");
            on("lo");
            Ok(())
        }));
        let s = settings("deepseek");
        assert!(!chat.state(&s).ready); // no key yet
        chat.set_key("deepseek", " sk-123 ").unwrap();
        assert!(!std::fs::read_to_string(d.path().join("keys.secrets")).unwrap().contains("sk-123"));
        assert!(chat.state(&s).ready);
        let changes = std::cell::Cell::new(0);
        assert_eq!(chat.send(&s, "Pip", "hi", &|| changes.set(changes.get() + 1)).as_deref(), Some("Hello"));
        assert!(changes.get() >= 3);
        let (provider, model, key, messages) = rx.recv().unwrap();
        assert_eq!((provider.as_str(), model.as_str(), key.as_deref()), ("deepseek", "deepseek-chat", Some("sk-123")));
        assert_eq!(messages.iter().map(|m| (m.role, m.text.as_str())).collect::<Vec<_>>(), [(Role::User, "hi")]);
        assert_eq!(roles(&chat, &s), [(Role::User, "hi".into()), (Role::Assistant, "Hello".into())]);
        assert!(!chat.state(&s).busy);
    }

    #[test]
    fn a_failure_shows_its_reason_stopping_is_not_a_failure() {
        let d = tempfile::tempdir().unwrap();
        let s = settings("claude-cli");
        let chat = Chat::with_ask(d.path(), Box::new(|_, _| Err(AiError::cli("claude: not logged in"))));
        assert_eq!(chat.send(&s, "Pip", "hi", &|| {}), None);
        assert_eq!(chat.state(&s).error.as_deref(), Some("claude: not logged in"));
        assert_eq!(roles(&chat, &s), [(Role::User, "hi".into())]); // no empty answer left behind

        let chat = Arc::new(Chat::with_ask(d.path(), Box::new(|a, _| {
            while !a.stop.load(Ordering::Relaxed) { std::thread::sleep(Duration::from_millis(5)) }
            Err(AiError::Provider("killed".into()))
        })));
        let c = chat.clone();
        let worker = std::thread::spawn(move || c.send(&settings("claude-cli"), "Pip", "long one", &|| {}));
        while !chat.state(&s).busy { std::thread::sleep(Duration::from_millis(5)) }
        chat.stop();
        assert_eq!(worker.join().unwrap(), None);
        assert_eq!(chat.state(&s).error, None);
        assert!(chat.set_key("claude-cli", "x").is_err());
    }

    #[test]
    fn the_cli_not_being_signed_in_offers_its_sign_in_other_failures_do_not() {
        let d = tempfile::tempdir().unwrap();
        let s = settings("claude-cli");
        let chat = Chat::with_ask(d.path(), Box::new(|_, _| Err(AiError::cli("Claude Code: Not logged in · Please run /login"))));
        chat.send(&s, "Pip", "hi", &|| {});
        assert!(chat.state(&s).sign_in);
        let api = Chat::with_ask(d.path(), Box::new(|_, _| Err(AiError::Provider("401: invalid key".into()))));
        let s = settings("deepseek");
        api.set_key("deepseek", "sk-1").unwrap();
        api.send(&s, "Pip", "hi", &|| {});
        assert!(!api.state(&s).sign_in);
        assert_eq!(api.state(&s).error.as_deref(), Some("401: invalid key"));
    }

    #[test]
    fn a_look_goes_with_the_next_message_and_clear_deletes_the_screenshots() {
        let d = tempfile::tempdir().unwrap();
        let chat = Chat::with_ask(d.path(), Box::new(|a, on| { on(if a.messages[0].look.is_some() { "seen" } else { "?" }); Ok(()) }));
        let s = settings("free");
        std::fs::write(chat.folder().join("look-12.png"), b"x").unwrap();
        std::fs::write(chat.folder().join("keep.png"), b"x").unwrap();
        chat.attach(Some(Look { title: "T".into(), process: "p".into(), image: "look-12.png".into(), text: String::new() }));
        assert_eq!(chat.send(&s, "", "look", &|| {}).as_deref(), Some("seen"));
        assert_eq!(chat.state(&s).look, None);
        chat.clear();
        assert!(chat.state(&s).messages.is_empty());
        assert!(!chat.folder().join("look-12.png").exists() && chat.folder().join("keep.png").exists());
        // a key provider without its key says so instead of asking
        let s = settings("openai");
        assert_eq!(chat.send(&s, "", "hi", &|| {}), None);
        assert_eq!(chat.state(&s).error.as_deref(), Some("OpenAI API needs a key (Settings)"));
        assert_eq!(chat.models(&s), Err(AiError::NeedsKey("OpenAI API")));
        assert_eq!(chat.complete(&settings("free"), "sys", "x", &AtomicBool::new(false)).as_deref(), Ok("?"));
    }
}
