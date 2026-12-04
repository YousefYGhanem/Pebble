// Aider has no hooks. It can run a command when it waits for you (notifications-command in ~/.aider.conf.yml;
// app/main/agents/aider.ts): Native sets that to `PebbleNative.exe cli notify`. There is one such setting: a
// notifications-command outside Native's block (yours, or Electron Pebble's block) is never replaced, and Native stays out.
use crate::config::{fwd, home, on_path, read_block, set_block};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub fn conf_file() -> PathBuf { home().join(".aider.conf.yml") }
const NOTE: &str = "(added by Pebble Native; untick Aider in its tray to remove)";
static OWN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^notifications-command\s*:").unwrap());

fn body(exe: &Path) -> String {
    format!("notifications: true\nnotifications-command: '\"{}\" cli notify \"Aider is waiting for you\" --title Aider'", fwd(exe).replace('\'', "''"))
}

/// Somebody else set notifications-command (outside Native's block).
fn own_command(file: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(file) else { return false };
    let mine = read_block(file).unwrap_or_default();
    OWN.is_match(&text.replacen(&mine, "", 1))
}

pub fn available() -> bool { on_path("aider") || conf_file().exists() }

/// false when another notifications-command is there (nothing changed).
pub fn install(exe: &Path, file: &Path) -> Result<bool, String> {
    if own_command(file) { return Ok(false); }
    set_block(file, Some(&body(exe)), NOTE)?;
    Ok(true)
}
pub fn remove(file: &Path) -> Result<(), String> { set_block(file, None, NOTE) }
pub fn installed(exe: &Path, file: &Path) -> bool { read_block(file).is_some_and(|b| b.contains(&body(exe))) }

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    const EXE: &str = r"C:\Pebble\PebbleNative.exe";

    #[test]
    fn a_marked_block_your_own_notifications_command_wins() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join(".aider.conf.yml");
        fs::write(&file, "model: deepseek/deepseek-chat\ndark-mode: true\n").unwrap();
        assert!(install(Path::new(EXE), &file).unwrap());
        assert!(installed(Path::new(EXE), &file));
        assert!(fs::read_to_string(&file).unwrap().contains("notifications-command: '\"C:/Pebble/PebbleNative.exe\" cli notify"));
        assert!(install(Path::new(EXE), &file).unwrap(), "its own block is not 'yours'");
        remove(&file).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "model: deepseek/deepseek-chat\ndark-mode: true\n");

        let own = d.path().join("own.yml");
        fs::write(&own, "notifications-command: say done\n").unwrap();
        assert!(!install(Path::new(EXE), &own).unwrap());
        assert_eq!(fs::read_to_string(&own).unwrap(), "notifications-command: say done\n");
    }

    // Electron Pebble's aider.ts: its markers, and its "your own command" test
    const E_START: &str = "# >>> pebble >>>";
    const E_END: &str = "# <<< pebble <<<";
    fn electron_block(text: &str) -> Option<&str> {
        let (a, b) = (text.find(E_START)?, text.find(E_END)?);
        (b > a).then(|| &text[a..b + E_END.len()])
    }
    fn electron_sees_own_command(text: &str) -> bool { OWN.is_match(&text.replacen(electron_block(text).unwrap_or(""), "", 1)) }

    #[test]
    fn one_notifications_command_whichever_app_came_first_keeps_it() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join(".aider.conf.yml");
        let electron = "model: x\n\n# >>> pebble >>> (added by Pebble; untick Aider in its tray to remove)\nnotifications: true\nnotifications-command: '\"C:/P/pebble-native.exe\" cli notify \"Aider is waiting for you\" --title Aider'\n# <<< pebble <<<\n";
        fs::write(&file, electron).unwrap();
        assert!(!install(Path::new(EXE), &file).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), electron);
        assert!(!installed(Path::new(EXE), &file));
        remove(&file).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), electron, "Native's remove leaves Electron's block");

        // Native first: Electron finds a command that isn't its own and stays out, and doesn't see Native's block as its
        fs::write(&file, "model: x\n").unwrap();
        install(Path::new(EXE), &file).unwrap();
        let text = fs::read_to_string(&file).unwrap();
        assert!(electron_block(&text).is_none());
        assert!(electron_sees_own_command(&text));
    }
}
