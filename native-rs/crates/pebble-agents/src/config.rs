// Reading and writing other apps' config files, the same careful way for every agent (app/main/agents/config.ts):
// a file that is not valid JSON is never overwritten, a backup is made once (*.pebble-native-backup), writes are atomic.
// Native's backup, temp file and block markers have their own names, so they never meet Electron Pebble's.
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub type Obj = Map<String, Value>;

pub fn home() -> PathBuf { std::env::home_dir().unwrap_or_default() }

fn with_suffix(file: &Path, suffix: &str) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// The file's JSON object ({} when it does not exist); an error when it is not valid JSON (it is then left alone).
pub fn read_config(file: &Path) -> Result<Obj, String> {
    let text = match fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Obj::new()),
        Err(e) => return Err(format!("Cannot read {}: {e}", file.display())),
    };
    match serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')) {
        Ok(Value::Object(o)) => Ok(o),
        Ok(_) => Err(format!("Cannot read {}: not a JSON object", file.display())),
        Err(e) => Err(format!("Cannot read {}: {e}", file.display())),
    }
}

/// JSON in the file's own style (its indent, line ends and BOM; two spaces and LF for a new file), and no write at all
/// when nothing changed, so connect then disconnect gives back the file as it was.
pub fn write_config(file: &Path, value: &Obj) -> Result<(), String> {
    let old = fs::read_to_string(file).ok();
    if let Some(o) = &old && serde_json::from_str::<Value>(o.trim_start_matches('\u{feff}')).ok().as_ref().and_then(Value::as_object) == Some(value) { return Ok(()) }
    let old = old.unwrap_or_default();
    let eol = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let indent = old.lines().find_map(|l| { let w = &l[..l.len() - l.trim_start_matches([' ', '\t']).len()]; (!w.is_empty() && l.len() > w.len()).then_some(w) }).unwrap_or("  ");
    let mut buf = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes()));
    serde::Serialize::serialize(value, &mut ser).map_err(|e| e.to_string())?;
    let text = String::from_utf8(buf).map_err(|e| e.to_string())?.replace('\n', eol);
    backup(file);
    write_text(file, &format!("{}{text}{eol}", if old.starts_with('\u{feff}') { "\u{feff}" } else { "" }))
}

pub fn backup(file: &Path) {
    let b = with_suffix(file, ".pebble-native-backup");
    if file.exists() && !b.exists() { let _ = fs::copy(file, b); }
}

pub fn write_text(file: &Path, text: &str) -> Result<(), String> {
    let err = |e: std::io::Error| format!("Cannot write {}: {e}", file.display());
    if let Some(dir) = file.parent() { fs::create_dir_all(dir).map_err(err)?; }
    let tmp = with_suffix(file, ".pebble-native-tmp");
    fs::write(&tmp, text).map_err(err)?;
    pebble_core::store::replace(&tmp, file).map_err(err)
}

/// A command (name.exe / .cmd / no extension) is on the PATH.
pub fn on_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|dir| {
        !dir.as_os_str().is_empty() && [".exe", ".cmd", ""].iter().any(|ext| dir.join(format!("{name}{ext}")).is_file())
    }))
}

/// Forward slashes: works in Git Bash, cmd and PowerShell alike.
pub fn fwd(p: &Path) -> String { p.to_string_lossy().replace('\\', "/") }

// Native's lines in a text file you own (a shell profile, a YAML config), between two marker comments. They differ
// from Electron Pebble's ("# >>> pebble >>>"), so neither app finds the other's block. '#' starts a comment in all of them.
const START: &str = "# >>> pebble native >>>";
const END: &str = "# <<< pebble native <<<";

fn block_range(text: &str) -> Option<(usize, usize)> {
    let a = text.find(START)?;
    let b = text.find(END)?;
    (b > a).then_some((a, b + END.len()))
}

pub fn read_block(file: &Path) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    block_range(&text).map(|(a, b)| text[a..b].to_string())
}

/// Puts `body` between the markers (replacing an older block), or removes the block when body is None.
pub fn set_block(file: &Path, body: Option<&str>, note: &str) -> Result<(), String> {
    // only a missing file is empty: one we can't read as UTF-8 (a UTF-16 or ANSI profile) would be written over
    let mut text = match fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) if body.is_none() => return Ok(()), // nothing of ours can be in a file we can't read
        Err(e) => return Err(format!("Can't read {} ({e}); save it as UTF-8 and try again", file.display())),
    };
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    if let Some((a, b)) = block_range(&text) {
        let after = &text[b..];
        let after = after.strip_prefix("\r\n").or_else(|| after.strip_prefix('\n')).map_or(after.to_string(), |rest| format!("{eol}{rest}"));
        text = format!("{}{after}", text[..a].trim_end_matches(['\r', '\n']));
    }
    if let Some(body) = body {
        let mut lines = vec![format!("{START} {note}")];
        lines.extend(body.split('\n').map(str::to_string));
        lines.push(END.to_string());
        let block = lines.join(eol);
        let before = if text.trim().is_empty() { String::new() } else { format!("{}{eol}{eol}", text.trim_end_matches(['\r', '\n'])) };
        text = format!("{before}{block}{eol}");
    }
    if text.trim().is_empty() && !file.exists() { return Ok(()); }
    backup(file);
    write_text(file, &text)
}

/// Removes the hooks that match from Claude-shaped `hooks` ({event: [{hooks: [...]}]}), dropping empty groups/events.
pub fn strip_groups(config: &mut Obj, ours: impl Fn(&Value) -> bool) {
    let Some(Value::Object(hooks)) = config.get_mut("hooks") else { return };
    hooks.retain(|_, groups| {
        let Value::Array(list) = groups else { return true };
        list.retain_mut(|g| {
            let Value::Object(g) = g else { return true };
            match g.get_mut("hooks") {
                Some(Value::Array(h)) => { h.retain(|h| !ours(h)); !h.is_empty() }
                _ => false,
            }
        });
        !list.is_empty()
    });
    if hooks.is_empty() { config.remove("hooks"); }
}

/// Appends a group to `config.hooks[event]` (made when missing).
pub fn push_group(config: &mut Obj, event: &str, group: Value) {
    let hooks = config.entry("hooks").or_insert_with(|| Value::Object(Obj::new()));
    if !hooks.is_object() { *hooks = Value::Object(Obj::new()); }
    let list = hooks.as_object_mut().unwrap().entry(event).or_insert_with(|| Value::Array(vec![]));
    if !list.is_array() { *list = Value::Array(vec![]); }
    list.as_array_mut().unwrap().push(group);
}

/// The hooks of `config.hooks[event]` (each group's list, flattened).
pub fn hooks_of<'a>(config: &'a Obj, event: &str) -> impl Iterator<Item = &'a Value> {
    config.get("hooks").and_then(|h| h.get(event)).and_then(Value::as_array).into_iter().flatten()
        .filter_map(|g| g.get("hooks").and_then(Value::as_array)).flatten()
}

/// A hook's `command`, or "".
pub fn command_of(h: &Value) -> &str { h.get("command").and_then(Value::as_str).unwrap_or("") }

/// `PebbleNative.exe hook <kind> --hub <port> --key <token>`: `--hub/--key` (never Electron's `--port/--token`) and the
/// kind's own arguments after them, so none of Electron Pebble's "is ours" tests (e.g. "hook relay --agent gemini")
/// match Native's commands.
pub fn hook_cmd(exe: &Path, kind: &str, port: u16, token: &str, extra: &str) -> String {
    format!("\"{}\" hook {kind} --hub {port} --key {token}{extra}", fwd(exe))
}

/// `hook relay`: passes a hook's JSON to Native and prints what the agent expects back, even when Native is not
/// running: `{}`, or with reply=continue `{"continue":true}` (Cursor's beforeSubmitPrompt must answer that way).
pub fn relay(exe: &Path, agent: &str, port: u16, token: &str, reply_continue: bool) -> String {
    hook_cmd(exe, "relay", port, token, &format!(" --agent {agent}{}", if reply_continue { " --reply continue" } else { "" }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_config_keeps_its_own_style_and_an_unchanged_one_is_not_written() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("settings.json");
        let original = "\u{feff}{\r\n\t\"theme\": \"dark\",\r\n\t\"hooks\": {}\r\n}\r\n";
        fs::write(&file, original).unwrap();
        let v = read_config(&file).unwrap();
        let mut changed = v.clone();
        changed.insert("hooks".into(), serde_json::json!({ "Stop": [] }));
        write_config(&file, &changed).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "\u{feff}{\r\n\t\"theme\": \"dark\",\r\n\t\"hooks\": {\r\n\t\t\"Stop\": []\r\n\t}\r\n}\r\n");
        write_config(&file, &v).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), original);
        assert!(!with_suffix(&file, ".tmp").exists());
        fs::remove_file(with_suffix(&file, ".pebble-native-backup")).unwrap();
        write_config(&file, &v).unwrap(); // nothing to change: no write, so no backup either
        assert!(!with_suffix(&file, ".pebble-native-backup").exists());
    }

    use super::*;

    #[test]
    fn marked_blocks_replaced_in_place_removed_cleanly_crlf_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("profile.ps1");
        fs::write(&file, "Set-Alias ll ls\r\n").unwrap();
        set_block(&file, Some("one"), "n").unwrap();
        set_block(&file, Some("two"), "n").unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(text.matches(">>> pebble native >>>").count(), 1);
        assert!(read_block(&file).unwrap().contains("two"));
        assert!(text.contains("\r\ntwo\r\n"));
        set_block(&file, None, "n").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "Set-Alias ll ls\r\n");
    }

    #[test]
    fn a_file_that_is_not_utf8_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("profile.ps1");
        let utf16 = b"\xff\xfeS\0e\0t\0-\0A\0l\0i\0a\0s\0 \0l\0l\0 \0l\0s\0".to_vec();
        fs::write(&file, &utf16).unwrap();
        assert!(set_block(&file, Some("one"), "n").is_err());
        set_block(&file, None, "n").unwrap();
        assert_eq!(fs::read(&file).unwrap(), utf16);
    }

    #[test]
    fn electron_blocks_and_native_blocks_never_meet() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(".bashrc");
        let electron = "alias ll=ls\n\n# >>> pebble >>> (added by Pebble)\nelectron\n# <<< pebble <<<\n";
        fs::write(&file, electron).unwrap();
        assert_eq!(read_block(&file), None);
        set_block(&file, Some("native"), "n").unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.starts_with(electron));
        // Electron's markers are not inside Native's block
        let b = read_block(&file).unwrap();
        assert!(!b.contains("# >>> pebble >>>") && !b.contains("# <<< pebble <<<"));
        set_block(&file, None, "n").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), electron);
        assert!(dir.path().join(".bashrc.pebble-native-backup").exists());
    }

    #[test]
    fn missing_file_and_nothing_to_write_makes_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("none.yml");
        set_block(&file, None, "n").unwrap();
        assert!(!file.exists());
    }
}
