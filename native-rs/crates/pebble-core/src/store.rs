// settings.json and the themes folder in Pebble Native's data folder (app/main/store.ts). A save in any editor applies
// at once (`watch`); a broken edit is logged and ignored, so a typo never breaks the island.
use crate::settings::{self, Settings};
use crate::theme::{self, Theme};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub struct Store {
    pub file: PathBuf,
    pub themes_dir: PathBuf,
    pub settings: Settings,
    pub theme: Theme,
    /// Windows is in dark mode (theme "auto": Default when dark, Mist when light)
    pub prefers_dark: bool,
    /// the file's contents the last time it parsed and passed: update() builds on these when a hand edit broke the file
    last_user: Value,
}

pub fn write_json_atomic(file: &Path, value: &Value) -> std::io::Result<()> {
    if let Some(dir) = file.parent() { std::fs::create_dir_all(dir)?; }
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(value).expect("JSON values serialize"))?;
    replace(&tmp, file)
}

/// Puts `tmp` in place of `file`. Windows refuses while an antivirus or indexer has it open for a moment (access denied,
/// sharing violation): tried again for 150 ms.
pub fn replace(tmp: &Path, file: &Path) -> std::io::Result<()> {
    let mut ms = 10;
    loop {
        match std::fs::rename(tmp, file) {
            Err(e) if ms <= 80 && matches!(e.raw_os_error(), Some(5 | 32)) => std::thread::sleep(std::time::Duration::from_millis(ms)),
            done => return done,
        }
        ms *= 2;
    }
}

/// %APPDATA%\Pebble Native (Electron Pebble's is %APPDATA%\Pebble).
pub fn github_dir() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("Pebble Native")
}
/// %USERPROFILE%\.pebble-native: the Microsoft Store version's. A package's %APPDATA% is private, so the hooks and
/// scripts other programs run could not read it.
pub fn store_dir() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join(".pebble-native")
}
pub fn data_dir() -> PathBuf { if is_store() { store_dir() } else { github_dir() } }

/// This exe is the Microsoft Store version: in its package, or the copy of it that hooks run (`<data>\bin`).
/// By place, not by package identity: a hook run by an agent that is itself a Store app has that app's identity.
pub fn is_store() -> bool {
    static STORE: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::current_exe().is_ok_and(|exe| from_store(&exe, &store_dir())));
    *STORE
}
fn from_store(exe: &Path, store: &Path) -> bool {
    let Some(dir) = exe.parent() else { return false };
    let plain = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    plain(dir) == plain(&store.join("bin")) || dir.join("AppxManifest.xml").is_file()
}

impl Store {
    pub fn open(dir: &Path) -> std::io::Result<Store> {
        let file = dir.join("settings.json");
        let themes_dir = dir.join("themes");
        // a starting point to edit: a copy of the default theme as "custom" (select it with "theme": "custom")
        let custom = themes_dir.join("custom.json");
        if !custom.exists() {
            let mut t = serde_json::to_value(theme::built_in("default").unwrap()).unwrap();
            t["name"] = json!("Custom");
            write_json_atomic(&custom, &t)?;
        }
        if !file.exists() { 
            // a new install starts in Windows' own language, when Pebble speaks it
            let mut first = json!({ "theme": "default" });
            let language = crate::i18n::language_for(&crate::i18n::windows_languages());
            if language != "en" { first["general"] = json!({ "language": language }); }
            write_json_atomic(&file, &first)?;
        }
        let mut s = Store { file, themes_dir, settings: Settings::default(), theme: theme::built_in("default").unwrap(), prefers_dark: true, last_user: json!({}) };
        s.load();
        Ok(s)
    }

    /// Built-in themes plus every valid .json in the themes folder (a user file wins over a built-in of the same id).
    pub fn themes(&self) -> BTreeMap<String, Theme> {
        let mut all: BTreeMap<String, Theme> = theme::BUILT_IN.iter().map(|(id, _)| (id.to_string(), theme::built_in(id).unwrap())).collect();
        for entry in std::fs::read_dir(&self.themes_dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let Some(id) = path.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".json")) else { continue };
            match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<Theme>(&s).map_err(|e| e.to_string())) {
                Ok(t) => { all.insert(id.to_string(), t); }
                Err(e) => crate::warn!("store", "theme {id}.json ignored: {e}"),
            }
        }
        all
    }

    fn user(&self) -> Result<Value, String> {
        let text = std::fs::read_to_string(&self.file).map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }

    pub fn load(&mut self) {
        let user = match self.user() {
            Ok(u) => u,
            Err(e) => return crate::warn!("store", "settings.json unreadable, keeping the last good settings: {e}"),
        };
        match settings::parse(&user) {
            Ok(s) => { crate::i18n::set_pip_name(&s.pip.name); crate::i18n::set_language(&s.general.language); self.settings = s; self.last_user = user; }
            Err(p) => return crate::warn!("store", "settings.json has problems, keeping the last good settings: {}", p.join("; ")),
        }
        let id = match self.settings.theme.as_str() { "auto" if self.prefers_dark => "default", "auto" => "mist", id => id }.to_string();
        let mut themes = self.themes();
        self.theme = themes.remove(&id).unwrap_or_else(|| {
            crate::warn!("store", "theme \"{id}\" not found, using default");
            theme::built_in("default").unwrap()
        });
    }

    /// Saves a partial change (only what differs from the defaults is kept on disk).
    pub fn update(&mut self, patch: &Value) -> Result<(), String> {
        // a broken hand edit: keep it aside and build on the last good settings, never on {} (that would save only the patch)
        let user = match self.user() {
            Ok(u) => u,
            Err(_) if !self.file.exists() => json!({}),
            Err(e) => {
                let _ = std::fs::copy(&self.file, self.file.with_extension("json.broken"));
                crate::warn!("store", "settings.json unreadable ({e}); saved it as settings.json.broken and kept the last good settings");
                self.last_user.clone()
            }
        };
        let next = settings::merge(&user, patch);
        settings::parse(&next).map_err(|p| p.join("; "))?;
        write_json_atomic(&self.file, &next).map_err(|e| e.to_string())?;
        self.load();
        Ok(())
    }

    /// Calls `changed` (on its own thread) after settings.json or a theme changes on disk, settled for 150 ms
    /// (Windows fires several events per save). The caller reloads with `load`.
    pub fn watch(&self, changed: impl Fn() + Send + 'static) {
        let dirs = [self.file.parent().unwrap().to_path_buf(), self.themes_dir.clone()];
        // the data folder also holds notes, to-dos and connectors' files: only settings.json or a theme counts
        let (file, themes) = (self.file.clone(), self.themes_dir.clone());
        let stamp = move || {
            let m = |p: &std::path::Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
            let themes = std::fs::read_dir(&themes).map(|d| d.flatten().filter_map(|e| m(&e.path()).map(|t| (e.file_name(), t))).collect::<Vec<_>>()).unwrap_or_default();
            (m(&file), themes)
        };
        let mut last = stamp();
        std::thread::Builder::new().name("store-watch".into()).spawn(move || crate::watch::changes(&dirs, || {
            let now = stamp();
            if now != last { last = now; changed(); }
        })).expect("thread");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_store_version_by_its_place() {
        let d = tempfile::tempdir().unwrap();
        let store = d.path().join(".pebble-native");
        assert!(from_store(&store.join("bin").join("PebbleNative.exe"), &store));
        assert!(from_store(Path::new(&store.join("bin/PebbleNative.exe").to_string_lossy().to_uppercase().replace('\\', "/")), &store));
        let app = d.path().join("app");
        std::fs::create_dir(&app).unwrap();
        assert!(!from_store(&app.join("PebbleNative.exe"), &store));
        std::fs::write(app.join("AppxManifest.xml"), "").unwrap();
        assert!(from_store(&app.join("PebbleNative.exe"), &store));
    }

    #[test]
    fn a_file_held_for_a_moment_is_replaced_after_all() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("pebble-native-replace-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (tmp, file) = (dir.join("a.tmp"), dir.join("a"));
        std::fs::write(&tmp, "new").unwrap();
        std::fs::write(&file, "old").unwrap();
        // as an antivirus holds it: others may read, not replace
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&file).unwrap();
        assert!(std::fs::rename(&tmp, &file).is_err());
        let let_go = std::thread::spawn(move || { std::thread::sleep(std::time::Duration::from_millis(30)); drop(held) });
        replace(&tmp, &file).unwrap();
        let_go.join().unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        assert_eq!(replace(&tmp, &file).unwrap_err().kind(), std::io::ErrorKind::NotFound);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn user_theme_broken_edit_and_update() {
        let dir = std::env::temp_dir().join(format!("pebble-native-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut store = Store::open(&dir).unwrap();
        assert_eq!(store.theme.name, "Default");
        let ids = store.themes();
        assert!(["default", "high-contrast", "custom"].iter().all(|id| ids.contains_key(*id)));

        store.update(&json!({ "theme": "custom" })).unwrap();
        assert_eq!(store.theme.name, "Custom");
        let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&store.file).unwrap()).unwrap();
        assert_eq!(on_disk, json!({ "theme": "custom" }));

        std::fs::write(&store.file, "{ \"theme\": ").unwrap();
        store.load();
        assert_eq!(store.settings.theme, "custom");

        assert!(store.update(&json!({ "server": { "port": 1 } })).unwrap_err().contains("server.port"));
        // a valid change while the file is broken keeps the rest and puts the broken file aside
        store.update(&json!({ "features": { "sound": false } })).unwrap();
        let on_disk: Value = serde_json::from_str(&std::fs::read_to_string(&store.file).unwrap()).unwrap();
        assert_eq!(on_disk, json!({ "theme": "custom", "features": { "sound": false } }));
        assert!(store.file.with_extension("json.broken").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
