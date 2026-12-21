//! The hub's JSON types. `extra` keeps fields this version doesn't know.
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

/// Times are whole milliseconds, but old files may hold fractions.
fn ms<'de, D: Deserializer<'de>>(d: D) -> Result<i64, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.unwrap_or(0.0) as i64)
}
fn opt_ms<'de, D: Deserializer<'de>>(d: D) -> Result<Option<i64>, D::Error> {
    Ok(Option::<f64>::deserialize(d)?.map(|x| x as i64))
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub status: String,
    #[serde(default, deserialize_with = "ms")]
    pub started_at: i64,
    #[serde(default, deserialize_with = "opt_ms", skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// the sub-agent's step this one was taken by
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// kept working in the background after the call returned
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub background: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct QOption {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Question {
    pub question: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub header: Option<String>,
    #[serde(default)]
    pub options: Vec<QOption>,
    #[serde(default)]
    pub multi: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FileRef {
    pub root: String,
    pub path: String,
    pub name: String,
    pub size: u64,
    pub mtime: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessage {
    pub id: String,
    pub role: String,
    #[serde(default)]
    pub text: String,
    #[serde(default, deserialize_with = "ms")]
    pub at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<Vec<Step>>,
    #[serde(default, deserialize_with = "opt_ms", skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<FileRef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub questions: Option<Vec<Question>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered: Option<bool>,
    /// "plan": the agent only made a plan
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// model and token use of this turn: { model, context, window, output }
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Conversation {
    #[serde(default)]
    pub messages: Vec<ChatMessage>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub options: ChatOptions,
    /// the session belongs to another chat too: the next turn continues a copy of it
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fork: bool,
    /// messages waiting for the agent to finish
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<Queued>,
    /// a run stopped by a rate limit, kept to continue when the limit resets
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<PendingRun>,
    /// of a background task or an earlier chat
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// the agent's latest to-do list in this chat
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub todos: Vec<Todo>,
}

/// Work that waits for an agent's limit to reset.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct PendingRun {
    /// the reply message that will receive the answer
    pub reply: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub files: Vec<FileRef>,
    #[serde(default)]
    pub plan: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Queued {
    pub id: String,
    pub text: String,
    #[serde(default)]
    pub files: Vec<FileRef>,
    /// already handed to the agent's session, which reads it at its next step
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sent: bool,
}

/// One item of the agent's to-do list (Claude's TodoWrite and the like).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Todo {
    pub content: String,
    /// pending, in_progress or completed
    pub status: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub active_form: String,
}

/// How the agent works in one chat; empty means the agent's own setting.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ChatOptions {
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub effort: String,
    /// "plan" or empty
    #[serde(default)]
    pub mode: String,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub message_id: String,
    pub started_at: i64,
    pub phase: &'static str,
    pub label: String,
    pub kind: Option<String>,
    pub step_started_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct AgentConfig {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub model: String,
    pub enabled: bool,
    pub connected: bool,
    pub connect_info: String,
    #[serde(default, deserialize_with = "opt_ms")]
    pub last_check: Option<i64>,
    #[serde(default, deserialize_with = "opt_ms")]
    pub limited_until: Option<i64>,
    pub apps: Vec<String>,
    pub connectors: Vec<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub slug: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub repo_url: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default, deserialize_with = "ms")]
    pub created_at: i64,
    #[serde(default, deserialize_with = "ms")]
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub personal: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
