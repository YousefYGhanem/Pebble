// Gemini CLI reads hooks from ~/.gemini/settings.json (command hooks only, timeouts in milliseconds;
// app/main/agents/gemini.ts). Each event runs `PebbleNative.exe hook relay --hub P --key T --agent gemini`. Status only.
// Electron Pebble's test is "hook relay --agent gemini": Native puts --hub/--key first, so that never matches.
use crate::Install;
use crate::config::{Obj, command_of, hooks_of, on_path, push_group, read_config, relay, strip_groups, write_config};
use regex::Regex;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub fn settings_file() -> PathBuf { crate::config::home().join(".gemini").join("settings.json") }
pub const EVENTS: [&str; 7] = ["SessionStart", "BeforeAgent", "BeforeTool", "AfterTool", "AfterAgent", "Notification", "SessionEnd"];

static OURS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"hook relay --hub \d+ --key \S+ --agent gemini").unwrap());
fn is_ours(h: &Value) -> bool { OURS.is_match(command_of(h)) }
fn command(o: &Install) -> String { relay(&o.exe, "gemini", o.port, &o.token, false) }

pub fn available() -> bool { on_path("gemini") || settings_file().parent().is_some_and(Path::exists) }

pub fn install(o: &Install, file: &Path) -> Result<(), String> {
    let mut s = read_config(file)?;
    strip_groups(&mut s, is_ours);
    for e in EVENTS {
        push_group(&mut s, e, json!({ "hooks": [{ "name": "pebble-native", "type": "command", "command": command(o), "timeout": 5000 }] }));
    }
    write_config(file, &s)
}

pub fn remove(file: &Path) -> Result<(), String> {
    if !file.exists() { return Ok(()); }
    let mut s: Obj = read_config(file)?;
    strip_groups(&mut s, is_ours);
    write_config(file, &s)
}

pub fn installed(o: &Install, file: &Path) -> bool {
    let Ok(s) = read_config(file) else { return false };
    let cmd = command(o);
    EVENTS.iter().all(|e| hooks_of(&s, e).any(|h| command_of(h) == cmd))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn o() -> Install { Install { port: 47911, token: "a".repeat(48), exe: PathBuf::from(r"C:\Pebble\PebbleNative.exe") } }
    fn read(f: &Path) -> Value { serde_json::from_str(&fs::read_to_string(f).unwrap()).unwrap() }
    // Electron Pebble's gemini.ts
    fn electron_is_ours(h: &Value) -> bool { command_of(h).contains("hook relay --agent gemini") }
    const ELECTRON: &str = "\"C:/Pebble/pebble-native.exe\" hook relay --agent gemini --port 47901 --token eeee";

    #[test]
    fn installs_keeping_your_own_config_exactly() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("settings.json");
        let mine = json!({ "theme": "Dracula", "hooks": { "BeforeTool": [{ "matcher": "write_file", "hooks": [{ "name": "lint", "type": "command", "command": "lint.sh" }] }] } });
        fs::write(&file, mine.to_string()).unwrap();
        install(&o(), &file).unwrap();
        assert!(installed(&o(), &file));
        let hook = &read(&file)["hooks"]["AfterAgent"][0]["hooks"][0];
        assert_eq!((hook["name"].as_str(), hook["timeout"].as_u64()), (Some("pebble-native"), Some(5000)));
        assert_eq!(hook["command"], format!("\"C:/Pebble/PebbleNative.exe\" hook relay --hub 47911 --key {} --agent gemini", o().token));
        remove(&file).unwrap();
        assert_eq!(read(&file), mine);
    }

    #[test]
    fn electron_pebbles_hooks_and_natives_leave_each_other_alone() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("settings.json");
        let mut c = Obj::new();
        for e in EVENTS { push_group(&mut c, e, json!({ "hooks": [{ "name": "pebble", "type": "command", "command": ELECTRON, "timeout": 5000 }] })); }
        write_config(&file, &c).unwrap();
        let only_electron = read(&file);
        install(&o(), &file).unwrap();
        let mut both = read_config(&file).unwrap();
        for e in EVENTS { for h in hooks_of(&both, e) { assert!(is_ours(h) != electron_is_ours(h), "{h}"); } }
        strip_groups(&mut both, electron_is_ours);
        write_config(&file, &both).unwrap();
        assert!(installed(&o(), &file));
        fs::write(&file, only_electron.to_string()).unwrap();
        install(&o(), &file).unwrap();
        remove(&file).unwrap();
        assert_eq!(read(&file), only_electron);
    }
}
