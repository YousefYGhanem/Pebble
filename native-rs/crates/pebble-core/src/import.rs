// Import from Pebble (native-only): a one-time copy of what Electron Pebble kept in %APPDATA%\Pebble into Native's data
// folder. The files have the same names and shapes (settings.json, notes.json, todos.json, history.json, themes/*.json,
// outfits/*.svg), so this copies what Native accepts and never overwrites a file that already has your content.
use crate::settings::{self, defaults_json};
use crate::store::write_json_atomic;
use crate::theme::Theme;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

const MARKER: &str = "imported-from-pebble.json";
const MAX_OUTFIT: u64 = 200 * 1024; // Electron skips bigger outfits too

/// What was copied (counts per kind) and what was left alone, each with the reason.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct Imported {
    pub settings: usize,
    pub notes: usize,
    pub todos: usize,
    pub themes: usize,
    pub outfits: usize,
    pub history: usize,
    pub skipped: Vec<String>,
}

/// Electron Pebble's data folder: %APPDATA%\Pebble, or %USERPROFILE%\.pebble for the Microsoft Store version (its
/// %APPDATA% is the package's own); the one that holds a settings.json. Native's Store version looks at GitHub's Native first.
pub fn pebble_dir() -> PathBuf {
    let github = crate::store::github_dir();
    if crate::store::is_store() && github.join("settings.json").exists() { return github }
    let roaming = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Pebble");
    let store = std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join(".pebble"));
    match store { Some(s) if !roaming.join("settings.json").exists() && s.join("settings.json").exists() => s, _ => roaming }
}

/// Whether the import has run (once is enough; it is offered, never repeated).
pub fn imported(to: &Path) -> bool { to.join(MARKER).exists() }

fn read(file: &Path) -> Option<Value> { serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok() }

/// Keeps what Native's schema accepts: whole keys, or inside an object the single entries that pass.
fn valid_settings(theirs: &Value) -> Map<String, Value> {
    let (defaults, mut out) = (defaults_json(), Map::new());
    let ok = |k: &str, v: &Value| settings::parse(&json!({ k: v })).is_ok();
    let mut theirs = theirs.clone();
    // starting with Windows stays Native's own choice: both apps at logon would fight for the top of the screen
    if let Some(g) = theirs.get_mut("general").and_then(Value::as_object_mut) { g.remove("startWithWindows"); }
    for (k, v) in theirs.as_object().into_iter().flatten() {
        if !defaults.get(k).is_some() || k == "server" { continue } // Native has its own port
        if ok(k, v) { out.insert(k.clone(), v.clone()); continue }
        let Some(inner) = v.as_object() else { continue };
        let good: Map<String, Value> = inner.iter().filter(|(ik, iv)| ok(k, &json!({ ik.as_str(): iv }))).map(|(a, b)| (a.clone(), b.clone())).collect();
        if !good.is_empty() { out.insert(k.clone(), Value::Object(good)); }
    }
    out
}

/// A list file: copied when Native has none yet (or an empty one); entries that don't have `fields` are dropped.
fn list(from: &Path, to: &Path, name: &str, fields: &[&str], max: usize, r: &mut Imported) -> usize {
    let Some(Value::Array(theirs)) = read(&from.join(name)) else { return 0 };
    if matches!(read(&to.join(name)), Some(Value::Array(a)) if !a.is_empty()) {
        r.skipped.push(format!("{name}: already has entries here"));
        return 0;
    }
    let keep: Vec<Value> = theirs.into_iter().filter(|e| fields.iter().all(|f| e.get(f).is_some())).take(max).collect();
    if keep.is_empty() { return 0 }
    match write_json_atomic(&to.join(name), &Value::Array(keep.clone())) {
        Ok(()) => keep.len(),
        Err(e) => { r.skipped.push(format!("{name}: {e}")); 0 }
    }
}

/// Copies Electron Pebble's data from `from` into `to` and records that it ran. Fails only when there is nothing to
/// import from; a file that can't be copied is listed in `skipped`.
pub fn import(from: &Path, to: &Path) -> Result<Imported, String> {
    if !from.is_dir() { return Err(format!("{} not found: Pebble isn't installed here", from.display())) }
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let mut r = Imported::default();

    if let Some(theirs) = read(&from.join("settings.json")) {
        let mine = read(&to.join("settings.json"));
        // a fresh Native has none, or only what it starts with and the welcome tour leaves
        let fresh = mine.as_ref().is_none_or(|m| m.as_object().is_some_and(|o| o.iter().all(|(k, v)| match k.as_str() {
            "theme" => v == "default",
            "general" => v.as_object().is_some_and(|g| g.keys().all(|k| matches!(k.as_str(), "language" | "welcomed" | "tipsSeen" | "startWithWindows"))),
            _ => false,
        })));
        if !fresh { r.skipped.push("settings.json: already changed here".into()) } else {
            let mut keep = valid_settings(&theirs);
            let dropped = theirs.as_object().map_or(0, |o| o.len()).saturating_sub(keep.len());
            // what the tour saved here stays where theirs says nothing
            if let Some(g) = mine.as_ref().and_then(|m| m["general"].as_object()) && let Some(o) = keep.entry("general").or_insert_with(|| json!({})).as_object_mut() {
                for (k, v) in g { o.entry(k).or_insert(v.clone()); }
            }
            if dropped > 0 { r.skipped.push(format!("settings.json: {dropped} setting(s) Native doesn't use")); }
            r.settings = keep.len();
            if !keep.is_empty() && let Err(e) = write_json_atomic(&to.join("settings.json"), &Value::Object(keep)) { r.skipped.push(format!("settings.json: {e}")); r.settings = 0; }
        }
    }

    r.notes = list(from, to, "notes.json", &["id", "text", "at"], 50, &mut r);
    r.todos = list(from, to, "todos.json", &["id", "text", "at"], 100, &mut r);
    r.history = list(from, to, "history.json", &["at", "agent", "project", "prompt", "result", "files", "seconds"], 40, &mut r);

    copy_files(&from.join("themes"), &to.join("themes"), "json", &mut r.themes, &mut r.skipped, |p, _| {
        std::fs::read_to_string(p).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<Theme>(&s).map(drop).map_err(|e| e.to_string()))
    });
    copy_files(&from.join("outfits"), &to.join("outfits"), "svg", &mut r.outfits, &mut r.skipped, |p, _| {
        if std::fs::metadata(p).map_or(0, |m| m.len()) > MAX_OUTFIT { Err("over 200 KB".into()) } else { Ok(()) }
    });

    write_json_atomic(&to.join(MARKER), &json!({ "from": from.display().to_string(), "result": r })).map_err(|e| e.to_string())?;
    Ok(r)
}

/// Copies the files with extension `ext` that `check` accepts and that don't exist here yet.
fn copy_files(src: &Path, dst: &Path, ext: &str, n: &mut usize, skipped: &mut Vec<String>, check: impl Fn(&Path, &str) -> Result<(), String>) {
    for e in std::fs::read_dir(src).into_iter().flatten().flatten() {
        let p = e.path();
        let Some(name) = p.file_name().and_then(|n| n.to_str()).map(str::to_string) else { continue };
        if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case(ext)) { continue }
        let target = dst.join(&name);
        // Native writes themes/custom.json itself (a copy of Default): that one has nothing of yours in it
        let untouched = name == "custom.json" && std::fs::read_to_string(&target).ok().and_then(|s| serde_json::from_str::<Theme>(&s).ok()).is_some_and(|t| t.name == "Custom" && Some(t) == crate::theme::built_in("default").map(|d| Theme { name: "Custom".into(), ..d }));
        if target.exists() && !untouched { skipped.push(format!("{name}: already here")); continue }
        if let Err(why) = check(&p, &name) { skipped.push(format!("{name}: {why}")); continue }
        match std::fs::create_dir_all(dst).and_then(|()| std::fs::copy(&p, &target)) {
            Ok(_) => *n += 1,
            Err(e) => skipped.push(format!("{name}: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(p: &Path, s: &str) { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, s).unwrap(); }

    #[test]
    fn copies_what_native_accepts_and_keeps_what_is_there() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (from, to) = (a.path(), b.path());
        put(&to.join("settings.json"), r#"{"theme":"default","general":{"language":"ar","welcomed":true,"startWithWindows":false}}"#);
        put(&from.join("settings.json"), r#"{"theme":"mist","server":{"port":1},"bogus":1,"general":{"icon":"cream","language":"zz-nope","startWithWindows":true},"island":{"width":5}}"#);
        put(&from.join("notes.json"), r#"[{"id":"a","text":"hi","at":1},{"nope":1}]"#);
        put(&from.join("todos.json"), r#"[{"id":"t","text":"x","at":2,"done":false}]"#);
        put(&from.join("history.json"), r#"[{"at":1,"agent":"claude","project":"p","prompt":"q","result":"r","files":0,"seconds":3}]"#);
        let mut th: Value = serde_json::to_value(crate::theme::built_in("default").unwrap()).unwrap();
        th["name"] = json!("Mine");
        put(&from.join("themes/mine.json"), &th.to_string());
        put(&from.join("themes/broken.json"), "{");
        put(&from.join("outfits/hat.svg"), "<svg/>");
        put(&to.join("todos.json"), r#"[{"id":"keep","text":"mine","at":1}]"#);

        assert!(!imported(to));
        let r = import(from, to).unwrap();
        assert!(imported(to));
        assert_eq!((r.notes, r.todos, r.history, r.themes, r.outfits), (1, 0, 1, 1, 1));
        let s: Value = read(&to.join("settings.json")).unwrap();
        assert_eq!(s["theme"], "mist");
        assert_eq!(s["general"]["icon"], "cream");
        assert_eq!(s["general"]["welcomed"], true);
        assert_eq!(s["general"]["startWithWindows"], false); // yours here, not theirs
        assert!(s.get("server").is_none() && s.get("bogus").is_none() && s["island"].get("width").is_none());
        assert!(settings::parse(&s).is_ok());
        assert!(read(&to.join("todos.json")).unwrap().to_string().contains("keep"));
        assert!(r.skipped.iter().any(|m| m.starts_with("todos.json")) && r.skipped.iter().any(|m| m.starts_with("broken.json")));
        assert!(to.join("outfits/hat.svg").exists());
    }

    #[test]
    fn missing_folder_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        assert!(import(&d.path().join("none"), d.path()).is_err());
    }
}
