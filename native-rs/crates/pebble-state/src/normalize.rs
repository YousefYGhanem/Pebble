// Each agent's own hook payload in Claude Code's shape (app/main/agents/normalize.ts).
// Claude Code, Codex and Pebble's OpenCode plugin already send that shape. None = nothing to show for this event.
use crate::*;
use std::collections::HashMap;

fn str_of(v: Option<&Value>) -> Option<String> { v.and_then(Value::as_str).map(str::to_string) }
fn obj(v: Option<&Value>) -> Json { v.and_then(Value::as_object).cloned().unwrap_or_default() }

pub fn gemini(body: &Json) -> Option<HookEvent> {
    let ev = |name: &str| HookEvent { session_id: str_of(body.get("session_id")).unwrap_or_default(), cwd: str_of(body.get("cwd")), hook_event_name: name.into(), ..Default::default() };
    let name = body.get("hook_event_name").and_then(Value::as_str)?;
    Some(match name {
        "SessionStart" => ev("SessionStart"),
        "BeforeAgent" => HookEvent { prompt: str_of(body.get("prompt")), ..ev("UserPromptSubmit") },
        "BeforeTool" => HookEvent { tool_name: str_of(body.get("tool_name")), tool_input: Some(obj(body.get("tool_input"))), ..ev("PreToolUse") },
        "AfterTool" => HookEvent { tool_name: str_of(body.get("tool_name")), ..ev("PostToolUse") },
        "AfterAgent" => HookEvent { last_assistant_message: str_of(body.get("prompt_response")), ..ev("Stop") },
        "SessionEnd" => ev("SessionEnd"),
        // Gemini asks in its own terminal; Pebble shows that it waits for you (it cannot answer for it)
        "Notification" if body.get("notification_type").and_then(Value::as_str) == Some("ToolPermission") => {
            let d = obj(body.get("details"));
            let tool = str_of(d.get("tool_name")).or(str_of(d.get("name"))).or(str_of(body.get("message"))).unwrap_or_else(|| "a tool".into());
            HookEvent { tool_name: Some(tool), tool_input: Some(d), ..ev("PermissionRequest") }
        }
        "Notification" => HookEvent { message: str_of(body.get("message")), ..ev("Notification") },
        _ => return None,
    })
}

/// Cursor: the conversation is the session; its final text arrives in afterAgentResponse, before stop.
pub fn cursor(body: &Json, last_text: &mut HashMap<String, String>) -> Option<HookEvent> {
    let id = str_of(body.get("conversation_id")).unwrap_or_default();
    let cwd = body.get("workspace_roots").and_then(Value::as_array).and_then(|r| str_of(r.first()));
    let ev = |name: &str| HookEvent { session_id: id.clone(), cwd: cwd.clone(), hook_event_name: name.into(), ..Default::default() };
    let input = |v: Value| match v { Value::Object(m) => Some(m), _ => None };
    let name = body.get("hook_event_name").and_then(Value::as_str)?;
    Some(match name {
        "sessionStart" => ev("SessionStart"),
        "beforeSubmitPrompt" => HookEvent { prompt: str_of(body.get("prompt")), ..ev("UserPromptSubmit") },
        "afterShellExecution" => HookEvent {
            tool_name: Some("Shell".into()),
            tool_input: input(serde_json::json!({ "command": str_of(body.get("command")).unwrap_or_default() })),
            ..ev("PreToolUse")
        },
        "afterFileEdit" => {
            let edit = obj(body.get("edits").and_then(Value::as_array).and_then(|e| e.first()));
            HookEvent {
                tool_name: Some("Edit".into()),
                tool_input: input(serde_json::json!({
                    "file_path": str_of(body.get("file_path")).unwrap_or_default(),
                    "old_string": str_of(edit.get("old_string")).unwrap_or_default(),
                    "new_string": str_of(edit.get("new_string")).unwrap_or_default(),
                })),
                ..ev("PreToolUse")
            }
        }
        "afterMCPExecution" => HookEvent { tool_name: Some(str_of(body.get("tool_name")).unwrap_or_else(|| "MCP".into())), ..ev("PreToolUse") },
        "afterAgentResponse" => {
            if let Some(t) = str_of(body.get("text")).filter(|t| !t.is_empty()) { last_text.insert(id.clone(), t); }
            return None;
        }
        "stop" => {
            let message = last_text.remove(&id);
            match body.get("status").and_then(Value::as_str) {
                Some("error") => HookEvent { error: Some("Cursor stopped with an error".into()), ..ev("StopFailure") },
                Some("aborted") => HookEvent { last_assistant_message: Some("Stopped".into()), ..ev("Stop") },
                _ => HookEvent { last_assistant_message: message, ..ev("Stop") },
            }
        }
        "sessionEnd" => ev("SessionEnd"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reduce::apply;
    use serde_json::json;

    fn j(v: Value) -> Json { v.as_object().unwrap().clone() }
    fn with(base: &Json, extra: Value) -> Json { let mut b = base.clone(); b.extend(j(extra)); b }

    #[test]
    fn gemini_events_become_the_shared_shape() {
        let b = j(json!({ "session_id": "g", "cwd": "C:/code/site" }));
        let g = |extra: Value| gemini(&with(&b, extra));
        let e = g(json!({ "hook_event_name": "BeforeAgent", "prompt": "hi" })).unwrap();
        assert_eq!((e.hook_event_name.as_str(), e.prompt.as_deref(), e.cwd.as_deref()), ("UserPromptSubmit", Some("hi"), Some("C:/code/site")));
        let e = g(json!({ "hook_event_name": "BeforeTool", "tool_name": "run_shell_command", "tool_input": { "command": "npm test" } })).unwrap();
        assert_eq!((e.hook_event_name.as_str(), e.tool_name.as_deref()), ("PreToolUse", Some("run_shell_command")));
        let e = g(json!({ "hook_event_name": "AfterAgent", "prompt_response": "Done." })).unwrap();
        assert_eq!((e.hook_event_name.as_str(), e.last_assistant_message.as_deref()), ("Stop", Some("Done.")));
        let e = g(json!({ "hook_event_name": "Notification", "notification_type": "ToolPermission", "message": "Allow?", "details": { "tool_name": "write_file" } })).unwrap();
        assert_eq!((e.hook_event_name.as_str(), e.tool_name.as_deref()), ("PermissionRequest", Some("write_file")));
        assert!(g(json!({ "hook_event_name": "PreCompress" })).is_none());
        // and the reducer understands Gemini's tools
        let write = g(json!({ "hook_event_name": "BeforeTool", "tool_name": "write_file", "tool_input": { "file_path": "a.html", "content": "<p>" } })).unwrap();
        let mut s = apply(None, &write, Agent::Gemini, 1, &|_, _| 1).unwrap();
        assert_eq!((s.project.as_str(), s.agent, s.steps[0].kind), ("site", Agent::Gemini, StepKind::Edit));
        assert_eq!(s.diff.as_ref().unwrap().added, ["<p>"]);
        let search = g(json!({ "hook_event_name": "BeforeTool", "tool_name": "google_web_search", "tool_input": { "query": "x" } })).unwrap();
        s = apply(Some(&s), &search, Agent::Gemini, 2, &|_, _| 1).unwrap();
        assert_eq!(s.steps[1].kind, StepKind::Web);
    }

    #[test]
    fn cursor_conversation_is_the_session_and_its_last_answer_arrives_with_stop() {
        let mut last = HashMap::new();
        let b = j(json!({ "conversation_id": "c1", "workspace_roots": ["C:/code/app"] }));
        let e = cursor(&with(&b, json!({ "hook_event_name": "beforeSubmitPrompt", "prompt": "fix" })), &mut last).unwrap();
        assert_eq!((e.session_id.as_str(), e.hook_event_name.as_str(), e.cwd.as_deref()), ("c1", "UserPromptSubmit", Some("C:/code/app")));
        let e = cursor(&with(&b, json!({ "hook_event_name": "afterFileEdit", "file_path": "x.ts", "edits": [{ "old_string": "a", "new_string": "b" }] })), &mut last).unwrap();
        assert_eq!(e.tool_name.as_deref(), Some("Edit"));
        assert_eq!(e.tool_input, Some(j(json!({ "file_path": "x.ts", "old_string": "a", "new_string": "b" }))));
        assert!(cursor(&with(&b, json!({ "hook_event_name": "afterAgentResponse", "text": "All fixed." })), &mut last).is_none());
        let e = cursor(&with(&b, json!({ "hook_event_name": "stop", "status": "completed" })), &mut last).unwrap();
        assert_eq!((e.hook_event_name.as_str(), e.last_assistant_message.as_deref()), ("Stop", Some("All fixed.")));
        assert_eq!(cursor(&with(&b, json!({ "hook_event_name": "stop", "status": "error" })), &mut last).unwrap().hook_event_name, "StopFailure");
    }
}
