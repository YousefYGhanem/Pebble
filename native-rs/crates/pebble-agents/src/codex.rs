// Codex reads hooks from ~/.codex/hooks.json (Claude Code's shape, command hooks only; app/main/agents/codex.ts). Each
// event runs curl.exe (part of Windows 10/11) in the background, which passes it to Native tagged agent=codex. Status
// only. Native's carry the header X-Pebble-Native-Token; Electron Pebble's test (X-Pebble-Token + agent=codex) does not
// match it, and Native's does not match Electron's.
use crate::config::{Obj, command_of, hooks_of, on_path, push_group, read_config, strip_groups, write_config};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn home() -> PathBuf { std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| crate::config::home().join(".codex")) }
pub fn hooks_file() -> PathBuf { home().join("hooks.json") }
pub const EVENTS: [&str; 7] = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PermissionRequest", "Stop", "SessionEnd"];

fn command(port: u16, token: &str) -> String {
    format!("curl.exe -s -m 3 -H \"X-Pebble-Native-Token: {token}\" -H \"Content-Type: application/json\" --data-binary @- \"http://127.0.0.1:{port}/hook?agent=codex\"")
}
fn is_ours(h: &Value) -> bool { let c = command_of(h); c.contains("X-Pebble-Native-Token") && c.contains("agent=codex") }

/// Codex is on this PC: its command on the PATH, its folder in use, or the OpenAI app from the Microsoft Store.
pub fn available() -> bool {
    let names = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_lowercase()).collect::<Vec<_>>();
    let used = names(home()).iter().any(|n| !(n.starts_with("hooks.json") || n == "tmp"));
    let store = std::env::var_os("LOCALAPPDATA").is_some_and(|l| names(PathBuf::from(l).join("Packages")).iter().any(|n| n.starts_with("openai.")));
    on_path("codex") || used || store
}

fn strip(c: &mut Obj) { strip_groups(c, is_ours) }

pub fn install(port: u16, token: &str, file: &Path) -> Result<(), String> {
    let mut c = read_config(file)?;
    strip(&mut c);
    for e in EVENTS {
        push_group(&mut c, e, json!({ "hooks": [{ "type": "command", "command": command(port, token), "timeout": 5, "async": true, "statusMessage": "Pebble Native" }] }));
    }
    write_config(file, &c)
}

pub fn remove(file: &Path) -> Result<(), String> {
    if !file.exists() { return Ok(()); }
    let mut c = read_config(file)?;
    strip(&mut c);
    write_config(file, &c)
}

pub fn installed(port: u16, token: &str, file: &Path) -> bool {
    let Ok(c) = read_config(file) else { return false };
    let cmd = command(port, token);
    EVENTS.iter().all(|e| hooks_of(&c, e).any(|h| is_ours(h) && command_of(h) == cmd))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    const TOKEN: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
    fn read(f: &Path) -> Value { serde_json::from_str(&fs::read_to_string(f).unwrap()).unwrap() }
    // Electron Pebble's codex.ts: its command and its "is ours" test
    fn electron_command() -> String {
        format!("curl.exe -s -m 3 -H \"X-Pebble-Token: {TOKEN}\" -H \"Content-Type: application/json\" --data-binary @- \"http://127.0.0.1:47901/hook?agent=codex\"")
    }
    fn electron_is_ours(h: &Value) -> bool { let c = command_of(h); c.contains("X-Pebble-Token") && c.contains("agent=codex") }

    #[test]
    fn async_curl_hooks_on_every_event_your_own_hooks_survive() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("hooks.json");
        let mine = json!({ "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "notify-send done" }] }] } });
        fs::write(&file, mine.to_string()).unwrap();
        install(47911, TOKEN, &file).unwrap();
        assert!(installed(47911, TOKEN, &file));
        let hooks = &read(&file)["hooks"];
        for e in EVENTS { assert!(hooks.get(e).is_some()); }
        let h = &hooks["PreToolUse"][0]["hooks"][0];
        assert_eq!((h["type"].as_str(), h["async"].as_bool(), h["timeout"].as_u64()), (Some("command"), Some(true), Some(5)));
        assert!(command_of(h).contains("agent=codex"));
        remove(&file).unwrap();
        assert_eq!(read(&file), mine);
    }

    #[test]
    fn electron_pebbles_hooks_and_natives_leave_each_other_alone() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("hooks.json");
        let mut c = Obj::new();
        for e in EVENTS { push_group(&mut c, e, json!({ "hooks": [{ "type": "command", "command": electron_command(), "async": true }] })); }
        write_config(&file, &c).unwrap();
        let only_electron = read(&file);
        install(47911, TOKEN, &file).unwrap();
        let mut both = read_config(&file).unwrap();
        for e in EVENTS { for h in hooks_of(&both, e) { assert!(is_ours(h) != electron_is_ours(h), "{h}"); } }
        strip_groups(&mut both, electron_is_ours); // Electron's remove
        write_config(&file, &both).unwrap();
        assert!(installed(47911, TOKEN, &file));
        fs::write(&file, only_electron.to_string()).unwrap();
        install(47911, TOKEN, &file).unwrap();
        remove(&file).unwrap();
        assert_eq!(read(&file), only_electron);
    }
}
