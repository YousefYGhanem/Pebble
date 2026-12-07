// Settings -> Advanced -> Diagnostics: every part of Pebble, checked on this PC. Changes nothing, sends nothing.
// The app passes what only it knows (hub, agents, connectors, chat, extension); this crate checks the rest itself.
use std::ffi::OsStr;
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

/// One line of the report. `ok` None is a note (neither pass nor fail).
#[derive(Clone, Debug, PartialEq)]
pub struct Line { pub name: String, pub ok: Option<bool>, pub detail: String }

impl Line {
    pub fn new(name: impl Into<String>, ok: bool, detail: impl Into<String>) -> Self { Self { name: name.into(), ok: Some(ok), detail: detail.into() } }
    pub fn note(name: impl Into<String>, detail: impl Into<String>) -> Self { Self { name: name.into(), ok: None, detail: detail.into() } }
}

pub struct PhoneDrop { pub profile: String, pub firewall_allows: bool }
pub struct Agent { pub name: String, pub available: bool, pub hooks_installed: bool, pub connected: bool }
pub struct Connector { pub name: String, pub enabled: bool, pub running: bool, pub problem: Option<String> }

#[derive(Default)]
pub struct Inputs {
    pub version: String,
    pub hub_port: u16,
    /// Network profile and firewall rule; None when it couldn't be read.
    pub phone_drop: Option<PhoneDrop>,
    pub agents: Vec<Agent>,
    pub connectors: Vec<Connector>,
    pub chat_provider: String,
    pub chat_key_present: bool,
    /// Seconds since the browser extension last reported; None: never.
    pub extension_heard_secs_ago: Option<u64>,
    /// The toast AppUserModelID Pebble registered.
    pub aumid: String,
}

/// CLIs Pip's chat and the agent features look for.
pub const CLIS: [&str; 7] = ["claude", "codex", "gemini", "cursor-agent", "opencode", "aider", "dsh"];

pub fn port_listening(port: u16) -> bool {
    TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(2)).is_ok()
}

/// `where`: the first file named `cmd` (with a PATHEXT extension) in a PATH folder. Reads names only.
pub fn on_path(cmd: &str, path: &OsStr, pathext: &str) -> Option<PathBuf> {
    let exts: Vec<&str> = pathext.split(';').filter(|e| !e.is_empty()).collect();
    std::env::split_paths(path).find_map(|dir| {
        if cmd.contains('.') && dir.join(cmd).is_file() { return Some(dir.join(cmd)) }
        exts.iter().map(|e| dir.join(format!("{cmd}{}", e.to_lowercase()))).find(|p| p.is_file())
    })
}

pub fn checks(i: &Inputs) -> Vec<Line> {
    let mut v = vec![Line::note(format!("Pebble Native {}", i.version), format!("Windows {}", crate::report::windows_version()))];
    v.push(Line::new("Agent server", port_listening(i.hub_port), if port_listening(i.hub_port) { format!("port {}", i.hub_port) } else { format!("nothing answers on port {}", i.hub_port) }));
    if let Some(p) = &i.phone_drop {
        let public = p.profile.eq_ignore_ascii_case("public");
        v.push(Line::new("Phone drop", !public && p.firewall_allows, if public { "this network is set to Public: Windows blocks phones".into() }
            else if p.firewall_allows { format!("network {}, firewall allows Pebble", p.profile) } else { "no firewall rule lets Pebble in (Files → Phone offers to add one)".into() }));
    }
    v.extend(crate::selftest::run(&i.aumid));
    for a in i.agents.iter().filter(|a| a.available || a.connected || a.hooks_installed) {
        let detail = match (a.connected, a.hooks_installed) { (true, _) => "connected", (false, true) => "hooks installed, not connected", (false, false) => "found, hooks not installed" };
        v.push(Line::new(a.name.clone(), a.connected, detail));
    }
    for c in i.connectors.iter().filter(|c| c.enabled) {
        v.push(Line::new(format!("Connector: {}", c.name), c.running && c.problem.is_none(), c.problem.clone().unwrap_or_else(|| if c.running { "running" } else { "stopped" }.into())));
    }
    v.push(Line::new(format!("Chat: {}", i.chat_provider), i.chat_key_present, if i.chat_key_present { "" } else { "needs a key (Settings → Pip's chat)" }));
    let path = std::env::var_os("PATH").unwrap_or_default();
    let ext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    for cmd in CLIS {
        let found = on_path(cmd, &path, &ext);
        // a CLI that isn't installed is not a fault: only the ones found are listed as working
        v.push(match found {
            Some(p) => Line::new(format!("Chat: {cmd} command"), true, p.display().to_string()),
            None => Line::note(format!("Chat: {cmd} command"), "not installed (not on PATH)".to_string()),
        });
    }
    // the chat apps are optional and off until set up
    v.push(match i.extension_heard_secs_ago {
        Some(s) => Line::new("Browser extension", true, format!("last heard {s} s ago")),
        None => Line::note("Browser extension".to_string(), "not paired, or no chat tab open".to_string()),
    });
    v
}

/// The report as text, for Copy report and for pasting into an issue.
pub fn report_text(lines: &[Line]) -> String {
    lines.iter().map(|l| {
        let mark = match l.ok { Some(true) => "✓", Some(false) => "✗", None => "-" };
        if l.detail.is_empty() { format!("{mark} {}", l.name) } else { format!("{mark} {} — {}", l.name, l.detail) }
    }).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_lookup_with_fake_path() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        std::fs::write(b.path().join("claude.cmd"), "").unwrap();
        std::fs::write(a.path().join("tool.exe"), "").unwrap();
        let path = std::env::join_paths([a.path(), b.path()]).unwrap();
        assert_eq!(on_path("claude", &path, ".COM;.EXE;.CMD"), Some(b.path().join("claude.cmd")));
        assert!(on_path("tool", &path, ".COM;.EXE;.CMD").is_some());
        assert!(on_path("codex", &path, ".COM;.EXE;.CMD").is_none());
        assert!(on_path("tool.exe", &path, ".EXE").is_some());
    }

    #[test]
    fn report_marks() {
        let t = report_text(&[Line::new("a", true, "fine"), Line::new("b", false, ""), Line::note("c", "n")]);
        assert_eq!(t, "✓ a — fine\n✗ b\n- c — n");
    }

    #[test]
    fn app_state_lines() {
        let i = Inputs {
            agents: vec![Agent { name: "Claude Code".into(), available: true, hooks_installed: true, connected: false }, Agent { name: "Gemini".into(), available: false, hooks_installed: false, connected: false }],
            connectors: vec![Connector { name: "Spotify".into(), enabled: true, running: true, problem: Some("token expired".into()) }, Connector { name: "Off".into(), enabled: false, running: false, problem: None }],
            chat_provider: "Claude".into(), ..Default::default()
        };
        let t = report_text(&checks(&i));
        assert!(t.contains("✗ Claude Code — hooks installed, not connected"));
        assert!(!t.contains("Gemini") && !t.contains("Off"));
        assert!(t.contains("✗ Connector: Spotify — token expired"));
        assert!(t.contains("✗ Chat: Claude — needs a key"));
        assert!(t.contains("- Browser extension — not paired"));
    }
}

#[cfg(test)]
mod manual {
    // cargo test -p pebble-diag manual -- --ignored --nocapture : the real report on this PC
    #[test]
    #[ignore]
    fn report_on_this_pc() {
        let i = super::Inputs { version: "test".into(), hub_port: 47821, aumid: "Pebble.Native".into(), ..Default::default() };
        println!("{}", super::report_text(&super::checks(&i)));
    }
}
