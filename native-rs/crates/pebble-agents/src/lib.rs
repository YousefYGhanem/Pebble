// Connecting agents to Native's hub and reading what they don't send (app/main/agents/*).
// Every installer only touches Native's own entries (header X-Pebble-Native-Token, `PebbleNative.exe hook … --hub
// --key`, "pebble native" blocks, pebble-native.js) and leaves Electron Pebble's (X-Pebble-Token, pebble-native.exe
// --port --token, "pebble" blocks, pebble.js) and the user's alone. Like Electron, no MCP server is registered: the
// user adds one by hand if they want it.
use std::path::PathBuf;

pub mod aider;
pub mod claude;
pub mod codex;
pub mod config;
pub mod cursor;
pub mod dsh;
pub mod gemini;
pub mod opencode;
pub mod terminals;
pub mod usage;

/// What hooks need: the hub's port and token, and the path of PebbleNative.exe (the hook commands).
#[derive(Clone, Debug)]
pub struct Install { pub port: u16, pub token: String, pub exe: PathBuf }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id { Claude, Codex, Gemini, Cursor, Opencode, Aider, Dsh }

pub struct Adapter {
    pub id: Id,
    pub name: &'static str,
    /// on this PC (Claude Code always counts)
    pub available: fn() -> bool,
    pub installed: Box<dyn Fn() -> bool + Send + Sync>,
    pub install: Box<dyn Fn() -> Result<(), String> + Send + Sync>,
    pub remove: Box<dyn Fn() -> Result<(), String> + Send + Sync>,
}

/// Everything Native connects to, the same way (the tray lists them, start-up connects the ones found).
/// DeepSeek Harness has nothing to install: the app follows its logs with `dsh::follow` and drives this entry itself.
pub fn adapters(c: &Install) -> Vec<Adapter> {
    let (a, b, d, e, f, g, h, i, j, k) = (c.clone(), c.clone(), c.clone(), c.clone(), c.clone(), c.clone(), c.clone(), c.clone(), c.clone(), c.clone());
    vec![
        Adapter { id: Id::Claude, name: "Claude Code", available: || true,
            installed: Box::new(move || claude::installed(&a, &claude::settings_file())),
            install: Box::new(move || claude::install(&b, &claude::settings_file())),
            remove: Box::new(|| claude::remove(&claude::settings_file())) },
        Adapter { id: Id::Codex, name: "Codex", available: codex::available,
            installed: Box::new(move || codex::installed(d.port, &d.token, &codex::hooks_file())),
            install: Box::new(move || codex::install(e.port, &e.token, &codex::hooks_file())),
            remove: Box::new(|| codex::remove(&codex::hooks_file())) },
        Adapter { id: Id::Gemini, name: "Gemini CLI", available: gemini::available,
            installed: Box::new(move || gemini::installed(&f, &gemini::settings_file())),
            install: Box::new(move || gemini::install(&g, &gemini::settings_file())),
            remove: Box::new(|| gemini::remove(&gemini::settings_file())) },
        Adapter { id: Id::Cursor, name: "Cursor", available: cursor::available,
            installed: Box::new(move || cursor::installed(&h, &cursor::hooks_file())),
            install: Box::new(move || cursor::install(&i, &cursor::hooks_file())),
            remove: Box::new(|| cursor::remove(&cursor::hooks_file())) },
        Adapter { id: Id::Opencode, name: "OpenCode", available: opencode::available,
            installed: Box::new({ let c = j.clone(); move || opencode::installed(c.port, &c.token, &opencode::plugin_file()) }),
            install: Box::new(move || opencode::install(j.port, &j.token, &opencode::plugin_file())),
            remove: Box::new(|| opencode::remove(&opencode::plugin_file())) },
        // Ok even when left alone on purpose (another notifications-command): installed() then stays false
        Adapter { id: Id::Aider, name: "Aider", available: aider::available,
            installed: Box::new({ let exe = k.exe.clone(); move || aider::installed(&exe, &aider::conf_file()) }),
            install: Box::new(move || aider::install(&k.exe, &aider::conf_file()).map(|_| ())),
            remove: Box::new(|| aider::remove(&aider::conf_file())) },
        Adapter { id: Id::Dsh, name: "DeepSeek Harness", available: dsh::available,
            installed: Box::new(|| false), install: Box::new(|| Ok(())), remove: Box::new(|| Ok(())) },
    ]
}

/// Uninstalling: Native's entries out of every agent's config (what `PebbleNative.exe --uninstall-hooks` runs). Each
/// remove only touches Native's own entries and does nothing where there is no file. Returns the failures, named.
pub fn remove_all() -> Vec<String> {
    let none = Install { port: 0, token: String::new(), exe: PathBuf::new() };
    adapters(&none).into_iter().filter_map(|a| (a.remove)().err().map(|e| format!("{}: {e}", a.name))).collect()
}

/// The ids of background sessions in `claude agents --json` (each entry: sessionId, kind 'interactive' or another).
pub fn background_ids(json: &str) -> Vec<String> {
    let Ok(serde_json::Value::Array(list)) = serde_json::from_str(json) else { return vec![] };
    let ok = |id: &str| (8..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    list.iter().filter(|a| a["kind"].as_str().is_some_and(|k| k != "interactive"))
        .filter_map(|a| a["sessionId"].as_str().filter(|id| ok(id)).map(str::to_string)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_sessions_from_claude_agents_json() {
        let json = r#"[
            { "pid": 1, "kind": "interactive", "sessionId": "bd2c9421-bea8-45f6-b61e-c09f294b5216", "status": "busy" },
            { "pid": 2, "kind": "background", "sessionId": "0f6c2a51-1111-4c2e-9d55-7b8a1e2f3a4b", "status": "idle" },
            { "pid": 3, "kind": "background", "sessionId": "bad id; rm -rf", "status": "idle" }
        ]"#;
        assert_eq!(background_ids(json), ["0f6c2a51-1111-4c2e-9d55-7b8a1e2f3a4b"]);
        assert!(background_ids("not json").is_empty());
        assert!(background_ids("{}").is_empty());
    }

    #[test]
    fn every_agent_is_listed_once() {
        let a = adapters(&Install { port: 47911, token: "t".into(), exe: "C:/x/PebbleNative.exe".into() });
        assert_eq!(a.iter().map(|a| a.id).collect::<Vec<_>>(), [Id::Claude, Id::Codex, Id::Gemini, Id::Cursor, Id::Opencode, Id::Aider, Id::Dsh]);
    }
}
