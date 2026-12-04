// The session reducer (app/shared/state.ts) and the small rules around it.
// JS slices count UTF-16 units; here they count chars, which is the same for all but emoji and the like.
use crate::*;
use regex::Regex;
use std::sync::LazyLock;

const MAX_STEPS: usize = 40;
const MAX_DIFF_LINES: usize = 40;

fn re(p: &str) -> Regex { Regex::new(p).expect("valid regex") }

/// The first `n` chars.
fn cut(s: &str, n: usize) -> String { s.chars().take(n).collect() }

/// A string field, or None when it is missing or not a string.
fn str_of(v: Option<&Value>) -> Option<&str> { v.and_then(Value::as_str) }

/// JS truthiness of a JSON value.
fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// JS String(v) for the values a tool input holds.
fn js_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "null".into(),
        Value::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { js_str(x) }).collect::<Vec<_>>().join(","),
        Value::Object(_) => "[object Object]".into(),
        other => other.to_string(),
    }
}

/// An input field that JS would call truthy.
fn field<'a>(input: &'a Json, key: &str) -> Option<&'a Value> { input.get(key).filter(|v| truthy(v)) }

/// Who serves a model, when the name says so (deepseek-chat → "DeepSeek", "openrouter/…" → "openrouter").
pub fn provider_of(model: Option<&str>) -> Option<String> {
    static DEEPSEEK: LazyLock<Regex> = LazyLock::new(|| re("(?i)deepseek"));
    static OTHER: LazyLock<Regex> = LazyLock::new(|| re("(?i)^(openrouter|ollama|lmstudio|groq|mistral|xai|qwen)"));
    let model = model.filter(|m| !m.is_empty())?;
    if DEEPSEEK.is_match(model) { return Some("DeepSeek".into()) }
    if OTHER.is_match(model) { return model.split(['/', ':']).next().map(str::to_string) }
    None
}

pub fn basename(path: &str) -> String { path.split(['\\', '/']).rfind(|p| !p.is_empty()).unwrap_or("").to_string() }

fn step_kind(tool: &str) -> StepKind {
    static KINDS: LazyLock<[(Regex, StepKind); 6]> = LazyLock::new(|| [
        (re("(?i)^(Read|NotebookRead|LS|view|read_file|read_many_files|list_directory|readFile)$"), StepKind::Read),
        (re("(?i)^(Edit|MultiEdit|Write|NotebookEdit|apply_patch|write_file|replace|edit|write|patch)$"), StepKind::Edit),
        (re("(?i)^(Bash|PowerShell|pwsh|shell|exec_command|local_shell|run_shell_command|Shell)$"), StepKind::Run),
        (re("(?i)^(Grep|Glob|search|find|grep_search|search_file_content|grep|glob|list)$"), StepKind::Search),
        (re("(?i)^(WebFetch|WebSearch|web_search|fetch|web_fetch|google_web_search|webfetch)$"), StepKind::Web),
        (re("(?i)^(Task|Agent)$"), StepKind::Task),
    ]);
    KINDS.iter().find(|(r, _)| r.is_match(tool)).map_or(StepKind::Other, |(_, k)| *k)
}

fn describe_tool(name: &str, input: &Json) -> String {
    if let Some(cmd) = field(input, "command") {
        let text = match cmd {
            Value::Array(a) => a.iter().map(|x| if x.is_null() { String::new() } else { js_str(x) }).collect::<Vec<_>>().join(" "),
            v => js_str(v),
        };
        return format!("{name}: {}", cut(&text, 160));
    }
    // `??` picks the first present one, then only a truthy one counts
    let file = ["file_path", "filePath", "path"].iter().find_map(|k| input.get(*k).filter(|v| !v.is_null()));
    if let Some(f) = file.filter(|v| truthy(v)) { return format!("{name} {}", basename(&js_str(f))) }
    if let Some(p) = field(input, "pattern") { return format!("{name} \"{}\"", cut(&js_str(p), 60)) }
    if let Some(u) = field(input, "url") { return format!("{name} {}", js_str(u)) }
    if let Some(q) = field(input, "query") { return format!("{name} \"{}\"", cut(&js_str(q), 60)) }
    if let Some(d) = field(input, "description") { return format!("{name}: {}", cut(&js_str(d), 80)) }
    if name.is_empty() { "Working".into() } else { name.into() }
}

/// The change an edit tool is about to make. find_line: where the old text starts in the file (1 when unknown).
pub fn diff_of(tool: &str, input: &Json, find_line: &dyn Fn(&str, &str) -> u32) -> Option<Diff> {
    let named = |k: &str| str_of(input.get(k)).filter(|s| !s.is_empty());
    let file = named("file_path").or(named("filePath"))?; // OpenCode says filePath
    let lines = |s: &str| -> Vec<String> {
        if s.is_empty() { return vec![] }
        s.replace("\r\n", "\n").split('\n').take(MAX_DIFF_LINES).map(str::to_string).collect()
    };
    // a whole new file (Claude's Write, Gemini's write_file, OpenCode's write)
    if let Some(content) = str_of(input.get("content")).filter(|_| !input.contains_key("old_string")) {
        return Some(Diff { file: file.into(), line: 1, removed: vec![], added: lines(content) });
    }
    let edit = if tool == "MultiEdit" && input.get("edits").is_some_and(Value::is_array) { input["edits"][0].as_object() } else { Some(input) }?;
    if !edit.contains_key("old_string") && !edit.contains_key("new_string") { return None }
    let before = str_of(edit.get("old_string")).unwrap_or("");
    Some(Diff {
        file: file.into(),
        line: if before.is_empty() { 1 } else { find_line(file, before) },
        removed: lines(before),
        added: lines(str_of(edit.get("new_string")).unwrap_or("")),
    })
}

/// The questions of an AskUserQuestion call (empty when the input is not that shape).
fn questions_of(input: &Json) -> Vec<Question> {
    let Some(Value::Array(qs)) = input.get("questions") else { return vec![] };
    qs.iter().filter_map(|q| {
        let q = q.as_object()?;
        let question = q.get("question")?.as_str()?;
        let options = q.get("options")?.as_array()?.iter().filter_map(|x| {
            let x = x.as_object()?;
            Some(QOption { label: x.get("label")?.as_str()?.into(), description: str_of(x.get("description")).map(str::to_string) })
        }).collect();
        Some(Question { question: question.into(), header: str_of(q.get("header")).map(str::to_string), options, multi_select: q.get("multiSelect") == Some(&Value::Bool(true)) })
    }).collect()
}

pub fn ask_of(e: &HookEvent) -> Ask {
    let input = e.tool_input.clone().unwrap_or_default();
    let tool = e.tool_name.as_deref().unwrap_or("");
    if tool == "AskUserQuestion" {
        let questions = questions_of(&input);
        if !questions.is_empty() { return Ask::Question { input, questions } }
    }
    if tool == "ExitPlanMode" && let Some(plan) = str_of(input.get("plan")).map(str::to_string) { return Ask::Plan { input, plan } }
    Ask::Permission { tool: tool.into(), summary: describe_tool(tool, &input), input, can_always: e.permission_suggestions.is_some() }
}

fn add_step(steps: &[Step], step: Step) -> Vec<Step> {
    let mut v = steps.to_vec();
    v.push(step);
    v.split_off(v.len().saturating_sub(MAX_STEPS))
}

/// Claude Code's StopFailure codes, in words (other agents send words already).
fn stop_error(code: &str) -> Option<&'static str> {
    Some(match code {
        "authentication_failed" => "Not signed in: run /login in Claude Code",
        "billing_error" => "A billing problem with your Claude account",
        "rate_limit" => "Usage limit reached",
        "invalid_request" => "Claude refused the request",
        "server_error" => "Claude's servers had a problem",
        "max_output_tokens" => "The answer was too long",
        _ => return None,
    })
}

/// The new session, or None when the session ended. find_line is passed to diff_of.
pub fn apply(prev: Option<&Session>, e: &HookEvent, agent: Agent, now: i64, find_line: &dyn Fn(&str, &str) -> u32) -> Option<Session> {
    let mut s = prev.cloned().unwrap_or_else(|| Session { id: e.session_id.clone(), agent, project: agent.name().into(), ..Default::default() });
    s.at = now;
    if let Some(cwd) = e.cwd.as_deref().filter(|c| !c.is_empty()) {
        s.cwd = Some(cwd.into());
        let b = basename(cwd);
        if !b.is_empty() { s.project = b }
    }
    let empty = Json::new();
    let input = e.tool_input.as_ref().unwrap_or(&empty);
    let tool = e.tool_name.as_deref().unwrap_or("");
    match e.hook_event_name.as_str() {
        "SessionStart" => { s.status = Status::Ready; s.detail = "Session started".into(); Some(s) }
        "UserPromptSubmit" => {
            let prompt = e.prompt.clone().unwrap_or_default();
            s.status = Status::Running;
            s.started_at = Some(now);
            s.steps = vec![];
            s.files = vec![];
            (s.diff, s.message, s.ask, s.seen_at, s.suggest, s.replyable) = (None, None, None, None, None, false);
            // a message the app or a helper agent put in the conversation is not your prompt: yours stays on show
            if from_the_app(&prompt) {
                if let Some(p) = s.prompt.as_deref().filter(|p| !p.is_empty()) { s.detail = cut(p, 140) }
            } else {
                s.detail = cut(&prompt, 140);
                s.prompt = Some(prompt);
            }
            Some(s)
        }
        "PreToolUse" => {
            // the turn's closing question with its answers (the Claude app's next-step box): kept for the island, not a step
            if tool == "mcp__ccd_turn__wrap_up" {
                if let Some(suggest) = suggestion_of(input) { s.suggest = Some(suggest) }
                return Some(s);
            }
            if tool.starts_with("mcp__ccd_") { return Some(s) } // the app's own bookkeeping (its task list…): not work to show
            let kind = step_kind(tool);
            let text = describe_tool(tool, input);
            s.steps = add_step(&s.steps, Step { at: now, kind, text: text.clone(), failed: false });
            s.status = Status::Running;
            s.detail = text;
            s.started_at = s.started_at.or(Some(now));
            if kind == StepKind::Edit {
                s.diff = diff_of(tool, input, find_line).or(s.diff.take());
                let file = str_of(input.get("file_path")).filter(|f| !f.is_empty()).or(str_of(input.get("filePath")));
                if let Some(f) = file.filter(|f| !f.is_empty() && !s.files.iter().any(|x| x == f)) { s.files.push(f.into()) }
            }
            Some(s)
        }
        "PostToolUse" => {
            if matches!(s.status, Status::Question | Status::Ready) { s.status = Status::Running }
            s.ask = None;
            Some(s)
        }
        "PostToolUseFailure" => {
            if let Some(last) = s.steps.last_mut() { last.failed = true }
            s.status = Status::Running;
            s.detail = format!("{} failed", e.tool_name.as_deref().unwrap_or("undefined"));
            s.ask = None;
            Some(s)
        }
        "PermissionRequest" => { s.status = Status::Question; s.detail = describe_tool(tool, input); Some(s) }
        "Notification" => {
            if let Some(m) = e.message.as_deref().filter(|m| !m.is_empty()) { s.detail = m.into() }
            Some(s)
        }
        "Stop" => {
            let message = e.last_assistant_message.as_deref().map(str::trim).filter(|m| !m.is_empty()).map(str::to_string);
            // a suggestion waiting for your answer is what the small island shows
            s.detail = if let Some(sg) = &s.suggest { sg.ask.clone() }
                else if let Some(m) = &message { cut(m.split('\n').next().unwrap_or(""), 140) }
                else if let Some(p) = s.prompt.as_deref().filter(|p| !p.is_empty()) { format!("Done: {}", cut(p, 100)) }
                else { "Done".into() };
            s.status = Status::Done;
            s.ask = None;
            s.message = message;
            Some(s)
        }
        "StopFailure" => {
            let code = e.error.as_deref().unwrap_or("");
            s.status = Status::Error;
            s.ask = None;
            s.detail = stop_error(code).map(str::to_string).unwrap_or_else(|| if code.is_empty() { "Stopped with an error".into() } else { code.into() });
            Some(s)
        }
        "SessionEnd" => None,
        _ => Some(s),
    }
}

/// "read 3 · edited 2 · ran 1" for this turn.
pub fn summary(steps: &[Step]) -> String {
    let n = |k: StepKind| steps.iter().filter(|x| x.kind == k).count();
    [("read", n(StepKind::Read)), ("edited", n(StepKind::Edit)), ("ran", n(StepKind::Run)), ("searched", n(StepKind::Search))]
        .iter().filter(|(_, c)| *c > 0).map(|(w, c)| format!("{w} {c}")).collect::<Vec<_>>().join(" · ")
}

/// Tools that run commands or change files: their Allow is not the highlighted, easy answer.
pub fn risky(tool: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| re("(?i)^(Bash|PowerShell|Write|Edit|MultiEdit|NotebookEdit|shell|run_shell_command|write_file|replace)$"));
    R.is_match(tool)
}

/// An answer is highlighted only when the agent itself recommends it.
pub fn recommended(label: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\(recommended\)"));
    R.is_match(label)
}

/// Conversation turns that are not typed by you: a helper agent's report, a background task's notice, the app's events.
fn from_the_app(prompt: &str) -> bool {
    static R: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*<(agent-message|task-notification|system-reminder|side-sessions-event|ci-monitor-event|local-command-stdout|command-name|bash-notification)[\s>]"));
    R.is_match(prompt)
}

/// The next-step question of a turn and its ready answers; None when it asks nothing.
fn suggestion_of(input: &Json) -> Option<Suggest> {
    let ask = str_of(input.get("ask")).map(str::trim).filter(|a| !a.is_empty())?;
    let actions = input.get("actions").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let options = actions.iter().filter_map(|a| {
        let named = match str_of(a.get("action")) {
            Some("commit") => "Commit it",
            Some("create_pr") => "Create a pull request",
            Some("verify") => "Verify it",
            Some("merge") => "Merge it",
            _ => "",
        };
        let o = if named.is_empty() { str_of(a.get("label")).map(str::trim).unwrap_or("") } else { named };
        (!o.is_empty()).then(|| o.to_string())
    }).take(3).collect();
    Some(Suggest { ask: cut(ask, 200), options })
}

/// What Ctrl+Alt+Y / N answers: the newest waiting permission (allow / deny) or plan (approve / keep planning).
/// A question with choices needs you to pick one, so the keys leave it.
pub fn key_answer(sessions: &[Session], yes: bool) -> Option<(String, Answer)> {
    let mut waiting: Vec<&Session> = sessions.iter().filter(|x| x.ask.as_ref().is_some_and(|a| !matches!(a, Ask::Question { .. }))).collect();
    waiting.sort_by_key(|x| std::cmp::Reverse(x.at));
    let s = waiting.first()?;
    let answer = match s.ask.as_ref()? {
        Ask::Plan { .. } => Answer::Plan { approve: yes, feedback: None },
        _ => Answer::Permission { choice: if yes { Choice::Allow } else { Choice::Deny } },
    };
    Some((s.id.clone(), answer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ev(v: Value) -> HookEvent { serde_json::from_value(v).unwrap() }
    fn obj(v: Value) -> Json { v.as_object().unwrap().clone() }
    /// `v` with the extra fields merged in
    fn merged(mut v: Value, extra: Value) -> Value { v.as_object_mut().unwrap().extend(obj(extra)); v }
    fn step(prev: Option<&Session>, v: Value, now: i64, line: u32) -> Option<Session> { apply(prev, &ev(v), Agent::Claude, now, &move |_, _| line) }
    fn one(prev: Option<Session>, v: Value) -> Session { step(prev.as_ref(), v, 1000, 1).unwrap() }

    #[test]
    fn steps_files_diff_and_final_answer_of_a_turn() {
        let base = |name: &str, extra: Value| merged(json!({ "session_id": "a", "cwd": "C:\\code\\shop", "hook_event_name": name }), extra);
        let mut s = step(None, base("UserPromptSubmit", json!({ "prompt": "fix it" })), 1000, 1);
        s = step(s.as_ref(), base("PreToolUse", json!({ "tool_name": "Read", "tool_input": { "file_path": "C:\\code\\shop\\a.js" } })), 1000, 1);
        s = step(s.as_ref(), base("PreToolUse", json!({ "tool_name": "Edit", "tool_input": { "file_path": "C:\\code\\shop\\a.js", "old_string": "x\ny", "new_string": "z" } })), 2000, 7);
        s = step(s.as_ref(), base("PreToolUse", json!({ "tool_name": "Bash", "tool_input": { "command": "npm test" } })), 2000, 1);
        s = step(s.as_ref(), base("PostToolUseFailure", json!({ "tool_name": "Bash" })), 2000, 1);
        let mut s = s.unwrap();
        assert_eq!(s.steps.iter().map(|x| x.kind).collect::<Vec<_>>(), [StepKind::Read, StepKind::Edit, StepKind::Run]);
        assert!(s.steps[2].failed);
        assert_eq!(s.files, ["C:\\code\\shop\\a.js"]);
        assert_eq!(s.diff, Some(Diff { file: "C:\\code\\shop\\a.js".into(), line: 7, removed: vec!["x".into(), "y".into()], added: vec!["z".into()] }));
        assert_eq!(summary(&s.steps), "read 1 · edited 1 · ran 1");
        s = one(Some(s), base("Stop", json!({ "last_assistant_message": "Fixed the bug.\nDetails…" })));
        assert_eq!((s.status, s.message.as_deref(), s.detail.as_str()), (Status::Done, Some("Fixed the bug.\nDetails…"), "Fixed the bug."));
        // the next prompt starts a clean turn
        s = one(Some(s), base("UserPromptSubmit", json!({ "prompt": "next" })));
        assert!(s.steps.is_empty() && s.files.is_empty() && s.message.is_none() && s.diff.is_none());
    }

    #[test]
    fn what_a_session_asks() {
        let a = ask_of(&ev(json!({ "session_id": "x", "hook_event_name": "PermissionRequest", "tool_name": "Bash", "tool_input": { "command": "rm -rf dist" } })));
        assert!(matches!(&a, Ask::Permission { summary, can_always: false, .. } if summary == "Bash: rm -rf dist"));
        let q = ask_of(&ev(json!({ "session_id": "x", "hook_event_name": "PermissionRequest", "tool_name": "AskUserQuestion", "tool_input": { "questions": [{ "question": "Q?", "options": [{ "label": "A", "description": "a" }] }] } })));
        let Ask::Question { questions, .. } = q else { panic!("not a question") };
        assert_eq!(questions, [Question { question: "Q?".into(), header: None, options: vec![QOption { label: "A".into(), description: Some("a".into()) }], multi_select: false }]);
        let p = ask_of(&ev(json!({ "session_id": "x", "hook_event_name": "PermissionRequest", "tool_name": "ExitPlanMode", "tool_input": { "plan": "# P" } })));
        assert!(matches!(p, Ask::Plan { plan, .. } if plan == "# P"));
    }

    #[test]
    fn diffs_of_write_and_multiedit() {
        let f = |_: &str, _: &str| 1;
        assert_eq!(diff_of("Write", &obj(json!({ "file_path": "n.js", "content": "a\nb" })), &f), Some(Diff { file: "n.js".into(), line: 1, removed: vec![], added: vec!["a".into(), "b".into()] }));
        assert_eq!(diff_of("MultiEdit", &obj(json!({ "file_path": "m.js", "edits": [{ "old_string": "o", "new_string": "p" }] })), &f), Some(Diff { file: "m.js".into(), line: 1, removed: vec!["o".into()], added: vec!["p".into()] }));
        assert_eq!(diff_of("Read", &obj(json!({ "file_path": "r.js" })), &f), None);
    }

    #[test]
    fn a_turn_goes_running_question_done_gone() {
        let base = |name: &str, extra: Value| merged(json!({ "session_id": "a", "cwd": "C:\\code\\shop", "hook_event_name": name }), extra);
        let mut s = one(None, base("UserPromptSubmit", json!({ "prompt": "fix the cart" })));
        assert_eq!((s.status, s.project.as_str()), (Status::Running, "shop"));
        s = one(Some(s), base("PreToolUse", json!({ "tool_name": "Edit", "tool_input": { "file_path": "C:\\code\\shop\\cart.js" } })));
        assert_eq!(s.detail, "Edit cart.js");
        s = one(Some(s), base("PermissionRequest", json!({ "tool_name": "Bash", "tool_input": { "command": "npm i" } })));
        assert_eq!((s.status, s.detail.as_str()), (Status::Question, "Bash: npm i"));
        s = one(Some(s), base("Stop", json!({})));
        assert_eq!((s.status, s.detail.as_str()), (Status::Done, "Done: fix the cart"));
        assert!(step(Some(&s), base("SessionEnd", json!({})), 1, 1).is_none());
    }

    #[test]
    fn a_session_first_seen_without_cwd_gets_its_project_later() {
        let mut s = one(None, json!({ "session_id": "b", "hook_event_name": "PostToolUse" }));
        assert_eq!(s.project, "Claude Code");
        s = one(Some(s), json!({ "session_id": "b", "cwd": "/home/me/blog", "hook_event_name": "Stop" }));
        assert_eq!(s.project, "blog");
    }

    #[test]
    fn the_next_step_question_becomes_a_suggestion_and_app_bookkeeping_is_no_step() {
        let x = |v: Value| merged(json!({ "session_id": "x" }), v);
        let mut s = one(None, x(json!({ "hook_event_name": "UserPromptSubmit", "prompt": "make a release" })));
        s = one(Some(s), x(json!({ "hook_event_name": "PreToolUse", "tool_name": "mcp__ccd_turn__update_plan", "tool_input": { "advance": true } })));
        assert!(s.steps.is_empty());
        s = one(Some(s), x(json!({ "hook_event_name": "PreToolUse", "tool_name": "mcp__ccd_turn__wrap_up",
            "tool_input": { "recap": "Built it.", "ask": "Release this as 0.3.0?", "actions": [{ "label": "Yes, release 0.3.0" }, { "label": "Not yet" }, { "action": "commit" }] } })));
        let want = Suggest { ask: "Release this as 0.3.0?".into(), options: vec!["Yes, release 0.3.0".into(), "Not yet".into(), "Commit it".into()] };
        assert_eq!(s.suggest, Some(want.clone()));
        assert!(s.steps.is_empty());
        s = one(Some(s), x(json!({ "hook_event_name": "Stop", "last_assistant_message": "All done." })));
        assert_eq!((s.detail.as_str(), s.message.as_deref()), ("Release this as 0.3.0?", Some("All done.")));
        // a recap without a question suggests nothing
        let r = one(Some(s.clone()), x(json!({ "hook_event_name": "PreToolUse", "tool_name": "mcp__ccd_turn__wrap_up", "tool_input": { "recap": "Done." } })));
        assert_eq!(r.suggest, Some(want));
        // the next prompt starts clean
        assert!(one(Some(s), x(json!({ "hook_event_name": "UserPromptSubmit", "prompt": "Yes, release 0.3.0" }))).suggest.is_none());
    }

    #[test]
    fn a_helper_agents_report_does_not_replace_your_prompt() {
        let x = |v: Value| merged(json!({ "session_id": "x", "hook_event_name": "UserPromptSubmit" }), v);
        let mut s = one(None, x(json!({ "prompt": "review the UX" })));
        s = one(Some(s), x(json!({ "prompt": "<agent-message from=\"a1\">[Subagent hand-back] …" })));
        assert_eq!((s.prompt.as_deref(), s.status), (Some("review the UX"), Status::Running));
        s = one(Some(s), x(json!({ "prompt": "<task-notification>\n<task-id>b9</task-id>" })));
        assert_eq!(s.prompt.as_deref(), Some("review the UX"));
        assert_eq!(one(Some(s), x(json!({ "prompt": "a <b>real</b> prompt" }))).prompt.as_deref(), Some("a <b>real</b> prompt"));
    }

    #[test]
    fn providers_are_read_from_model_names() {
        assert_eq!(provider_of(Some("deepseek-chat")).as_deref(), Some("DeepSeek"));
        assert_eq!(provider_of(Some("deepseek/deepseek-reasoner")).as_deref(), Some("DeepSeek"));
        assert_eq!(provider_of(Some("openrouter/x/y")).as_deref(), Some("openrouter"));
        assert_eq!(provider_of(Some("Opus 5.5")), None);
    }

    #[test]
    fn ctrl_alt_y_n_answer_the_newest_permission_or_plan_never_a_question() {
        let base = |id: &str, at: i64, ask: Ask| Session { id: id.into(), at, status: Status::Question, ask: Some(ask), ..Default::default() };
        let permission = base("old", 1, Ask::Permission { tool: "Bash".into(), summary: "Bash: npm test".into(), input: Json::new(), can_always: true });
        let plan = base("new", 2, Ask::Plan { input: Json::new(), plan: "x".into() });
        let question = base("newest", 3, Ask::Question { input: Json::new(), questions: vec![] });
        assert_eq!(key_answer(&[permission.clone(), plan, question.clone()], true), Some(("new".into(), Answer::Plan { approve: true, feedback: None })));
        assert_eq!(key_answer(&[permission, question.clone()], false), Some(("old".into(), Answer::Permission { choice: Choice::Deny })));
        assert_eq!(key_answer(&[question], true), None);
        assert_eq!(key_answer(&[], true), None);
    }
}
