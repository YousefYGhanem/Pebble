// Agent sessions, without I/O: one hook event in, the updated session out (app/shared/state.ts), and the shapes the hub,
// the island and the history share (app/shared/ipc.ts). Every agent's events are first turned into Claude Code's hook
// shape (HookEvent) by normalize.rs; that is the one model. JSON field names match the Electron app's (camelCase), so
// history and imports read the same files.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub mod history;
pub mod normalize;
pub mod reduce;
pub mod today;

pub use reduce::{apply, ask_of, basename, diff_of, key_answer, provider_of, recommended, risky, summary};

pub type Json = Map<String, Value>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Status { #[default] Ready, Running, Question, Done, Error }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Agent { #[default] Claude, Codex, Gemini, Cursor, Opencode, Dsh, Cli, Web }

impl Agent {
    /// How the island calls it (AGENT_NAMES).
    pub fn name(self) -> &'static str {
        match self {
            Agent::Claude => "Claude Code", Agent::Codex => "Codex", Agent::Gemini => "Gemini", Agent::Cursor => "Cursor",
            Agent::Opencode => "OpenCode", Agent::Dsh => "DeepSeek Harness", Agent::Cli => "Script", Agent::Web => "Chat",
        }
    }
    /// "claude", "codex"… (the ?agent= of /hook)
    pub fn id(self) -> &'static str {
        match self {
            Agent::Claude => "claude", Agent::Codex => "codex", Agent::Gemini => "gemini", Agent::Cursor => "cursor",
            Agent::Opencode => "opencode", Agent::Dsh => "dsh", Agent::Cli => "cli", Agent::Web => "web",
        }
    }
    pub fn from_id(s: &str) -> Option<Agent> {
        [Agent::Claude, Agent::Codex, Agent::Gemini, Agent::Cursor, Agent::Opencode, Agent::Dsh, Agent::Cli, Agent::Web].into_iter().find(|a| a.id() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepKind { Read, Edit, Run, Search, Web, Task, Other }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub at: i64,
    pub kind: StepKind,
    pub text: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
}

/// The code an agent changes right now: lines out (red) and in (green).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Diff { pub file: String, pub line: u32, pub removed: Vec<String>, pub added: Vec<String> }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QOption {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub question: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    pub options: Vec<QOption>,
    #[serde(default)]
    pub multi_select: bool,
}

/// What a session waits for you to decide.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Ask {
    #[serde(rename_all = "camelCase")]
    Permission { tool: String, summary: String, input: Json, can_always: bool },
    Question { input: Json, questions: Vec<Question> },
    Plan { input: Json, plan: String },
}

/// Your decision on what a session asks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Answer {
    Permission { choice: Choice },
    /// question text → the label(s) picked (several joined with ", ") or your own words
    Question { answers: std::collections::BTreeMap<String, String> },
    Plan { approve: bool, #[serde(default, skip_serializing_if = "Option::is_none")] feedback: Option<String> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice { Allow, Always, Deny }

/// The turn's closing question with ready answers (the Claude app's next-step box): a click replies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Suggest { pub ask: String, pub options: Vec<String> }

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Session {
    pub id: String,
    pub agent: Agent,
    pub project: String,
    #[serde(skip_serializing_if = "Option::is_none")] pub cwd: Option<String>,
    pub status: Status,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")] pub prompt: Option<String>,
    /// last change, ms since 1970
    pub at: i64,
    /// when it finished or stopped (error, usage limit): set by the island, which lets that go quiet after a while
    #[serde(skip_serializing_if = "Option::is_none")] pub stopped_at: Option<i64>,
    /// when the current turn started (the live timer)
    #[serde(skip_serializing_if = "Option::is_none")] pub started_at: Option<i64>,
    /// this turn's steps, newest last (at most 40)
    pub steps: Vec<Step>,
    /// files edited this turn
    pub files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub diff: Option<Diff>,
    /// the agent's final answer of the turn
    #[serde(skip_serializing_if = "Option::is_none")] pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub model: Option<String>,
    /// context window used, 0–100
    #[serde(skip_serializing_if = "Option::is_none")] pub context: Option<f64>,
    /// a decision held open in the hub (the agent waits)
    #[serde(skip_serializing_if = "Option::is_none")] pub ask: Option<Ask>,
    /// a reply hook waits: you can answer the agent from the island after it stopped
    pub replyable: bool,
    #[serde(skip_serializing_if = "Option::is_none")] pub suggest: Option<Suggest>,
    /// the window (terminal, VS Code) that runs this session, for "jump to terminal"
    #[serde(skip_serializing_if = "Option::is_none")] pub window_pid: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")] pub window_handle: Option<i64>,
    /// its program (Code, Cursor, WindowsTerminal…)
    #[serde(skip_serializing_if = "Option::is_none")] pub window_process: Option<String>,
    /// a Claude Code background session: no terminal; `claude attach` opens it in one
    pub background: bool,
    /// the agent's process and its parents (one of them is the terminal tab's shell)
    #[serde(skip_serializing_if = "Option::is_none")] pub pid_chain: Option<Vec<u32>>,
    /// the model runs somewhere else than the agent's own company (Claude Code on DeepSeek)
    #[serde(skip_serializing_if = "Option::is_none")] pub provider: Option<String>,
    /// when you looked at it (done stays until seen, then fades)
    #[serde(skip_serializing_if = "Option::is_none")] pub seen_at: Option<i64>,
}

/// An agent hook event, in Claude Code's shape (snake_case, as the agents send it).
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HookEvent {
    pub session_id: String,
    pub hook_event_name: String,
    #[serde(skip_serializing_if = "Option::is_none")] pub cwd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub prompt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub tool_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub tool_input: Option<Json>,
    #[serde(skip_serializing_if = "Option::is_none")] pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub last_assistant_message: Option<String>,
    /// Claude Code's PermissionRequest: present when "always allow" is possible
    #[serde(skip_serializing_if = "Option::is_none")] pub permission_suggestions: Option<Vec<Value>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window { pub used: f64, /** ms since 1970 */ pub resets_at: i64 }

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spend {
    pub used: f64,
    pub resets_at: i64,
    #[serde(skip_serializing_if = "Option::is_none")] pub usd: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub limit_usd: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtraWindow { pub name: String, pub used: f64, pub resets_at: i64 }

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Tokens { pub session: u64, pub week: u64 }

/// A CLI's usage, account-wide: plan windows (Claude Code, Codex) or tokens (pay as you go: DeepSeek Harness).
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Usage {
    #[serde(skip_serializing_if = "Option::is_none")] pub five_hour: Option<Window>,
    #[serde(skip_serializing_if = "Option::is_none")] pub seven_day: Option<Window>,
    #[serde(skip_serializing_if = "Option::is_none")] pub spend: Option<Spend>,
    /// other weekly limits (Opus, Sonnet…), from Anthropic's plan usage
    #[serde(skip_serializing_if = "Vec::is_empty")] pub extra: Vec<ExtraWindow>,
    /// "expired": the sign-in on this PC expired
    #[serde(skip_serializing_if = "Option::is_none")] pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub tokens: Option<Tokens>,
    #[serde(skip_serializing_if = "Option::is_none")] pub at: Option<i64>,
}

impl Usage {
    /// The fields `newer` knows replace this one's (the hub's merge: `{...prev, ...known}`).
    pub fn merged(&self, newer: &Usage) -> Usage {
        Usage {
            five_hour: newer.five_hour.or(self.five_hour),
            seven_day: newer.seven_day.or(self.seven_day),
            spend: newer.spend.or(self.spend),
            extra: if newer.extra.is_empty() { self.extra.clone() } else { newer.extra.clone() },
            note: newer.note.clone().or(self.note.clone()),
            tokens: newer.tokens.or(self.tokens),
            at: newer.at.or(self.at),
        }
    }
}

/// One finished turn, kept on this PC (the last 40).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HistoryItem {
    pub at: i64,
    pub agent: Agent,
    pub project: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub cwd: Option<String>,
    pub prompt: String,
    pub result: String,
    pub files: u32,
    pub seconds: u32,
}
