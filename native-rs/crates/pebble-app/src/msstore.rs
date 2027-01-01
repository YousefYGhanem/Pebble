// The Microsoft Store version (pebble_core::store::is_store). Other programs can't start an exe inside its package, and
// Windows runs nothing of ours when it is removed. So hooks and terminals run a copy, <data>\bin\PebbleNative.exe,
// always at the same path: agents already open keep working across updates. Being outside the package, the copy is still
// there afterwards, and takes Pebble Native out of the agents once the package is gone.
use pebble_core::store::{is_store, store_dir};
use pebble_core::warn;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// A package is missing for a moment while the Store updates it: gone means missing twice, this far apart.
const GONE_AFTER_MS: i64 = 10 * 60_000;

/// The exe that hooks and terminals run.
pub fn hook_exe() -> PathBuf {
    static EXE: LazyLock<PathBuf> = LazyLock::new(|| {
        let exe = std::env::current_exe().unwrap_or_default();
        if !is_store() { return exe }
        let bin = store_dir().join("bin");
        let copy = bin.join("PebbleNative.exe");
        if exe == copy { return exe }
        if let Some(f) = pebble_win::package::family() && let Err(e) = std::fs::create_dir_all(&bin).and_then(|()| std::fs::write(bin.join("package.txt"), f)) { warn!("store", "package.txt: {e}"); }
        if let Err(e) = refresh(&exe, &copy) { warn!("store", "the hooks' copy: {e}"); }
        copy
    });
    EXE.clone()
}

/// Puts `from` at `to` unless it is there already. A running exe can't be replaced, but it can be moved aside.
fn refresh(from: &Path, to: &Path) -> std::io::Result<()> {
    let stamp = |p: &Path| std::fs::metadata(p).and_then(|m| Ok((m.len(), m.modified()?))).ok();
    if stamp(to).is_some() && stamp(from) == stamp(to) { return Ok(()) }
    let dir = to.parent().unwrap_or(to);
    std::fs::create_dir_all(dir)?;
    for old in std::fs::read_dir(dir)?.flatten().filter(|f| f.path().extension().is_some_and(|x| x == "old")) { let _ = std::fs::remove_file(old.path()); } // (one still running stays until next time)
    let new = to.with_extension("new");
    std::fs::copy(from, &new)?;
    if to.exists() { std::fs::rename(to, to.with_extension(format!("{}.old", std::process::id())))?; }
    std::fs::rename(&new, to)
}

/// The browser extension, where a browser can keep loading it from: the package's own folder changes with each version.
pub fn extension() -> PathBuf {
    let from = std::env::current_exe().unwrap_or_default().with_file_name("extension");
    let to = store_dir().join("extension");
    let copied = std::fs::create_dir_all(&to).and_then(|()| {
        for f in std::fs::read_dir(&from)?.flatten() { std::fs::copy(f.path(), to.join(f.file_name()))?; }
        Ok(())
    });
    if let Err(e) = copied { warn!("store", "the extension's copy: {e}"); }
    to
}

#[derive(Debug, PartialEq)]
enum Next { Installed, Wait, Mark, Gone }
fn next(installed: bool, missing_since: Option<i64>, now: i64) -> Next {
    match missing_since {
        _ if installed => Next::Installed,
        Some(at) if now - at >= GONE_AFTER_MS => Next::Gone,
        Some(at) if at <= now => Next::Wait,
        _ => Next::Mark, // the first time, or the clock was set back
    }
}

/// After a hook or a terminal ran the copy: is the app still installed? If not, out of every agent and shell.
/// Your settings and notes stay, as the GitHub version's uninstaller leaves them.
pub fn clean_if_removed(remove: impl FnOnce()) {
    if !is_store() || pebble_win::package::family().is_some() { return }
    let bin = store_dir().join("bin");
    let (package, mark) = (bin.join("package.txt"), bin.join("missing.txt"));
    let Ok(family) = std::fs::read_to_string(&package) else { return };
    let now = pebble_core::time::now_ms();
    let since = std::fs::read_to_string(&mark).ok().and_then(|s| s.trim().parse().ok());
    match next(pebble_win::package::installed(family.trim()), since, now) {
        Next::Installed => if since.is_some() { let _ = std::fs::remove_file(&mark); },
        Next::Wait => {}
        Next::Mark => { let _ = std::fs::write(&mark, now.to_string()); }
        Next::Gone => {
            remove();
            let _ = std::fs::remove_file(&package); // done: nothing asks again unless the app comes back
            let _ = std::fs::remove_file(&mark);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_update_never_looks_like_a_removal() {
        let t = 1_000_000_000;
        assert_eq!(next(true, None, t), Next::Installed);
        assert_eq!(next(false, None, t), Next::Mark);
        assert_eq!(next(false, Some(t), t + 30_000), Next::Wait);
        assert_eq!(next(true, Some(t), t + GONE_AFTER_MS), Next::Installed);
        assert_eq!(next(false, Some(t), t + GONE_AFTER_MS), Next::Gone);
        assert_eq!(next(false, Some(t + 5_000), t), Next::Mark);
    }

    #[test]
    fn the_copy_is_replaced_while_it_runs() {
        let d = tempfile::tempdir().unwrap();
        let (sys, to) = (Path::new(r"C:\Windows\System32"), d.path().join("bin").join("PebbleNative.exe"));
        refresh(&sys.join("ping.exe"), &to).unwrap();
        let mut running = std::process::Command::new(&to).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let new = d.path().join("new.exe");
        std::fs::write(&new, "new").unwrap();
        let r = refresh(&new, &to);
        let _ = running.kill();
        let _ = running.wait();
        r.unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"new");
        refresh(&new, &to).unwrap(); // the same one: left alone
        std::fs::write(&new, "newer").unwrap();
        refresh(&new, &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"newer");
    }
}
