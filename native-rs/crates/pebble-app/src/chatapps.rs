// Chat apps (pebble-chatapps) inside the app: claude.ai, ChatGPT, Gemini and DeepSeek chats from the browser extension,
// and the Claude and ChatGPT desktop apps (beta), shown as sessions; a reply from the island goes back to them.
use crate::agents::{Msg, post};
use crate::App;
use pebble_chatapps::{Bridge, Event, Sent};
use pebble_core::{info, t, warn};
use std::path::{Path, PathBuf};

/// Not Electron's 47901, so both can run (the extension's popup takes the port).
pub const PORT: u16 = 47931;

/// The pairing key, made once (`extension-key` in the data folder, as Electron keeps it).
fn key(dir: &Path) -> String {
    let file = dir.join("extension-key");
    match std::fs::read_to_string(&file) {
        Ok(k) if pebble_chatapps::valid_key(k.trim()) => k.trim().to_string(),
        _ => {
            let k = pebble_chatapps::new_key();
            if let Err(e) = std::fs::write(&file, &k) { warn!("chat apps", "extension-key: {e}"); }
            k
        }
    }
}

pub fn start(dir: &Path, desktop: &[String]) -> Bridge {
    let bridge = Bridge::new(key(dir), |e| post(Msg::ChatApps(e)));
    match bridge.listen(PORT) {
        Ok(p) => info!("chat apps", "the browser extension can reach port {p}"),
        Err(e) => warn!("chat apps", "port {PORT}: {e}"),
    }
    bridge.follow_desktop(desktop);
    bridge
}

/// The extension's folder: next to the installed exe, else the source tree's.
pub fn extension_folder() -> PathBuf {
    if pebble_core::store::is_store() { return crate::msstore::extension() }
    let exe = std::env::current_exe().unwrap_or_default();
    let installed = exe.parent().map(|d| d.join("extension")).filter(|d| d.is_dir());
    installed.unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/chat"))
}

impl App {
    pub(crate) fn chat_msg(&mut self, e: Event) {
        match e {
            Event::Change => {}
            Event::Finished(s) => self.toast(&t("m.isDone", &[("agent", &crate::agents::agent_name(&s)), ("project", &s.project)]), s.message.as_deref().unwrap_or(""), Some(&s.id), Some("done")),
            Event::Question(id) => self.toast(&t("m.needsYou", &[("agent", "Chat"), ("project", "")]), "", Some(&id), Some("asks")),
            Event::Problem { title, body } => self.toast(&title, &body, None, None),
        }
        self.push_state();
        self.changed();
    }

    /// A reply from the island to a chat (an id of a tab or a desktop app).
    pub(crate) fn chat_reply(&mut self, id: &str, text: &str) {
        match self.chat.reply(id, text) {
            Ok(Sent::Paste { text, project }) => {
                crate::clipboard::set(&text);
                self.toast(&t("m.replyCopied", &[]), &t("m.replyCopiedBody", &[("project", &project)]), None, None);
            }
            Ok(_) => {}
            Err(e) => warn!("chat apps", "reply not sent: {e}"),
        }
    }

    /// Seconds since the browser extension last reported (Diagnostics).
    pub(crate) fn chat_heard(&self) -> Option<u64> {
        self.chat.last_heard().map(|at| ((pebble_core::time::now_ms() - at).max(0) / 1000) as u64)
    }

    pub(crate) fn chat_key(&self) -> String { key(&pebble_core::store::data_dir()) }
}
