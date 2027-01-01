// "A long command finished" (app/main/agents/terminals.ts): a few lines in your shell's start-up file time each command
// and, when it took at least min_seconds, run `PebbleNative.exe cli notify`. Added and removed from the tray.
//   PowerShell 5.1 and 7: wraps your prompt function (kept as it was) in their profile files
//   Git Bash: a DEBUG trap + PROMPT_COMMAND in ~/.bashrc
// Native's block has its own markers and its own names (__pebbleNative*), so it chains with Electron Pebble's block
// instead of mistaking it for itself. Plain ASCII only: Windows PowerShell 5.1 reads a profile in the old code page.
use crate::config::{fwd, home, on_path, read_block, set_block};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell { Powershell, Pwsh, Bash }

const NOTE: &str = "(added by Pebble Native: tells you when a long command finishes; tray -> Terminals to remove)";

pub fn profile_file(shell: Shell, documents: &Path) -> PathBuf {
    match shell {
        Shell::Powershell => documents.join("WindowsPowerShell").join("Microsoft.PowerShell_profile.ps1"),
        Shell::Pwsh => documents.join("PowerShell").join("Microsoft.PowerShell_profile.ps1"),
        Shell::Bash => home().join(".bashrc"),
    }
}

/// Shells on this PC (Windows PowerShell always).
pub fn shells(documents: &Path) -> Vec<Shell> {
    let mut list = vec![Shell::Powershell];
    if on_path("pwsh") || documents.join("PowerShell").exists() { list.push(Shell::Pwsh); }
    let git = std::env::var_os("ProgramFiles").map_or(PathBuf::from(r"C:\Program Files"), PathBuf::from).join(r"Git\bin\bash.exe");
    // (Git may be on another drive: lines already added there still get updated and removed)
    if on_path("bash") || git.exists() || installed(&profile_file(Shell::Bash, documents)) { list.push(Shell::Bash); }
    list
}

pub fn snippet(shell: Shell, exe: &Path, min_seconds: u32) -> String {
    if shell == Shell::Bash {
        // C:/x -> /c/x
        let mut exe = fwd(exe);
        if exe.len() >= 2 && exe.as_bytes()[1] == b':' && exe.as_bytes()[0].is_ascii_alphabetic() {
            exe = format!("/{}{}", exe[..1].to_ascii_lowercase(), &exe[2..]);
        }
        return [
            "__pebbleNative_start() { [ -n \"$__pebbleNative_prompting\" ] && return; [ -z \"$__pebbleNative_t\" ] && { __pebbleNative_t=$SECONDS; __pebbleNative_cmd=${1:-$BASH_COMMAND}; }; }",
            "__pebbleNative_done() {",
            "  local code=$? s; __pebbleNative_prompting=1",
            "  if [ -n \"$__pebbleNative_t\" ]; then",
            "    s=$((SECONDS - __pebbleNative_t))",
            &format!("    if [ \"$s\" -ge {min_seconds} ]; then"),
            &format!("      (\"{exe}\" cli notify \"${{__pebbleNative_cmd:0:80}} - ${{s}}s\" --title Terminal --kind \"$([ $code -eq 0 ] && echo done || echo error)\" >/dev/null 2>&1 &)"),
            "    fi",
            "  fi",
            "  unset __pebbleNative_t",
            "}",
            // another DEBUG trap (bash-preexec, Electron Pebble's…) keeps working: join bash-preexec's list, or run after it
            "__pebbleNative_chain() {",
            "  if [ -n \"${bash_preexec_imported:-}${__bp_imported:-}\" ]; then [[ \" ${preexec_functions[*]} \" == *\" __pebbleNative_start \"* ]] || preexec_functions+=(__pebbleNative_start); return; fi",
            "  local p; p=$(trap -p DEBUG); [[ \"$p\" == *__pebbleNative_start* ]] && return",
            "  [ -n \"$p\" ] && eval \"set -- $p\" && p=$3",
            "  trap \"__pebbleNative_start${p:+; $p}\" DEBUG",
            "}",
            // a function only sees the DEBUG trap with functrace (set -T) on, so it is on just for this call
            "__pebbleNative_f=$-; set -T; __pebbleNative_chain; [[ $__pebbleNative_f == *T* ]] || set +T; unset __pebbleNative_f",
            "[[ \"$PROMPT_COMMAND\" == *__pebbleNative_done* ]] || PROMPT_COMMAND=\"__pebbleNative_done${PROMPT_COMMAND:+; $PROMPT_COMMAND}; unset __pebbleNative_prompting\"",
        ].join("\n");
    }
    let exe = exe.to_string_lossy().replace('\'', "''");
    [
        "if (-not (Test-Path variable:global:__pebbleNativePrompt)) {",
        "  $global:__pebbleNativePrompt = $function:prompt",
        "  function global:prompt {",
        "    $ok = $?",
        "    $h = Get-History -Count 1",
        "    if ($h -and $h.Id -ne $global:__pebbleNativeLast) {",
        "      $global:__pebbleNativeLast = $h.Id",
        "      $s = [int]($h.EndExecutionTime - $h.StartExecutionTime).TotalSeconds",
        &format!("      if ($s -ge {min_seconds}) {{"),
        "        $t = if ($s -ge 60) { '{0}m {1}s' -f [math]::Floor($s / 60), ($s % 60) } else { \"$($s)s\" }",
        "        $c = $h.CommandLine -replace '\"', \"'\"",
        "        if ($c.Length -gt 80) { $c = $c.Substring(0, 77) + '...' }",
        "        $k = if ($ok) { 'done' } else { 'error' }",
        &format!("        if (Test-Path -LiteralPath '{exe}') {{ & '{exe}' cli notify \"$c - $t\" --title Terminal --kind $k *> $null }}"),
        "      }",
        "    }",
        "    & $global:__pebbleNativePrompt",
        "  }",
        "}",
    ].join("\n")
}

pub fn install(shell: Shell, exe: &Path, min_seconds: u32, file: &Path) -> Result<(), String> { set_block(file, Some(&snippet(shell, exe, min_seconds)), NOTE) }
pub fn remove(file: &Path) -> Result<(), String> { if read_block(file).is_some() { set_block(file, None, NOTE) } else { Ok(()) } }
/// A block written for another exe path (Pebble Native installed to another folder) or other settings is written again as
/// it is now; true when it was. A profile without the block is left alone.
pub fn refresh(shell: Shell, exe: &Path, min_seconds: u32, file: &Path) -> Result<bool, String> {
    let Some(block) = read_block(file) else { return Ok(false) };
    let want = snippet(shell, exe, min_seconds);
    let lines: Vec<&str> = block.lines().collect();
    if lines.len() > 2 && lines[1..lines.len() - 1].join("\n") == want { return Ok(false) }
    install(shell, exe, min_seconds, file).map(|()| true)
}
pub fn installed(file: &Path) -> bool { read_block(file).is_some() }

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    const EXE: &str = r"C:\Pebble\PebbleNative.exe";
    fn has(cmd: &str, arg: &str) -> bool { Command::new(cmd).arg(arg).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()) }
    fn bash(args: &[&str], stdin: Option<&str>) -> (String, String) {
        use std::io::Write;
        let mut c = Command::new("bash").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        c.stdin.take().unwrap().write_all(stdin.unwrap_or("").as_bytes()).unwrap();
        let o = c.wait_with_output().unwrap();
        (String::from_utf8_lossy(&o.stdout).trim().to_string(), String::from_utf8_lossy(&o.stderr).trim().to_string())
    }
    // Electron Pebble's bash block, cut down to what matters here: its own DEBUG trap and PROMPT_COMMAND
    const ELECTRON_BASH: &str = "__pebble_start() { :; }\n__pebble_done() { :; }\ntrap '__pebble_start' DEBUG\nPROMPT_COMMAND=\"__pebble_done\"";

    #[test]
    fn install_puts_the_block_in_the_profile_and_remove_takes_it_out() {
        let d = tempfile::tempdir().unwrap();
        let file = profile_file(Shell::Powershell, d.path());
        install(Shell::Powershell, Path::new(EXE), 10, &file).unwrap();
        assert!(installed(&file));
        remove(&file).unwrap();
        assert!(!installed(&file));
        assert!(snippet(Shell::Powershell, Path::new(EXE), 10).is_ascii());
        assert!(snippet(Shell::Bash, Path::new(EXE), 10).contains("\"/c/Pebble/PebbleNative.exe\" cli notify"));
    }

    #[test]
    fn refresh_rewrites_only_a_block_that_differs() {
        let d = tempfile::tempdir().unwrap();
        for sh in [Shell::Powershell, Shell::Bash] {
            let file = d.path().join(format!("{sh:?}"));
            assert_eq!(refresh(sh, Path::new(EXE), 10, &file), Ok(false));
            assert!(!file.exists(), "no block: left alone");
            std::fs::write(&file, "mine\r\n").unwrap();
            install(sh, Path::new(EXE), 10, &file).unwrap();
            assert_eq!(refresh(sh, Path::new(EXE), 10, &file), Ok(false));
            assert_eq!(refresh(sh, Path::new(r"D:\New\PebbleNative.exe"), 10, &file), Ok(true));
            let text = std::fs::read_to_string(&file).unwrap();
            assert!(text.starts_with("mine") && text.contains("New") && !text.contains(r"C:\Pebble") && !text.contains("/c/Pebble"));
        }
    }

    #[test]
    fn bash_parses_chains_after_electron_pebbles_trap_and_is_added_once() {
        if !has("bash", "--version") { return; }
        let native = snippet(Shell::Bash, Path::new(EXE), 10);
        assert_eq!(bash(&["-n"], Some(&native)).1, "");
        let script = format!("{ELECTRON_BASH}\n{native}\n{native}\nset -T\ntrap -p DEBUG; echo \"$PROMPT_COMMAND\"");
        let (out, _) = bash(&["-c", &script], None);
        assert_eq!(out, "trap -- '__pebbleNative_start; __pebble_start' DEBUG\n__pebbleNative_done; __pebble_done; unset __pebbleNative_prompting");
        // bash-preexec owns the trap: Native joins its list
        let (out, _) = bash(&["-c", &format!("bash_preexec_imported=defined; preexec_functions=(x)\n{native}\n{native}\necho \"${{preexec_functions[*]}}\"")], None);
        assert_eq!(out, "x __pebbleNative_start");
    }

    #[test]
    fn powershell_parses_without_errors() {
        if !cfg!(windows) || !has("powershell.exe", "-?") { return; }
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("snippet.ps1");
        std::fs::write(&file, snippet(Shell::Powershell, Path::new(EXE), 10)).unwrap();
        let out = Command::new("powershell.exe").args(["-NoProfile", "-Command",
            &format!("$e = $null; [void][System.Management.Automation.Language.Parser]::ParseFile('{}', [ref]$null, [ref]$e); $e.Count", file.display())]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "0");
    }
}
