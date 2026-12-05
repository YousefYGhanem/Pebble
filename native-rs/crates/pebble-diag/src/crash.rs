// "The last run didn't end through Quit": a marker file exists from start until a clean exit.
use std::path::{Path, PathBuf};

fn marker(dir: &Path) -> PathBuf { dir.join("running.marker") }

/// True when the previous run left its marker behind (it crashed, was killed, or the PC lost power).
pub fn last_run_crashed(dir: &Path) -> bool { marker(dir).exists() }

/// Call once at start. Returns whether the previous run crashed, then marks this one as running.
pub fn run_marker(dir: &Path) -> bool {
    let crashed = last_run_crashed(dir);
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(marker(dir), std::process::id().to_string());
    crashed
}

/// Call when Quit is chosen, before exiting.
pub fn clean_exit(dir: &Path) { let _ = std::fs::remove_file(marker(dir)); }

/// Panics (and their backtrace) go in the log. Still runs with panic = "abort", just before the abort.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let at = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_else(|| "panic".into());
        pebble_core::error!("panic", "{what} at {at}\n{}", std::backtrace::Backtrace::force_capture());
        previous(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_lifecycle() {
        let d = tempfile::tempdir().unwrap();
        assert!(!run_marker(d.path()), "first run is not a crash");
        assert!(last_run_crashed(d.path()));
        assert!(run_marker(d.path()), "no clean exit: crashed");
        clean_exit(d.path());
        assert!(!last_run_crashed(d.path()));
        assert!(!run_marker(d.path()));
        clean_exit(d.path());
    }
}
