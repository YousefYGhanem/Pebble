// OpenCode loads every .js file in ~/.config/opencode/plugins at start (app/main/agents/opencode.ts). Native writes its
// own small plugin there, pebble-native.js (Electron Pebble's is pebble.js: each app only writes and deletes its own
// file), that passes OpenCode's events to Native in Claude Code's shape, with the header X-Pebble-Native-Token.
use crate::config::{on_path, write_text};
use std::path::{Path, PathBuf};

pub fn plugin_file() -> PathBuf { crate::config::home().join(".config").join("opencode").join("plugins").join("pebble-native.js") }

const PLUGIN: &str = r#"// Pebble Native for OpenCode: shows what OpenCode does in the Pebble Native island. Written by Pebble Native; untick
// OpenCode in Pebble Native's tray (or delete this file) to remove it.
const URL = 'http://127.0.0.1:%PORT%/hook?agent=opencode'
const TOKEN = '%TOKEN%'
const assistant = new Set(), lastText = new Map(), model = new Map()
const send = body => fetch(URL, {
  method: 'POST', headers: { 'X-Pebble-Native-Token': TOKEN, 'Content-Type': 'application/json' },
  body: JSON.stringify({ ...body, _pid: process.pid }), signal: AbortSignal.timeout(2000)
}).catch(() => {}) // Pebble Native not running: OpenCode goes on as if nothing happened

export const PebbleNative = async ({ directory }) => ({
  event: async ({ event }) => {
    const p = event.properties ?? {}
    const id = p.sessionID ?? p.info?.sessionID ?? p.info?.id ?? p.part?.sessionID
    if (!id) return
    const base = { session_id: id, cwd: directory }
    switch (event.type) {
      case 'session.created': return send({ ...base, hook_event_name: 'SessionStart' })
      case 'message.updated':
        if (p.info?.role === 'assistant') { assistant.add(p.info.id); if (p.info.modelID) model.set(id, [p.info.providerID, p.info.modelID].filter(Boolean).join('/')) }
        return
      case 'message.part.updated':
        if (p.part?.type === 'text' && assistant.has(p.part.messageID)) lastText.set(id, p.part.text)
        return
      case 'session.idle': {
        const text = lastText.get(id); lastText.delete(id)
        return send({ ...base, hook_event_name: 'Stop', last_assistant_message: text, _model: model.get(id) })
      }
      case 'session.error': return send({ ...base, hook_event_name: 'StopFailure', error: p.error?.data?.message ?? p.error?.name ?? 'OpenCode stopped with an error' })
      case 'session.deleted': return send({ ...base, hook_event_name: 'SessionEnd' })
      case 'permission.asked':
      case 'permission.updated':
        return send({ ...base, hook_event_name: 'PermissionRequest', tool_name: p.type ?? p.permission ?? 'a tool', tool_input: { description: p.title ?? '' } })
    }
  },
  'chat.message': async (input, output) => {
    const text = (output?.parts ?? []).filter(x => x.type === 'text').map(x => x.text).join('\n')
    if (input?.sessionID && text) send({ session_id: input.sessionID, cwd: directory, hook_event_name: 'UserPromptSubmit', prompt: text })
  },
  'tool.execute.before': async (input, output) =>
    send({ session_id: input.sessionID, cwd: directory, hook_event_name: 'PreToolUse', tool_name: input.tool, tool_input: output?.args ?? {} }),
  'tool.execute.after': async input =>
    send({ session_id: input.sessionID, cwd: directory, hook_event_name: 'PostToolUse', tool_name: input.tool })
})
"#;

pub fn plugin(port: u16, token: &str) -> String { PLUGIN.replace("%PORT%", &port.to_string()).replace("%TOKEN%", token) }

pub fn available() -> bool { on_path("opencode") || plugin_file().parent().and_then(Path::parent).is_some_and(Path::exists) }
pub fn install(port: u16, token: &str, file: &Path) -> Result<(), String> { write_text(file, &plugin(port, token)) }
pub fn remove(file: &Path) -> Result<(), String> {
    match std::fs::remove_file(file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Cannot remove {}: {e}", file.display())),
        _ => Ok(()),
    }
}
pub fn installed(port: u16, token: &str, file: &Path) -> bool { std::fs::read_to_string(file).is_ok_and(|t| t == plugin(port, token)) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_plugin_file_of_its_own_next_to_electrons() {
        let d = tempfile::tempdir().unwrap();
        let electron = d.path().join("plugins").join("pebble.js");
        std::fs::create_dir_all(electron.parent().unwrap()).unwrap();
        std::fs::write(&electron, "export const Pebble = 1").unwrap();
        let file = d.path().join("plugins").join("pebble-native.js");
        install(47911, "t", &file).unwrap();
        assert!(installed(47911, "t", &file));
        assert!(!installed(1, "t", &file));
        assert!(plugin(47911, "t").contains("'X-Pebble-Native-Token': TOKEN") && !plugin(47911, "t").contains("'X-Pebble-Token'"));
        assert!(plugin(47911, "t").contains("join('\\n')"), "the JS escape survives");
        remove(&file).unwrap();
        assert!(!file.exists());
        assert!(electron.exists());
        assert_eq!(plugin_file().file_name().unwrap(), "pebble-native.js");
    }
}
