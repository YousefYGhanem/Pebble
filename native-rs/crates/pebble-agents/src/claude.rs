// Adds or removes Native in ~/.claude/settings.json (app/main/agents/claude.ts). Only Native's own entries are touched:
//  - an HTTP hook on every event (recognised by its X-Pebble-Native-Token header; Electron Pebble's carry X-Pebble-Token)
//  - `PebbleNative.exe hook window` (async, SessionStart + UserPromptSubmit) and `hook reply` (asyncRewake, Stop)
//  - the status line (one slot): usage for the ring. The command that was there runs inside Native's (base64) and is
//    put back on remove. When Electron Pebble's status line is there, Native goes INSIDE it (E(N(own))): Electron's
//    installed() only checks that its own command comes first, so it leaves that alone, and Native's installed() finds
//    itself inside Electron's wrapper. Wrapping Electron's instead (N(E(own))) would make Electron wrap again.
use crate::Install;
use crate::config::{Obj, command_of, fwd, hook_cmd, hooks_of, push_group, read_config, strip_groups, write_config};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use regex::Regex;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub fn settings_file() -> PathBuf { crate::config::home().join(".claude").join("settings.json") }
pub const EVENTS: [&str; 10] = ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PostToolUseFailure",
    "PermissionRequest", "Notification", "Stop", "StopFailure", "SessionEnd"];
const PERMISSION_WAIT_S: u64 = 300;
const REPLY_WAIT_S: u64 = 1800;
pub const HEADER: &str = "X-Pebble-Native-Token";
const MAX_DEPTH: usize = 3;

static URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^http://127\.0\.0\.1:\d+/hook$").unwrap());
static COMMANDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"PebbleNative(\.exe)?"? hook \w+ --hub \d+ --key "#).unwrap());
static NATIVE_STATUS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" hook status --hub \d+ --key ").unwrap());
// Electron Pebble's status line, as its isOurStatus tests it
static ELECTRON_STATUS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" hook status --port \d+ --token ").unwrap());
static THEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r" --then-b64 (\S+)").unwrap());

fn hook_url(port: u16) -> String { format!("http://127.0.0.1:{port}/hook") }

fn is_ours(h: &Value) -> bool {
    (h.get("url").and_then(Value::as_str).is_some_and(|u| URL.is_match(u))
        && h.get("headers").and_then(|x| x.get(HEADER)).is_some_and(|t| !t.is_null() && t != ""))
        || COMMANDS.is_match(command_of(h))
}

// Claude Code runs hooks and the status line in Git Bash: when Native's exe is gone they quietly do nothing.
fn guard(o: &Install) -> String { format!("[ -f \"{}\" ] || exit 0; ", fwd(&o.exe)) }
fn hook(o: &Install, kind: &str) -> String { guard(o) + &hook_cmd(&o.exe, kind, o.port, &o.token, "") }
fn status_command(o: &Install) -> String { hook(o, "status") }

fn is_native_status(cmd: &str) -> bool { NATIVE_STATUS.is_match(cmd) }
fn is_electron_status(cmd: &str) -> bool {
    (cmd.contains("X-Pebble-Token") && cmd.contains("/status")) || ELECTRON_STATUS.is_match(cmd)
}
/// The command kept inside a wrapper (--then-b64), if any.
fn inner(cmd: &str) -> Option<String> {
    let b64 = THEN.captures(cmd)?.get(1)?.as_str();
    B64.decode(b64).ok().and_then(|b| String::from_utf8(b).ok())
}
/// The wrapper with `inner` kept inside instead (none: nothing inside).
fn with_inner(cmd: &str, inner: Option<&str>) -> String {
    let bare = THEN.replace(cmd, "").into_owned();
    match inner { Some(i) => format!("{bare} --then-b64 {}", B64.encode(i)), None => bare }
}

/// The status line without Native's command, wherever it is (on top, or inside Electron's wrappers): Some(what is
/// left, None = nothing), or None when Native's is not there.
fn without_native(cmd: &str, depth: usize) -> Option<Option<String>> {
    if is_native_status(cmd) { return Some(inner(cmd)); }
    if depth < MAX_DEPTH && is_electron_status(cmd) {
        let left = without_native(&inner(cmd)?, depth + 1)?;
        return Some(Some(with_inner(cmd, left.as_deref())));
    }
    None
}

/// Native's status command, on top or inside Electron's wrappers.
fn find_native(cmd: &str, depth: usize) -> Option<String> {
    if is_native_status(cmd) { return Some(cmd.to_string()); }
    if depth < MAX_DEPTH && is_electron_status(cmd) { return find_native(&inner(cmd)?, depth + 1); }
    None
}

fn status_of(s: &Obj) -> Option<&str> { s.get("statusLine").and_then(|x| x.get("command")).and_then(Value::as_str) }

fn set_status(s: &mut Obj, cmd: Option<String>) {
    match cmd {
        None => { s.remove("statusLine"); }
        Some(cmd) => {
            let line = s.entry("statusLine").or_insert_with(|| json!({ "type": "command" }));
            if !line.is_object() { *line = json!({ "type": "command" }); }
            let line = line.as_object_mut().unwrap();
            line.entry("type").or_insert_with(|| json!("command"));
            line.insert("command".into(), Value::String(cmd));
        }
    }
}

fn strip(s: &mut Obj) {
    strip_groups(s, is_ours);
    if let Some(cmd) = status_of(s).map(str::to_string)
        && let Some(left) = without_native(&cmd, 0)
    {
        set_status(s, left);
    }
}

pub fn install(o: &Install, file: &Path) -> Result<(), String> {
    let mut s = read_config(file)?;
    strip(&mut s);
    let url = hook_url(o.port);
    for event in EVENTS {
        let timeout = if event == "PermissionRequest" { PERMISSION_WAIT_S + 5 } else { 2 };
        push_group(&mut s, event, json!({ "hooks": [{ "type": "http", "url": url, "timeout": timeout, "headers": { HEADER: o.token } }] }));
    }
    push_group(&mut s, "SessionStart", json!({ "hooks": [{ "type": "command", "command": hook(o, "window"), "async": true, "timeout": 10 }] }));
    push_group(&mut s, "UserPromptSubmit", json!({ "hooks": [{ "type": "command", "command": hook(o, "window"), "async": true, "timeout": 10 }] }));
    push_group(&mut s, "Stop", json!({ "hooks": [{ "type": "command", "command": hook(o, "reply"), "asyncRewake": true, "timeout": REPLY_WAIT_S + 10 }] }));
    let wrap = |own: Option<&str>| match own {
        Some(own) => format!("{} --then-b64 {}", status_command(o), B64.encode(own)),
        None => status_command(o),
    };
    let next = match status_of(&s) {
        // inside Electron Pebble's wrapper, around what it keeps
        Some(cur) if is_electron_status(cur) => with_inner(cur, Some(&wrap(inner(cur).as_deref()))),
        own => wrap(own),
    };
    set_status(&mut s, Some(next));
    write_config(file, &s)
}

pub fn remove(file: &Path) -> Result<(), String> {
    if !file.exists() { return Ok(()); }
    let mut s = read_config(file)?;
    strip(&mut s);
    write_config(file, &s)
}

/// True when everything is installed exactly as install(o) would write it now (port, token and exe path).
pub fn installed(o: &Install, file: &Path) -> bool {
    let Ok(s) = read_config(file) else { return false };
    let url = hook_url(o.port);
    let has = |event: &str, test: &dyn Fn(&Value) -> bool| hooks_of(&s, event).any(test);
    EVENTS.iter().all(|e| has(e, &|h| is_ours(h) && h.get("url").and_then(Value::as_str) == Some(&url)
        && h.get("headers").and_then(|x| x.get(HEADER)).and_then(Value::as_str) == Some(&o.token)))
        && has("Stop", &|h| command_of(h) == hook(o, "reply"))
        && has("UserPromptSubmit", &|h| command_of(h) == hook(o, "window"))
        && status_of(&s).and_then(|c| find_native(c, 0)).is_some_and(|c| c.starts_with(&status_command(o)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const TOKEN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    fn opts() -> Install { Install { port: 47911, token: TOKEN.into(), exe: PathBuf::from(r"C:\Pebble Native\PebbleNative.exe") } }
    fn read(f: &Path) -> Value { serde_json::from_str(&fs::read_to_string(f).unwrap()).unwrap() }
    fn tmp() -> (tempfile::TempDir, PathBuf) { let d = tempfile::tempdir().unwrap(); let f = d.path().join("settings.json"); (d, f) }

    // Electron Pebble's claude.ts, as it is: its "is ours" tests and what install/remove do to the status line
    mod electron {
        use super::*;
        pub const TOKEN: &str = "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee";
        static COMMANDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"pebble-(reply|window)\.ps1|pebble-native(\.exe)?"? hook "#).unwrap());
        pub fn is_ours(h: &Value) -> bool {
            (h.get("url").and_then(Value::as_str).is_some_and(|u| URL.is_match(u)) && h.get("headers").and_then(|x| x.get("X-Pebble-Token")).is_some())
                || COMMANDS.is_match(command_of(h))
        }
        pub fn is_our_status(cmd: &str) -> bool { is_electron_status(cmd) }
        const EXE: &str = "C:/Users/me/AppData/Local/Programs/pebble/resources/native/pebble-native.exe";
        pub fn status_command() -> String { format!("[ -f \"{EXE}\" ] || exit 0; \"{EXE}\" hook status --port 47901 --token {TOKEN}") }
        pub fn hook(kind: &str) -> String { format!("[ -f \"{EXE}\" ] || exit 0; \"{EXE}\" hook {kind} --port 47901 --token {TOKEN}") }
        fn strip(s: &mut Obj) {
            strip_groups(s, is_ours);
            if let Some(cmd) = status_of(s).map(str::to_string) && is_our_status(&cmd) { set_status(s, inner(&cmd)); }
        }
        pub fn install(file: &Path) {
            let mut s = read_config(file).unwrap();
            strip(&mut s);
            for e in EVENTS {
                push_group(&mut s, e, json!({ "hooks": [{ "type": "http", "url": "http://127.0.0.1:47901/hook", "timeout": 2, "headers": { "X-Pebble-Token": TOKEN } }] }));
            }
            push_group(&mut s, "Stop", json!({ "hooks": [{ "type": "command", "command": hook("reply"), "asyncRewake": true }] }));
            push_group(&mut s, "UserPromptSubmit", json!({ "hooks": [{ "type": "command", "command": hook("window"), "async": true }] }));
            let own = status_of(&s).map(str::to_string);
            set_status(&mut s, Some(match own { Some(o) => format!("{} --then-b64 {}", status_command(), B64.encode(o)), None => status_command() }));
            write_config(file, &s).unwrap();
        }
        pub fn remove(file: &Path) { let mut s = read_config(file).unwrap(); strip(&mut s); write_config(file, &s).unwrap(); }
        pub fn installed(file: &Path) -> bool {
            let s = read_config(file).unwrap();
            EVENTS.iter().all(|e| hooks_of(&s, e).any(|h| is_ours(h) && h["headers"]["X-Pebble-Token"] == TOKEN))
                && hooks_of(&s, "Stop").any(|h| command_of(h) == hook("reply"))
                && status_of(&s).unwrap_or("").starts_with(&status_command())
        }
    }

    #[test]
    fn install_and_remove_keep_your_own_settings_hooks_and_status_line_exactly() {
        let (_d, file) = tmp();
        let mine = json!({
            "model": "opus",
            "statusLine": { "type": "command", "command": "~/.claude/my-status.sh", "padding": 0 },
            "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "say done" }] }], "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": "lint" }] }] }
        });
        fs::write(&file, serde_json::to_string(&mine).unwrap()).unwrap();

        install(&opts(), &file).unwrap();
        assert!(installed(&opts(), &file));
        assert!(!installed(&Install { token: "b".repeat(48), ..opts() }, &file));
        assert!(!installed(&Install { exe: PathBuf::from("D:/elsewhere.exe"), ..opts() }, &file)); // moved: install again
        let after = read(&file);
        for e in EVENTS { assert!(after["hooks"].get(e).is_some(), "{e}"); }
        assert_eq!(after["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"], 305);
        assert_eq!(after["hooks"]["PermissionRequest"][0]["hooks"][0]["headers"][HEADER], TOKEN);
        let exe = "C:/Pebble Native/PebbleNative.exe";
        assert_eq!(after["statusLine"]["command"], format!("[ -f \"{exe}\" ] || exit 0; \"{exe}\" hook status --hub 47911 --key {TOKEN} --then-b64 {}", B64.encode("~/.claude/my-status.sh")));
        let reply = after["hooks"]["Stop"].as_array().unwrap().iter().flat_map(|g| g["hooks"].as_array().unwrap()).find(|h| command_of(h).contains(" hook reply ")).unwrap();
        assert_eq!(reply["asyncRewake"], true);
        assert_eq!(reply["command"], format!("[ -f \"{exe}\" ] || exit 0; \"{exe}\" hook reply --hub 47911 --key {TOKEN}"));

        install(&opts(), &file).unwrap(); // twice: no duplicates, yours is not wrapped twice
        assert_eq!(read(&file)["hooks"]["Stop"].as_array().unwrap().len(), 3);
        assert_eq!(read(&file)["statusLine"], after["statusLine"]);

        remove(&file).unwrap();
        assert_eq!(read(&file), mine);
        // key order kept too
        assert_eq!(fs::read_to_string(&file).unwrap(), serde_json::to_string_pretty(&mine).unwrap() + "\n");
        assert!(file.with_file_name("settings.json.pebble-native-backup").exists());
    }

    #[test]
    fn without_a_status_line_of_your_own_native_adds_one_and_removes_it_again() {
        let (_d, file) = tmp();
        install(&opts(), &file).unwrap();
        assert_eq!(read(&file)["statusLine"]["command"], status_command(&opts()));
        remove(&file).unwrap();
        assert_eq!(read(&file), json!({}));
    }

    #[test]
    fn a_settings_file_that_is_not_valid_json_is_never_overwritten() {
        let (_d, file) = tmp();
        fs::write(&file, "{ broken").unwrap();
        assert!(install(&opts(), &file).unwrap_err().contains("Cannot read"));
        assert_eq!(fs::read_to_string(&file).unwrap(), "{ broken");
    }

    #[test]
    fn electron_pebbles_entries_and_natives_never_match_each_others_tests() {
        let (_d, file) = tmp();
        electron::install(&file);
        let only_electron = read(&file);
        install(&opts(), &file).unwrap();
        assert!(installed(&opts(), &file));
        assert!(electron::installed(&file), "Native's install left Electron's entries as they were");
        let s = read_config(&file).unwrap();
        for e in EVENTS {
            for h in hooks_of(&s, e) {
                assert!(!(is_ours(h) && electron::is_ours(h)), "claimed by both: {h}");
            }
        }
        // Electron's strip (its remove) leaves Native's
        electron::remove(&file);
        assert!(installed(&opts(), &file));
        electron::install(&file);
        // and Native's remove leaves exactly Electron's
        remove(&file).unwrap();
        assert!(electron::installed(&file));
        assert_eq!(read(&file), only_electron);
    }

    #[test]
    fn the_status_line_settles_and_yours_survives_every_order() {
        let own = "~/.claude/my-status.sh";
        let n = || status_command(&opts());
        let e = electron::status_command;
        let wrap = |w: String, x: &str| format!("{w} --then-b64 {}", B64.encode(x));
        let start = |own: Option<&str>| {
            let (d, file) = tmp();
            let s = match own { Some(c) => json!({ "statusLine": { "type": "command", "command": c } }), None => json!({}) };
            fs::write(&file, s.to_string()).unwrap();
            (d, file)
        };
        let status = |f: &Path| read(f)["statusLine"]["command"].as_str().map(str::to_string);
        for own in [Some(own), None] {
            let e_n_own = match own { Some(o) => wrap(e(), &wrap(n(), o)), None => wrap(e(), &n()) };
            // Electron first, then Native: Native goes inside Electron's
            let (_d, f) = start(own);
            electron::install(&f);
            install(&opts(), &f).unwrap();
            assert_eq!(status(&f).unwrap(), e_n_own);
            assert!(installed(&opts(), &f) && electron::installed(&f), "both settled");
            install(&opts(), &f).unwrap();
            electron::install(&f);
            assert_eq!(status(&f).unwrap(), e_n_own, "reinstalling changes nothing");
            // ...removed in either order
            let snapshot = fs::read_to_string(&f).unwrap();
            remove(&f).unwrap();
            assert_eq!(status(&f), Some(match own { Some(o) => wrap(e(), o), None => e() }));
            electron::remove(&f);
            assert_eq!(status(&f).as_deref(), own);
            fs::write(&f, &snapshot).unwrap();
            electron::remove(&f);
            assert_eq!(status(&f), Some(match own { Some(o) => wrap(n(), o), None => n() }));
            remove(&f).unwrap();
            assert_eq!(status(&f).as_deref(), own);

            // Native first, then Electron wraps Native's: Native finds itself inside and leaves it
            let (_d, f) = start(own);
            install(&opts(), &f).unwrap();
            electron::install(&f);
            assert_eq!(status(&f).unwrap(), e_n_own);
            assert!(installed(&opts(), &f) && electron::installed(&f));
            let snapshot = fs::read_to_string(&f).unwrap();
            remove(&f).unwrap();
            electron::remove(&f);
            assert_eq!(status(&f).as_deref(), own);
            fs::write(&f, &snapshot).unwrap();
            electron::remove(&f);
            remove(&f).unwrap();
            assert_eq!(status(&f).as_deref(), own);
        }
    }

    #[test]
    fn native_inside_a_nest_up_to_three_deep_is_found_and_taken_out() {
        let e = electron::status_command();
        let deep = format!("{e} --then-b64 {}", B64.encode(format!("{e} --then-b64 {}", B64.encode(format!("{} --then-b64 {}", status_command(&opts()), B64.encode("mine"))))));
        assert!(find_native(&deep, 0).is_some());
        let left = without_native(&deep, 0).unwrap().unwrap();
        assert_eq!(left, format!("{e} --then-b64 {}", B64.encode(format!("{e} --then-b64 {}", B64.encode("mine")))));
    }

    #[test]
    fn the_powershell_hooks_of_electrons_older_versions_are_not_natives() {
        let h = json!({ "type": "command", "command": "powershell.exe -NoProfile -File \"C:/x/Pebble/hooks/pebble-reply.ps1\"" });
        assert!(!is_ours(&h));
    }
}
