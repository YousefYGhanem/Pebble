// Cursor reads ~/.cursor/hooks.json: {version: 1, hooks: {event: [{command}]}} (app/main/agents/cursor.ts). Native only
// uses hooks that observe; its permission hooks must answer and a missing answer blocks, so Cursor keeps asking in its
// own UI. beforeSubmitPrompt has to answer {"continue": true}: the relay always prints that.
// Electron Pebble's test is "hook relay --agent cursor": Native puts --hub/--key first, so that never matches.
use crate::Install;
use crate::config::{Obj, command_of, read_config, relay, write_config};
use regex::Regex;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub fn hooks_file() -> PathBuf { crate::config::home().join(".cursor").join("hooks.json") }
pub const EVENTS: [&str; 8] = ["sessionStart", "beforeSubmitPrompt", "afterShellExecution", "afterFileEdit", "afterMCPExecution", "afterAgentResponse", "stop", "sessionEnd"];

static OURS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"hook relay --hub \d+ --key \S+ --agent cursor").unwrap());
fn is_ours(h: &Value) -> bool { OURS.is_match(command_of(h)) }
fn command(o: &Install, event: &str) -> String { relay(&o.exe, "cursor", o.port, &o.token, event == "beforeSubmitPrompt") }

fn strip_with(c: &mut Obj, ours: impl Fn(&Value) -> bool) {
    let Some(Value::Object(hooks)) = c.get_mut("hooks") else { return };
    hooks.retain(|_, list| match list {
        Value::Array(l) => { l.retain(|h| !ours(h)); !l.is_empty() }
        _ => true,
    });
    if hooks.is_empty() { c.remove("hooks"); }
}

pub fn available() -> bool {
    hooks_file().parent().is_some_and(Path::exists)
        || std::env::var_os("LOCALAPPDATA").is_some_and(|l| PathBuf::from(l).join("Programs").join("cursor").exists())
}

pub fn install(o: &Install, file: &Path) -> Result<(), String> {
    let mut c = read_config(file)?;
    strip_with(&mut c, is_ours);
    c.entry("version").or_insert(json!(1));
    let hooks = c.entry("hooks").or_insert_with(|| json!({}));
    if !hooks.is_object() { *hooks = json!({}); }
    let hooks = hooks.as_object_mut().unwrap();
    for e in EVENTS {
        let list = hooks.entry(e).or_insert_with(|| json!([]));
        if !list.is_array() { *list = json!([]); }
        list.as_array_mut().unwrap().push(json!({ "command": command(o, e) }));
    }
    write_config(file, &c)
}

pub fn remove(file: &Path) -> Result<(), String> {
    if !file.exists() { return Ok(()); }
    let mut c = read_config(file)?;
    strip_with(&mut c, is_ours);
    write_config(file, &c)
}

pub fn installed(o: &Install, file: &Path) -> bool {
    let Ok(c) = read_config(file) else { return false };
    EVENTS.iter().all(|e| c.get("hooks").and_then(|h| h.get(e)).and_then(Value::as_array).is_some_and(|l| l.iter().any(|h| command_of(h) == command(o, e))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    fn o() -> Install { Install { port: 47911, token: "a".repeat(48), exe: PathBuf::from(r"C:\Pebble\PebbleNative.exe") } }
    fn read(f: &Path) -> Value { serde_json::from_str(&fs::read_to_string(f).unwrap()).unwrap() }
    // Electron Pebble's cursor.ts
    fn electron_is_ours(h: &Value) -> bool { command_of(h).contains("hook relay --agent cursor") }

    #[test]
    fn before_submit_prompt_answers_continue_your_hooks_stay() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("hooks.json");
        let mine = json!({ "version": 1, "hooks": { "afterFileEdit": [{ "command": "./format.sh" }] } });
        fs::write(&file, mine.to_string()).unwrap();
        install(&o(), &file).unwrap();
        assert!(installed(&o(), &file));
        let c = read(&file);
        assert!(command_of(&c["hooks"]["beforeSubmitPrompt"][0]).contains("--reply continue"));
        assert_eq!(c["hooks"]["afterFileEdit"].as_array().unwrap().len(), 2);
        assert!(c["hooks"].get("beforeShellExecution").is_none()); // never a permission hook
        remove(&file).unwrap();
        assert_eq!(read(&file), mine);
    }

    #[test]
    fn electron_pebbles_hooks_and_natives_leave_each_other_alone() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("hooks.json");
        let mut hooks = Obj::new();
        for e in EVENTS {
            let reply = if e == "beforeSubmitPrompt" { " --reply continue" } else { "" };
            hooks.insert(e.into(), json!([{ "command": format!("\"C:/Pebble/pebble-native.exe\" hook relay --agent cursor --port 47901 --token eeee{reply}") }]));
        }
        let electron = json!({ "version": 1, "hooks": hooks });
        fs::write(&file, electron.to_string()).unwrap();
        install(&o(), &file).unwrap();
        let mut both = read_config(&file).unwrap();
        for e in EVENTS { for h in both["hooks"][e].as_array().unwrap() { assert!(is_ours(h) != electron_is_ours(h), "{h}"); } }
        strip_with(&mut both, electron_is_ours);
        write_config(&file, &both).unwrap();
        assert!(installed(&o(), &file));
        fs::write(&file, electron.to_string()).unwrap();
        install(&o(), &file).unwrap();
        remove(&file).unwrap();
        assert_eq!(read(&file), electron);
    }
}
