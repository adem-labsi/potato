//! The hub: agent setup (shared, admin-managed), each user's chats, running turns and agent-to-agent messages.
//!
//! Everything lives behind one mutex that is never held across an await. Live events are sent while holding it,
//! so a stream can take a snapshot and know exactly which events came before it.
use crate::artcraft::{self, APPS};
use crate::claude;
use crate::config::{cfg, var};
use crate::connectors;
use crate::connectors_list::CONNECTORS;
use crate::files::{self, scratch_for, user_dir, Viewer};
use crate::js::*;
use crate::proc::Env;
use crate::projects::{self, PERSONAL_ID};
use crate::runners::{self, RunResult, Sink, ToolEv};
use crate::skills;
use crate::steps::{clip, clip_output, describe_call, is_question_tool, parse_questions};
use crate::types::*;
use crate::users;
use indexmap::IndexMap;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::broadcast::{self, error::TryRecvError};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const MAX_MESSAGES: usize = 500;
/// Commands' parameters and output are kept for this many recent messages per chat; older ones keep their labels.
const DETAILED_MESSAGES: usize = 20;
const MAX_STEPS: usize = 400;
const JOB_MS: i64 = 2 * 3_600_000;
const SECRET_KEYS: [&str; 2] = ["CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_API_KEY"];
const NO_AGENT: &str = "No available agent: an admin must enable and connect one, or wait for limits to reset.";

/// By agent id for the personal chats (as before projects), by `<project id>/<agent id>` for a project's.
type Chats = IndexMap<String, Conversation>;
/// (user, project, agent): an agent can work in several projects at once
type Key = (String, String, String);

fn chat_key(project: &str, agent: &str) -> String {
    if project == PERSONAL_ID { agent.into() } else { format!("{project}/{agent}") }
}
/// A background task works as `<agent>~<task>`: its own chat and run, with the agent's setup.
fn base(id: &str) -> &str {
    id.split('~').next().unwrap_or(id)
}
fn is_task(id: &str) -> bool {
    id.contains('~')
}
const MAX_TASKS: usize = 5;
const MAX_QUEUE: usize = 20;

fn key(user: &str, project: &str, agent: &str) -> Key {
    (user.into(), project.into(), agent.into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Persisted {
    agents: IndexMap<String, AgentConfig>,
    order: Vec<String>,
    /// every request is led by the first agent, which splits it among all available agents
    team_mode: bool,
    /// shared MCP servers available to every agent (ArtCraft app ids + connector ids)
    apps: Vec<String>,
    connectors: Vec<String>,
}

/// How an agent takes part in a turn.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Lead,
    Member,
}

/// Context of a running turn, looked up from the agent's per-run token.
#[derive(Clone)]
pub struct RunContext {
    user: String,
    agent: String,
    project: String,
    role: Role,
    /// the message being written, where questions to the user appear
    reply: String,
}

impl RunContext {
    /// the user the run works for
    pub fn user(&self) -> &str {
        &self.user
    }
}

struct Running {
    act: Activity,
    /// ids of the steps in progress, oldest first
    steps: Vec<String>,
}

struct Job {
    user: String,
    done: bool,
    reply: Option<String>,
    error: Option<String>,
    at: i64,
}

#[derive(Clone)]
pub enum Event {
    /// rebuild the state
    Changed,
    /// a ready-made HubEvent
    Live(Arc<str>),
}
/// `user` set → only that user's streams; unset → everyone (they rebuild their own view).
#[derive(Clone)]
pub struct Envelope {
    user: Option<String>,
    pub ev: Event,
}
impl Envelope {
    pub fn is_for(&self, user: &str) -> bool {
        self.user.as_deref().is_none_or(|u| u == user)
    }
}

struct Inner {
    data: Persisted,
    secrets: Map<String, Value>,
    chats: HashMap<String, Chats>,
    dirty_users: HashSet<String>,
    state_dirty: bool,
    busy: HashSet<Key>,
    running: HashMap<Key, Running>,
    controllers: HashMap<Key, CancellationToken>,
    /// per-run tokens handed to agents for `agent-hub send/list`
    run_tokens: HashMap<String, RunContext>,
    /// runs moved to the background: reply id → where it is now
    moved: HashMap<String, Key>,
    /// chats whose run was interrupted to send the next queued message
    forced: HashSet<Key>,
    /// runs paused after their active tool calls finished so a queued message can go next
    steering: HashSet<Key>,
    jobs: HashMap<String, Job>,
    /// the CLI process of each run or Claude session, for its renders and other programs
    pids: HashMap<Key, Arc<AtomicU32>>,
    /// a Claude session's token for `agent-hub`, kept for its later turns
    tokens: HashMap<Key, String>,
    /// messages of the hub's own to a session (not the user's words)
    notes: HashSet<String>,
    /// Claude chats whose session is starting: a message for them waits for it instead of ending the run
    opening: HashMap<Key, bool>,
    /// what was last reported about each chat's running programs
    procs: HashMap<Key, String>,
}

/// The name of a chat's Claude session.
fn slot(k: &Key) -> String {
    format!("{}\n{}\n{}", k.0, k.1, k.2)
}
fn live_session(k: &Key) -> Option<Arc<claude::Session>> {
    claude::session(&slot(k))
}

pub struct Hub {
    inner: Mutex<Inner>,
    events: broadcast::Sender<Envelope>,
    save: Notify,
    /// one writer at a time
    saving: Mutex<()>,
}

static HUB: OnceLock<Hub> = OnceLock::new();
pub fn hub() -> &'static Hub {
    HUB.get_or_init(Hub::load)
}

// ---------------------------------------------------------------- loading
fn state_file() -> PathBuf {
    cfg().data.join("state.json")
}
fn chats_dir() -> PathBuf {
    cfg().data.join("chats")
}
/// Parsed JSON object; an unreadable file is kept aside instead of being overwritten later.
fn read_obj(file: &Path) -> Map<String, Value> {
    let Ok(s) = fs::read_to_string(file) else { return Map::new() };
    parse_json(&s).unwrap_or_else(|| {
        keep_aside(file);
        Map::new()
    })
}
fn keep_aside(file: &Path) {
    let mut bad = file.as_os_str().to_owned();
    bad.push(".bad");
    eprintln!("{} is damaged; the original is kept as {}", file.display(), Path::new(&bad).display());
    let _ = fs::copy(file, bad);
}

/// One chat; false when something in it could not be read.
fn parse_conversation(v: &Value) -> (Conversation, bool) {
    let mut clean = v.is_object();
    let mut c = Conversation {
        session_id: v["sessionId"].as_str().map(Into::into),
        options: serde_json::from_value(v["options"].clone()).unwrap_or_default(),
        fork: truthy(&v["fork"]),
        queue: serde_json::from_value(v["queue"].clone()).unwrap_or_default(),
        resume: serde_json::from_value(v["resume"].clone()).ok().filter(|_| v["resume"].is_object()),
        title: v["title"].as_str().map(Into::into),
        todos: serde_json::from_value(v["todos"].clone()).unwrap_or_default(),
        ..Default::default()
    };
    // a session that took them is gone after a restart: they wait again
    c.queue.iter_mut().for_each(|q| q.sent = false);
    for m in v["messages"].as_array().into_iter().flatten() {
        match ChatMessage::deserialize_value(m) {
            Some(mut m) => {
                if m.pending == Some(true) {
                    m.pending = Some(false);
                    if m.text.is_empty() {
                        m.text = "(interrupted)".into();
                    }
                }
                for s in m.steps.iter_mut().flatten().filter(|s| s.status == "running") {
                    s.status = "error".into();
                }
                c.messages.push(m);
            }
            None => clean = false,
        }
    }
    (c, clean)
}
impl ChatMessage {
    fn deserialize_value(v: &Value) -> Option<Self> {
        serde_json::from_value(v.clone()).ok()
    }
}

fn load_chats(user: &str) -> Chats {
    let file = chats_dir().join(format!("{user}.json"));
    let mut clean = true;
    let chats = read_obj(&file)
        .iter()
        .map(|(k, v)| {
            let (c, ok) = parse_conversation(v);
            clean &= ok;
            (k.clone(), c)
        })
        .collect();
    if !clean {
        keep_aside(&file);
    }
    chats
}

fn default_agents() -> Vec<AgentConfig> {
    let opencode = var("OPENCODE_MODEL").unwrap_or_else(|| "opencode/deepseek-v4.1-flash-free".into());
    let freebuff = var("FREEBUFF_MODEL").unwrap_or_else(|| "deepseek/deepseek-v4-flash-fast".into());
    [
        ("claude", "claude", "Claude Code", String::new()),
        ("deepseek", "opencode", "OpenCode · DeepSeek (free)", opencode),
        ("freebuff", "freebuff", "Freebuff", freebuff),
    ]
    .into_iter()
    .map(|(id, kind, name, model)| AgentConfig {
        id: id.into(),
        kind: kind.into(),
        name: name.into(),
        model,
        enabled: false,
        connected: false,
        connect_info: "Not checked yet".into(),
        last_check: None,
        limited_until: None,
        apps: vec![],
        connectors: vec![],
        extra: Map::new(),
    })
    .collect()
}

/// More Claude accounts: agents `claude-2`, `claude-3`… of the kind claude, each signed in to an account of its
/// own. They take part like any agent: in team mode the lead shares the work out among them, and one that hits
/// its limit hands the chat to the next.
fn is_claude_account(id: &str) -> bool {
    id.strip_prefix("claude-").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}
fn claude_account(id: &str) -> AgentConfig {
    let n = id.trim_start_matches("claude-");
    AgentConfig {
        id: id.into(),
        kind: "claude".into(),
        name: format!("Claude Code · account {n}"),
        model: String::new(),
        enabled: false,
        connected: false,
        connect_info: "Not signed in yet".into(),
        last_check: None,
        limited_until: None,
        apps: vec![],
        connectors: vec![],
        extra: Map::new(),
    }
}
/// Where Claude Code keeps an account's sign-in, settings and sessions. The first account uses the CLI's
/// usual folder; the others a folder each inside it, so they live in the same volume.
pub fn claude_dir(id: &str) -> Option<PathBuf> {
    if !is_claude_account(id) {
        return None;
    }
    let home = PathBuf::from(var("HOME").unwrap_or_else(|| "/".into()));
    let main = var("CLAUDE_CONFIG_DIR").map_or_else(|| home.join(".claude"), PathBuf::from);
    Some(main.join("accounts").join(id))
}

/// Saved settings over the defaults, without the chat fields of the single-user version.
fn merge_agent(def: AgentConfig, saved: &Value) -> AgentConfig {
    let mut v = serde_json::to_value(&def).unwrap_or_default();
    for (k, x) in saved.as_object().into_iter().flatten() {
        let fixed = ["messages", "sessionId", "busy", "activity", "id", "kind", "apps", "connectors"].contains(&k.as_str());
        if !fixed && !x.is_null() {
            v[k] = x.clone();
        }
    }
    serde_json::from_value(v).unwrap_or(def)
}

/// Known ids only, without duplicates.
fn known(ids: &Value, all: Vec<&'static str>) -> Option<Vec<String>> {
    let mut out: Vec<String> = vec![];
    for id in ids.as_array()?.iter().map(js_str) {
        if all.contains(&id.as_str()) && !out.contains(&id) {
            out.push(id);
        }
    }
    Some(out)
}
fn app_ids() -> Vec<&'static str> {
    APPS.iter().map(|a| a.id).collect()
}
fn connector_ids() -> Vec<&'static str> {
    CONNECTORS.iter().map(|c| c.id).collect()
}

// ---------------------------------------------------------------- state behind the lock
impl Inner {
    fn chats_of(&mut self, user: &str) -> &mut Chats {
        self.chats.entry(user.into()).or_insert_with(|| load_chats(user))
    }
    fn conv(&mut self, user: &str, project: &str, agent: &str) -> &mut Conversation {
        self.chats_of(user).entry(chat_key(project, agent)).or_default()
    }
    /// A message of a loaded chat (it may be gone if its user was deleted).
    fn message(&mut self, k: &Key, id: &str) -> Option<&mut ChatMessage> {
        find_message(&mut self.chats, k, id)
    }
    fn agent(&self, id: &str) -> Res<&AgentConfig> {
        self.data.agents.get(base(id)).ok_or_else(|| format!("Unknown agent {id}"))
    }
    fn agent_mut(&mut self, id: &str) -> Res<&mut AgentConfig> {
        self.data.agents.get_mut(id).ok_or_else(|| format!("Unknown agent {id}"))
    }
    fn active_id(&self, exclude: &HashSet<String>) -> Option<String> {
        self.data.order.iter().find(|id| !exclude.contains(*id) && self.data.agents.get(*id).is_some_and(available)).cloned()
    }
    fn others(&self, id: &str) -> Vec<&AgentConfig> {
        self.data.order.iter().filter(|o| *o != id).filter_map(|o| self.data.agents.get(o)).collect()
    }

    fn push(&mut self, k: &Key, role: &str, text: &str, pending: bool) -> &mut ChatMessage {
        let c = self.conv(&k.0, &k.1, &k.2);
        c.messages.push(ChatMessage {
            id: Uuid::new_v4().to_string(),
            role: role.into(),
            text: text.into(),
            at: now_ms(),
            pending: Some(pending),
            ..Default::default()
        });
        let over = c.messages.len().saturating_sub(MAX_MESSAGES);
        c.messages.drain(..over);
        let old = c.messages.len().saturating_sub(DETAILED_MESSAGES);
        for s in c.messages[..old].iter_mut().flat_map(|m| m.steps.iter_mut().flatten()).filter(|s| !["thought", "agent", "relay"].contains(&s.kind.as_str())) {
            s.input = None;
            s.output = None;
        }
        c.messages.last_mut().expect("just pushed")
    }

    /// Where a run is now: the user may have moved it to the background.
    fn place(&self, k: &Key, reply: &str) -> Key {
        self.moved.get(reply).unwrap_or(k).clone()
    }

    /// Reserve the agent and add the request with an empty reply; returns the reply's id.
    fn claim(&mut self, k: &Key, text: &str, files: &[FileRef], from: Option<String>) -> String {
        self.busy.insert(k.clone());
        let m = self.push(k, "user", text, false);
        m.from = from;
        if !files.is_empty() {
            m.files = Some(files.to_vec());
        }
        self.push(k, "assistant", "", true).id.clone()
    }

    /// Write the outcome of a run onto its reply message.
    fn finish(&mut self, k: &Key, reply: &str, r: &RunResult) {
        if let (Some(s), true) = (&r.session_id, self.chats.contains_key(&k.0)) {
            let c = self.conv(&k.0, &k.1, &k.2);
            c.fork &= c.session_id.as_ref() == Some(s);
            c.session_id = Some(s.clone());
        }
        let Some(m) = self.message(k, reply) else { return };
        m.pending = Some(false);
        m.run = r.usage.clone();
        if r.killed.is_some() {
            m.role = if r.text.is_empty() { "system" } else { "assistant" }.into();
            m.text = if r.text.is_empty() { "(no reply)".into() } else { r.text.clone() };
            m.note = r.error.clone();
        } else if r.ok {
            let asked = m.questions.as_ref().is_some_and(|q| !q.is_empty());
            m.text = if r.text.is_empty() && !asked { "(empty reply)".into() } else { r.text.clone() };
        } else if !r.limited {
            m.role = "error".into();
            m.text = format!("{}{}", before(&r.text), r.error.as_deref().filter(|e| !e.is_empty()).unwrap_or("Unknown error"));
        }
    }

    /// Park an agent that hit its limit.
    fn park(&mut self, agent: &str, r: &RunResult) -> i64 {
        let until = r.reset_at.filter(|t| *t > now_ms()).unwrap_or_else(|| now_ms() + cfg().cooldown_ms);
        if let Some(a) = self.data.agents.get_mut(base(agent)) {
            a.limited_until = Some(until);
        }
        until
    }
}

fn find_message<'a>(chats: &'a mut HashMap<String, Chats>, k: &Key, id: &str) -> Option<&'a mut ChatMessage> {
    chats.get_mut(&k.0)?.get_mut(&chat_key(&k.1, &k.2))?.messages.iter_mut().rev().find(|m| m.id == id)
}
/// How a message is delivered to an agent that may be busy.
#[derive(Clone, Copy, PartialEq)]
pub enum Delivery {
    /// refused while the agent is busy
    Now,
    /// waits until the agent is done
    Queue,
    /// interrupts the agent
    Force,
    /// runs next to the chat, with what was said there so far
    Background,
}

/// Freebuff keeps one conversation per folder, so two runs would mix.
fn no_freebuff(a: &AgentConfig) -> Res<()> {
    if a.kind == "freebuff" { Err(format!("{} can't run tasks in the background.", a.name)) } else { Ok(()) }
}

fn history_dir(user: &str, project: &str) -> PathBuf {
    cfg().data.join("history").join(user).join(project)
}
fn past_file(user: &str, project: &str, agent: &str, chat: &str) -> Res<PathBuf> {
    let id = Uuid::parse_str(chat).map_err(|_| "That chat is no longer there.")?;
    Ok(history_dir(user, project).join(agent).join(format!("{id}.json")))
}
/// Keep a chat that leaves the screen. Empty ones are not worth keeping.
fn archive(user: &str, project: &str, agent: &str, c: &Conversation) -> Res<()> {
    if c.messages.is_empty() {
        return Ok(());
    }
    let mut c = c.clone();
    c.resume = None;
    if c.title.is_none() {
        let first = c.messages.iter().find(|m| m.role == "user" && m.from.is_none()).or(c.messages.first());
        c.title = first.map(|m| title_of(&m.text));
    }
    let dir = history_dir(user, project).join(agent);
    fs::create_dir_all(&dir)
        .and_then(|_| write_atomic(&dir.join(format!("{}.json", Uuid::new_v4())), &pretty(&c), 0o644))
        .map_err(|e| format!("The chat could not be kept, so nothing was changed: {e}"))
}
/// A message as the agent gets it: with the paths of the attached files.
fn prompt_of(user: &str, text: &str, files: &[FileRef]) -> String {
    if files.is_empty() {
        return text.to_string();
    }
    let home = user_dir(user);
    let list: Vec<String> = files.iter().map(|f| format!("- {}/{}", home.display(), f.path)).collect();
    format!("{text}\n\nAttached files:\n{}", list.join("\n"))
}
/// First line of a message, shortened.
fn title_of(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("Chat");
    let short = head16(line, 80);
    if short.len() < line.len() { format!("{}…", short.trim_end()) } else { short.into() }
}
/// `/name rest` for agents without slash commands of their own: point them at the shared skill.
fn use_skill(prompt: &str) -> String {
    let Some(cmd) = prompt.strip_prefix('/') else { return prompt.into() };
    let (name, rest) = cmd.split_once(char::is_whitespace).unwrap_or((cmd, ""));
    if !skills::names().iter().any(|n| n == name) {
        return prompt.into();
    }
    let file = cfg().skills.join(name).join("SKILL.md");
    format!("Use the shared skill \"{name}\": read {} first and follow it.\n\n{}", file.display(), rest.trim())
}

fn available(a: &AgentConfig) -> bool {
    a.enabled && a.connected && a.limited_until.is_none_or(|t| t <= now_ms())
}
fn before(text: &str) -> String {
    if text.is_empty() { String::new() } else { format!("{text}\n\n") }
}
/// The selected project; chats are only reachable through it.
fn selected(user: &str) -> Res<Project> {
    projects::active(user).ok_or_else(|| "Select a project first".into())
}

impl Hub {
    fn load() -> Hub {
        let _ = fs::create_dir_all(chats_dir());
        let saved = Value::Object(read_obj(&state_file()));
        let mut agents = IndexMap::new();
        let mut legacy = Chats::new();
        for def in default_agents() {
            let s = &saved["agents"][&def.id];
            // chats from the single-user version move to the admin account
            if s["messages"].as_array().is_some_and(|m| !m.is_empty()) {
                legacy.insert(def.id.clone(), parse_conversation(s).0);
            }
            agents.insert(def.id.clone(), merge_agent(def, s));
        }
        for (id, s) in saved["agents"].as_object().into_iter().flatten() {
            if is_claude_account(id) && !agents.contains_key(id) {
                agents.insert(id.clone(), merge_agent(claude_account(id), s));
            }
        }
        let all = |v: Vec<&str>| v.into_iter().map(String::from).collect::<Vec<_>>();
        let apps = known(&saved["apps"], app_ids()).unwrap_or_else(|| all(app_ids()));
        let connectors = known(&saved["connectors"], connector_ids()).unwrap_or_else(|| all(connector_ids()));
        for a in agents.values_mut() {
            a.apps = apps.clone();
            a.connectors = connectors.clone();
        }
        let team_mode = saved["teamMode"].as_bool().unwrap_or(true);
        let order = full_order(&agents, saved["order"].as_array().into_iter().flatten().map(js_str));
        let h = Hub {
            inner: Mutex::new(Inner {
                data: Persisted { agents, order, team_mode, apps, connectors },
                secrets: read_obj(&cfg().data.join("secrets.json")),
                chats: HashMap::new(),
                dirty_users: HashSet::new(),
                state_dirty: false,
                busy: HashSet::new(),
                running: HashMap::new(),
                controllers: HashMap::new(),
                run_tokens: HashMap::new(),
                moved: HashMap::new(),
                forced: HashSet::new(),
                steering: HashSet::new(),
                pids: HashMap::new(),
                tokens: HashMap::new(),
                notes: HashSet::new(),
                opening: HashMap::new(),
                procs: HashMap::new(),
                jobs: HashMap::new(),
            }),
            events: broadcast::channel(4096).0,
            save: Notify::new(),
            saving: Mutex::new(()),
        };
        if !legacy.is_empty() && !chats_dir().join("admin.json").exists() {
            let mut g = lock(&h.inner);
            g.chats.insert("admin".into(), legacy);
            g.dirty_users.insert("admin".into());
            g.state_dirty = true;
            drop(g);
            h.save_now();
        }
        h
    }

    /// Background work: saving, file notifications, ended limits. Call once, inside the runtime.
    pub fn start(&'static self) {
        skills::sync_global();
        // load saved chats now so paused runs continue after a restart even before the app reconnects
        {
            let names: Vec<String> = fs::read_dir(chats_dir())
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| Some(e.file_name().to_string_lossy().strip_suffix(".json")?.to_string()))
                .collect();
            let mut g = lock(&self.inner);
            for name in names.into_iter().filter(|u| users::get(u).is_some()) {
                g.chats_of(&name);
            }
        }
        files::watch_roots(move || self.emit(None, Event::Live(r#"{"type":"files"}"#.into())));
        tokio::spawn(async move {
            loop {
                self.save.notified().await;
                while tokio::time::timeout(Duration::from_millis(300), self.save.notified()).await.is_ok() {}
                let _ = tokio::task::spawn_blocking(|| self.save_now()).await;
            }
        });
        tokio::spawn(async move {
            let mut t = tokio::time::interval(Duration::from_secs(1));
            loop {
                t.tick().await;
                let mut g = lock(&self.inner);
                let mut changed = false;
                for a in g.data.agents.values_mut().filter(|a| a.limited_until.is_some_and(|t| t <= now_ms())) {
                    a.limited_until = None;
                    changed = true;
                }
                if changed {
                    self.changed_in(&mut g);
                }
                drop(g);
                self.resume_ready();
                self.watch();
                self.watch_jobs();
            }
        });
    }

    /// Tells agents about their jobs (`job start`) that ended while they weren't looking: nothing else would,
    /// and an agent that ended its turn to wait for one would wait for ever.
    fn watch_jobs(&'static self) {
        static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        static TICK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        if TICK.fetch_add(1, Ordering::Relaxed) % 3 != 0 || BUSY.swap(true, Ordering::AcqRel) {
            return;
        }
        let users: Vec<String> = lock(&self.inner).chats.keys().cloned().collect();
        tokio::task::spawn_blocking(move || {
            for user in users {
                for p in projects::list(&user) {
                    let dir = projects::dir(&user, &p).join(".agent-hub/jobs");
                    if !dir.is_dir() {
                        continue;
                    }
                    for e in crate::jobs::ended(&dir, &user, if p.personal { "" } else { &p.id }) {
                        self.job_ended(&user, &p, e);
                    }
                }
            }
            BUSY.store(false, Ordering::Release);
        });
    }
    fn job_ended(&'static self, user: &str, project: &Project, e: crate::jobs::Ended) {
        let mut g = lock(&self.inner);
        let k = key(user, &project.id, &e.agent);
        let age = e.at.elapsed().unwrap_or_default();
        let chat = g.chats.get(user).and_then(|c| c.get(&chat_key(&project.id, &e.agent)));
        // a chat that was cleared or an agent that is gone has nothing waiting for the job; old news is no news
        if age > Duration::from_secs(86_400) || chat.is_none_or(|c| c.messages.is_empty()) || g.agent(&e.agent).is_err() {
            return e.done();
        }
        // a moment for the agent's own `job wait` to see it first. While the agent works it may still look at
        // the job itself: it is told once it is free
        let waiting = g.busy.contains(&k) || chat.is_some_and(|c| c.resume.is_some()) || !g.agent(&e.agent).is_ok_and(available);
        if age < Duration::from_secs(4) || waiting {
            return;
        }
        let text = e.note(user);
        e.done();
        let reply = g.claim(&k, &text, &[], Some("Agent Hub".into()));
        let plan = g.conv(user, &k.1, &k.2).options.mode == "plan";
        self.user_changed(&mut g, user);
        tokio::spawn(self.turn(k, text, vec![], project.clone(), reply, plan));
    }

    /// Looks at what the agents' programs are doing: renders with their progress, and the output of commands
    /// running in the background. Shown live beside the chat.
    fn watch(&'static self) {
        static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if BUSY.swap(true, Ordering::AcqRel) {
            return;
        }
        // (chat, message, step, output file) of each command running in the background
        type Out = (Key, String, String, String);
        let (roots, outs): (Vec<(Key, u32)>, Vec<Out>) = {
            let g = lock(&self.inner);
            let roots = g.pids.iter().map(|(k, p)| (k.clone(), p.load(Ordering::Relaxed))).filter(|x| x.1 > 1).collect();
            let mut outs = vec![];
            for (user, chats) in &g.chats {
                for (ck, c) in chats {
                    let (project, agent) = ck.split_once('/').unwrap_or((PERSONAL_ID, ck.as_str()));
                    let k = key(user, project, agent);
                    for m in c.messages.iter().rev().take(DETAILED_MESSAGES) {
                        for s in m.steps.iter().flatten().filter(|s| s.background && s.status == "running") {
                            if let Some(f) = s.extra.get("outputFile").and_then(Value::as_str) {
                                outs.push((k.clone(), m.id.clone(), s.id.clone(), f.to_string()));
                            }
                        }
                    }
                }
            }
            (roots, outs)
        };
        tokio::task::spawn_blocking(move || {
            let procs: Vec<(Key, Vec<Value>)> = crate::monitor::scan(&roots);
            let tails: Vec<(Out, String, Option<Value>)> = outs
                .into_iter()
                .filter_map(|o| {
                    let (t, p) = crate::monitor::output_progress(Path::new(&o.3))?;
                    Some((o, t, p))
                })
                .collect();
            self.watched(procs, tails);
            BUSY.store(false, Ordering::Release);
        });
    }
    fn watched(&self, procs: Vec<(Key, Vec<Value>)>, tails: Vec<((Key, String, String, String), String, Option<Value>)>) {
        let mut g = lock(&self.inner);
        let seen: Vec<Key> = procs.iter().map(|p| p.0.clone()).collect();
        let gone: Vec<Key> = g.procs.keys().filter(|k| !seen.contains(k)).cloned().collect();
        for (k, list) in procs.into_iter().chain(gone.into_iter().map(|k| (k, vec![]))) {
            let text = json!(list).to_string();
            if g.procs.get(&k).map_or(list.is_empty(), |t| *t == text) {
                continue;
            }
            if list.is_empty() {
                g.procs.remove(&k);
            } else {
                g.procs.insert(k.clone(), text);
            }
            self.live(&k, json!({ "type": "procs", "agentId": k.2, "procs": list }));
        }
        for ((k, mid, sid, _), out, progress) in tails {
            let act = g.running.get(&k).map(|r| json!(r.act)).unwrap_or(Value::Null);
            let Some(s) = g.message(&k, &mid).and_then(|m| m.steps.as_mut()?.iter_mut().find(|s| s.id == sid)) else { continue };
            if s.status != "running" || (s.output.as_deref() == Some(out.as_str()) && s.extra.get("progress") == progress.as_ref()) {
                continue;
            }
            s.output = Some(out);
            match progress {
                Some(p) => s.extra.insert("progress".into(), p),
                None => s.extra.remove("progress"),
            };
            let ev = json!({ "type": "step", "agentId": k.2, "messageId": mid, "step": s.clone(), "activity": act });
            self.live(&k, ev);
        }
    }

    /// Start every paused run whose agent is free again (its limit reset or was cleared).
    fn resume_ready(&'static self) {
        let keys: Vec<Key> = {
            let g = lock(&self.inner);
            let mut out = vec![];
            for (user, chats) in &g.chats {
                for (ck, c) in chats {
                    if c.resume.is_none() {
                        continue;
                    }
                    let (project, agent) = ck.split_once('/').unwrap_or((PERSONAL_ID, ck.as_str()));
                    let k = key(user, project, agent);
                    if !g.busy.contains(&k) && g.data.agents.get(base(agent)).is_some_and(available) {
                        out.push(k);
                    }
                }
            }
            out
        };
        for k in keys {
            let (p, project) = {
                let mut g = lock(&self.inner);
                if g.busy.contains(&k) {
                    continue;
                }
                let Ok(project) = projects::get(&k.0, &k.1) else { continue };
                if !g.data.agents.get(base(&k.2)).is_some_and(available) {
                    continue;
                }
                if let Some(a) = g.data.agents.get_mut(base(&k.2)) {
                    if a.limited_until.is_some_and(|t| t <= now_ms()) {
                        a.limited_until = None;
                    }
                }
                let ck = chat_key(&k.1, &k.2);
                let Some(c) = g.chats.get_mut(&k.0).and_then(|ch| ch.get_mut(&ck)) else { continue };
                let Some(mut p) = c.resume.take() else { continue };
                match c.messages.iter_mut().find(|m| m.id == p.reply) {
                    Some(m) => {
                        m.role = "assistant".into();
                        m.text.clear();
                        m.pending = Some(true);
                        m.note = None;
                        m.questions = None;
                        m.answered = None;
                        m.steps = Some(vec![]);
                        m.ended_at = None;
                        m.run = None;
                        m.at = now_ms();
                    }
                    None => {
                        p.reply = Uuid::new_v4().to_string();
                        c.messages.push(ChatMessage {
                            id: p.reply.clone(),
                            role: "assistant".into(),
                            at: now_ms(),
                            pending: Some(true),
                            steps: Some(vec![]),
                            ..Default::default()
                        });
                    }
                }
                g.busy.insert(k.clone());
                self.user_changed(&mut g, &k.0);
                (p, project)
            };
            tokio::spawn(self.turn(k, p.text, p.files, project, p.reply, p.plan));
        }
    }

    /// Stop every run, give them a moment to end, and save.
    pub async fn shutdown(&self) {
        for c in lock(&self.inner).controllers.values() {
            c.cancel();
        }
        for _ in 0..15 {
            if lock(&self.inner).busy.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        self.save_now();
    }

    // ------------------------------------------------------------ persistence and events
    fn save_now(&self) {
        let _one = lock(&self.saving);
        let mut out: Vec<(PathBuf, Option<String>, Vec<u8>)> = vec![];
        {
            let mut g = lock(&self.inner);
            if std::mem::take(&mut g.state_dirty) {
                out.push((state_file(), None, pretty(&g.data)));
            }
            for u in std::mem::take(&mut g.dirty_users) {
                // a deleted user's chats are no longer in memory: their file stays as it is
                if let Some(c) = g.chats.get(&u) {
                    out.push((chats_dir().join(format!("{u}.json")), Some(u), pretty(c)));
                }
            }
        }
        for (file, user, data) in out {
            if let Err(e) = write_atomic(&file, &data, 0o644) {
                eprintln!("could not save {}: {e}", file.display());
                let mut g = lock(&self.inner);
                match user {
                    Some(u) => drop(g.dirty_users.insert(u)),
                    None => g.state_dirty = true,
                }
            }
        }
    }
    fn emit(&self, user: Option<&str>, ev: Event) {
        let _ = self.events.send(Envelope { user: user.map(Into::into), ev });
    }
    /// Global change (agent setup): every user's view is rebuilt.
    fn changed_in(&self, g: &mut Inner) {
        g.state_dirty = true;
        self.emit(None, Event::Changed);
        self.save.notify_one();
    }
    pub fn changed(&self) {
        self.changed_in(&mut lock(&self.inner));
    }
    /// One user's chats changed.
    fn user_changed(&self, g: &mut Inner, user: &str) {
        if let Some(c) = g.chats.get(user) {
            projects::set_personal_chats(user, c.iter().any(|(k, c)| !k.contains('/') && !c.messages.is_empty()));
            g.dirty_users.insert(user.into());
        }
        self.emit(Some(user), Event::Changed);
        self.save.notify_one();
    }
    /// Projects changed: rebuild this user's view.
    pub fn refresh(&self, user: &str) {
        self.emit(Some(user), Event::Changed);
    }
    /// Live progress of a run: only shown while its project is the selected one.
    fn live(&self, k: &Key, ev: Value) {
        if self.events.receiver_count() > 0 && projects::active_id(&k.0).as_deref() == Some(&k.1) {
            self.emit(Some(&k.0), Event::Live(ev.to_string().into()));
        }
    }

    // ------------------------------------------------------------ views
    pub fn snapshot(&self, user: &str) -> Value {
        self.view(user, |_| ()).0
    }
    /// The user's state, and the result of `f` called at that same moment.
    fn view<T>(&self, user: &str, f: impl FnOnce(&Hub) -> T) -> (Value, T) {
        let connectors = connectors::status_json();
        let role = users::get(user).map_or("user".into(), |u| u.role);
        let skills = skills::names();
        let mut g = lock(&self.inner);
        g.chats_of(user);
        let projects = projects::list(user);
        let project = projects::active_id(user);
        let mut agents = Map::new();
        // the agents' chats, then the background tasks of the selected project
        let mut all: Vec<(String, &AgentConfig)> = g.data.agents.iter().map(|(id, a)| (id.clone(), a)).collect();
        for k in g.chats.get(user).into_iter().flat_map(|c| c.keys()).filter(|k| is_task(k)) {
            let (p, id) = k.split_once('/').unwrap_or((PERSONAL_ID, k));
            if let (true, Some(a)) = (project.as_deref() == Some(p), g.data.agents.get(base(id))) {
                all.push((id.into(), a));
            }
        }
        for (id, a) in all {
            let id = &id;
            // no project selected: no chats
            let k = project.as_ref().map(|p| key(user, p, id));
            let c = project.as_ref().and_then(|p| g.chats.get(user)?.get(&chat_key(p, id)));
            let mut v = serde_json::to_value(a).unwrap_or_default();
            v["messages"] = c.map_or(json!([]), |c| json!(c.messages));
            v["id"] = json!(id);
            v["options"] = json!(c.map(|c| c.options.clone()).unwrap_or_default());
            v["queue"] = json!(c.map_or(&[][..], |c| &c.queue));
            v["todos"] = json!(c.map_or(&[][..], |c| &c.todos));
            // renders and encodes running now, and whether a session goes on with work in the background
            v["procs"] = k.as_ref().and_then(|k| g.procs.get(k)).and_then(|t| parse_json::<Value>(t)).unwrap_or(json!([]));
            v["session"] = json!(k.as_ref().and_then(live_session).map(|s| json!({ "background": s.background_count() })));
            if is_task(id) {
                v["failed"] = c.and_then(|c| c.messages.last()).is_some_and(|m| m.role == "error" || m.role == "system").into();
                v["task"] = json!(c.and_then(|c| c.title.as_deref()).unwrap_or("Task"));
            }
            v["sessionId"] = json!(c.and_then(|c| c.session_id.as_ref()));
            if a.kind == "claude" {
                v["hasToken"] = self.has_token(&g, base(id)).into();
                v["account"] = is_claude_account(base(id)).into();
            }
            v["busy"] = k.as_ref().is_some_and(|k| g.busy.contains(k)).into();
            v["activity"] = json!(k.as_ref().and_then(|k| g.running.get(k)).map(|r| &r.act));
            agents.insert(id.clone(), v);
        }
        let state = json!({
            "agents": agents,
            "order": g.data.order,
            "activeId": g.active_id(&HashSet::new()),
            "hasClaudeToken": SECRET_KEYS.iter().any(|k| truthy(g.secrets.get(*k).unwrap_or(&Value::Null))),
            "connectors": connectors,
            "teamMode": g.data.team_mode,
            "me": { "username": user, "role": role },
            "projects": projects,
            "activeProjectId": project,
            "skills": skills,
            "shared": { "apps": g.data.apps, "connectors": g.data.connectors, "blender": cfg().blender_mcp.is_some() },
        });
        let extra = f(self);
        (state, extra)
    }
    /// A live stream: the state now, and a receiver for everything after it.
    pub fn open(&self, user: &str) -> (Value, broadcast::Receiver<Envelope>) {
        self.view(user, |h| h.events.subscribe())
    }
    /// The state now, and the queued events that came before it.
    pub fn catch_up(&self, user: &str, rx: &mut broadcast::Receiver<Envelope>) -> (Vec<Envelope>, Value) {
        let (state, queued) = self.view(user, |_| {
            let mut q = vec![];
            loop {
                match rx.try_recv() {
                    Ok(e) => q.push(e),
                    Err(TryRecvError::Lagged(_)) => {}
                    Err(_) => return q,
                }
            }
        });
        (queued, state)
    }

    pub fn env(&self) -> Env {
        lock(&self.inner).secrets.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()
    }
    /// The settings an agent's programs get: for another Claude account its own folder and token instead of
    /// the first account's.
    pub fn env_for(&self, id: &str) -> Env {
        let mut env = self.env();
        if let Some(dir) = claude_dir(base(id)) {
            env.retain(|(k, _)| !SECRET_KEYS.contains(&k.as_str()));
            let g = lock(&self.inner);
            let own = g.secrets.get("accounts").and_then(|a| a.get(base(id))).and_then(Value::as_object);
            env.extend(own.into_iter().flatten().filter(|(k, _)| SECRET_KEYS.contains(&k.as_str())).filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))));
            let _ = fs::create_dir_all(&dir);
            skills::link_all(&dir.join("skills"), &skills::names());
            env.push(("CLAUDE_CONFIG_DIR".into(), dir.to_string_lossy().into_owned()));
        }
        env
    }
    fn has_token(&self, g: &Inner, id: &str) -> bool {
        let set = |v: Option<&Value>| v.and_then(Value::as_str).is_some_and(|t| !t.is_empty());
        if is_claude_account(id) {
            let own = g.secrets.get("accounts").and_then(|a| a.get(id));
            SECRET_KEYS.iter().any(|k| set(own.and_then(|o| o.get(*k))))
        } else {
            SECRET_KEYS.iter().any(|k| set(g.secrets.get(*k)))
        }
    }

    /// Adds a Claude account, signed out and disabled, at the end of the order.
    pub fn add_claude_account(&self) -> Res<String> {
        let mut g = lock(&self.inner);
        let n = (2..).find(|n| !g.data.agents.contains_key(&format!("claude-{n}"))).unwrap_or(2);
        let id = format!("claude-{n}");
        let mut a = claude_account(&id);
        (a.apps, a.connectors) = (g.data.apps.clone(), g.data.connectors.clone());
        g.data.agents.insert(id.clone(), a);
        g.data.order.push(id.clone());
        self.changed_in(&mut g);
        Ok(id)
    }
    /// Removes a Claude account added with add_claude_account, with its sign-in. Its chats stay on disk.
    pub fn remove_claude_account(&self, id: &str) -> Res<()> {
        if !is_claude_account(id) {
            return Err("Only an added Claude account can be removed.".into());
        }
        let mut g = lock(&self.inner);
        if g.busy.iter().any(|k| base(&k.2) == id) {
            return Err("This account is working. Stop it first.".into());
        }
        g.data.agents.shift_remove(id).ok_or("No such account")?;
        g.data.order.retain(|o| o != id);
        if let Some(a) = g.secrets.get_mut("accounts").and_then(Value::as_object_mut) {
            a.remove(id);
        }
        write_atomic(&cfg().data.join("secrets.json"), &pretty(&g.secrets), 0o600).map_err(|e| format!("Could not save: {e}"))?;
        self.changed_in(&mut g);
        drop(g);
        if let Some(dir) = claude_dir(id) {
            let _ = fs::remove_dir_all(dir);
        }
        Ok(())
    }
    /// A name of the admin's choosing, to tell the accounts apart.
    pub fn rename_agent(&self, id: &str, name: &str) -> Res<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err("Give a name of 1 to 60 characters.".into());
        }
        self.edit(|g| {
            g.agent_mut(id)?.name = name.into();
            Ok(())
        })
    }
    pub fn kind(&self, id: &str) -> Res<String> {
        Ok(lock(&self.inner).agent(id)?.kind.clone())
    }

    // ------------------------------------------------------------ admin: agent setup
    pub fn save_secrets(&self, body: &Value) -> Res<()> {
        let mut g = lock(&self.inner);
        let id = body["id"].as_str().filter(|i| !i.is_empty()).unwrap_or("claude").to_string();
        g.agent(&id)?;
        // another account's token is its own, and never one of the hub's settings
        let place = if is_claude_account(&id) {
            let all = g.secrets.entry("accounts").or_insert_with(|| json!({}));
            if !all.is_object() {
                *all = json!({});
            }
            let own = all.as_object_mut().expect("object").entry(id.clone()).or_insert_with(|| json!({}));
            if !own.is_object() {
                *own = json!({});
            }
            own.as_object_mut().expect("object")
        } else {
            &mut g.secrets
        };
        for k in SECRET_KEYS {
            let Some(v) = body[k].as_str() else { continue };
            if v.trim().is_empty() {
                place.shift_remove(k);
            } else {
                place.insert(k.into(), v.trim().into());
            }
        }
        write_atomic(&cfg().data.join("secrets.json"), &pretty(&g.secrets), 0o600).map_err(|e| format!("Could not save: {e}"))?;
        let a = g.agent_mut(&id)?;
        a.connected = false;
        a.connect_info = "Credentials changed, test the connection again".into();
        self.changed_in(&mut g);
        Ok(())
    }

    pub async fn connect(&'static self, id: &str) -> Res<(bool, String)> {
        let (kind, model) = {
            let mut g = lock(&self.inner);
            let a = g.agent_mut(id)?;
            a.connect_info = "Testing…".into();
            let r = (a.kind.clone(), a.model.clone());
            self.changed_in(&mut g);
            r
        };
        skills::sync_global();
        let (ok, info) = runners::check(&kind, &model, &self.env_for(id)).await;
        let mut g = lock(&self.inner);
        let a = g.agent_mut(id)?;
        a.connected = ok;
        a.connect_info = info.clone();
        a.last_check = Some(now_ms());
        if !ok {
            a.enabled = false;
        }
        self.changed_in(&mut g);
        drop(g);
        if ok {
            self.resume_ready();
        }
        Ok((ok, info))
    }

    fn edit(&self, f: impl FnOnce(&mut Inner) -> Res<()>) -> Res<()> {
        let mut g = lock(&self.inner);
        f(&mut g)?;
        self.changed_in(&mut g);
        Ok(())
    }
    pub fn set_enabled(&'static self, id: &str, on: bool) -> Res<()> {
        self.edit(|g| {
            let a = g.agent_mut(id)?;
            if on && !a.connected {
                return Err("Connect the agent first (follow the guide).".into());
            }
            a.enabled = on;
            Ok(())
        })?;
        if on {
            self.resume_ready();
        }
        Ok(())
    }
    pub fn set_model(&self, id: &str, model: &str) -> Res<()> {
        self.edit(|g| {
            let a = g.agent_mut(id)?;
            a.model = model.trim().into();
            if a.kind == "opencode" {
                a.connected = false;
                a.enabled = false;
                a.connect_info = "Model changed, test the connection again".into();
            }
            // a different model can't resume another model's session
            for f in fs::read_dir(chats_dir()).into_iter().flatten().flatten() {
                if let Some(user) = f.file_name().to_string_lossy().strip_suffix(".json") {
                    g.chats_of(user);
                }
            }
            let Inner { chats, dirty_users, .. } = g;
            for (user, chats) in chats {
                for (k, c) in chats {
                    if k.rsplit('/').next().map(base) == Some(id) && c.session_id.take().is_some() {
                        dirty_users.insert(user.clone());
                    }
                }
            }
            Ok(())
        })
    }
    pub fn set_team_mode(&self, on: bool) -> Res<()> {
        self.edit(|g| {
            g.data.team_mode = on;
            Ok(())
        })
    }
    pub fn set_order(&self, order: &Value) -> Res<()> {
        self.edit(|g| {
            g.data.order = full_order(&g.data.agents, order.as_array().into_iter().flatten().map(js_str));
            Ok(())
        })
    }
    pub fn clear_limit(&'static self, id: &str) -> Res<()> {
        self.edit(|g| {
            g.agent_mut(id)?.limited_until = None;
            Ok(())
        })?;
        self.resume_ready();
        Ok(())
    }
    /// Shared across every agent: changing the list applies to all of them.
    pub fn set_connectors(&self, ids: &Value) -> Res<()> {
        self.edit(|g| {
            g.data.connectors = known(ids, connector_ids()).unwrap_or_default();
            let list = g.data.connectors.clone();
            g.data.agents.values_mut().for_each(|a| a.connectors = list.clone());
            Ok(())
        })
    }
    /// Shared across every agent: changing the list applies to all of them.
    pub fn set_apps(&self, ids: &Value) -> Res<()> {
        self.edit(|g| {
            g.data.apps = known(ids, app_ids()).unwrap_or_default();
            let list = g.data.apps.clone();
            g.data.agents.values_mut().for_each(|a| a.apps = list.clone());
            Ok(())
        })
    }

    // ------------------------------------------------------------ projects
    pub fn set_active_project(&self, user: &str, id: Option<&str>) -> Res<()> {
        projects::set_active(user, id)?;
        self.refresh(user);
        Ok(())
    }

    /// Delete a project with its folder, its chats and its agents' temp files.
    pub async fn delete_project(&self, user: &str, id: &str) -> Res<()> {
        if lock(&self.inner).busy.iter().any(|k| k.0 == user && k.1 == id) {
            return Err("Agents are still working in this project: stop them first.".into());
        }
        projects::delete(user, id).await?;
        // the MCP configs of its runs hold service tokens
        let mcp = format!("{user}-{id}-");
        for f in fs::read_dir(cfg().data.join("mcp")).into_iter().flatten().flatten() {
            if f.file_name().to_string_lossy().starts_with(&mcp) {
                let _ = fs::remove_file(f.path());
            }
        }
        let _ = fs::remove_dir_all(history_dir(user, id));
        let mut g = lock(&self.inner);
        let prefix = format!("{id}/");
        g.chats_of(user).retain(|k, _| !k.starts_with(&prefix));
        self.user_changed(&mut g, user);
        Ok(())
    }

    // ------------------------------------------------------------ per-user chat
    /// Stop this user's running turn on the agent (kills its CLI and everything it started).
    pub fn stop(&self, user: &str, id: &str) -> Res<()> {
        let project = selected(user)?.id;
        let mut g = lock(&self.inner);
        let k = key(user, &project, id);
        let name = &g.agent(id)?.name;
        let c = g.controllers.get(&k);
        c.ok_or_else(|| format!("{name} is not running anything for you."))?.cancel();
        // messages the session had not read yet wait for the user again, as after Esc in Claude Code
        if let Some(s) = live_session(&k) {
            for q in g.conv(user, &project, id).queue.iter_mut().filter(|q| q.sent) {
                s.take_back(&q.id);
                q.sent = false;
            }
            self.user_changed(&mut g, user);
        }
        g.forced.remove(&k);
        g.steering.remove(&k);
        Ok(())
    }
    /// Stop the turn and everything the agent runs in the background for this chat.
    pub fn stop_all(&self, user: &str, id: &str) -> Res<()> {
        let project = selected(user)?.id;
        let mut g = lock(&self.inner);
        g.agent(id)?;
        let k = key(user, &project, id);
        if let Some(c) = g.controllers.get(&k) {
            c.cancel();
        }
        if let Some(s) = live_session(&k) {
            s.end();
        }
        g.forced.remove(&k);
        g.steering.remove(&k);
        Ok(())
    }
    /// Stop one command or sub-agent that runs in the background, by its step.
    pub fn stop_step(&self, user: &str, id: &str, step: &str) -> Res<()> {
        let project = selected(user)?.id;
        lock(&self.inner).agent(id)?;
        match live_session(&key(user, &project, id)) {
            Some(s) if s.stop_task(step) => Ok(()),
            _ => Err("That is not running any more.".into()),
        }
    }

    pub fn reset_chat(&self, user: &str, id: &str) -> Res<()> {
        let project = selected(user)?.id;
        let mut g = lock(&self.inner);
        g.agent(id)?;
        if g.busy.contains(&key(user, &project, id)) {
            return Err("Agent is busy".into());
        }
        // a new chat is a new session: what the old one ran in the background ends with it
        if let Some(s) = live_session(&key(user, &project, id)) {
            s.end();
        }
        // the old chat stays available under "Past chats"
        let old = g.conv(user, &project, id).clone();
        archive(user, &project, base(id), &old)?;
        *g.conv(user, &project, id) = Conversation { options: old.options, title: old.title.filter(|_| is_task(id)), ..Default::default() };
        self.user_changed(&mut g, user);
        Ok(())
    }

    /// Check attachments are in the project's folder and exist.
    pub fn attachments(&self, user: &str, refs: &Value, project: &Project) -> Res<Vec<FileRef>> {
        let who = Viewer { username: user.into(), admin: false, scope: Some(projects::scope(project)) };
        refs.as_array()
            .into_iter()
            .flatten()
            .take(20)
            .map(|r| {
                let path = js_str(&r["path"]);
                let full = files::safe_path("me", &path, &who)?;
                let m = fs::metadata(full).ok().filter(|m| m.is_file()).ok_or_else(|| format!("Attachment not found: {path}"))?;
                Ok(files::file_ref(&path, &m))
            })
            .collect()
    }

    /// Send to an agent or background task (default: the active agent); on a limit, the same message goes to the
    /// next agent in order. Returns at once (progress arrives as events) with the chat that got the message, and
    /// whether it waits there.
    pub fn send(&'static self, user: &str, text: &str, files: Vec<FileRef>, project: Project, to: &str, how: Delivery) -> Res<(String, bool)> {
        let mut g = lock(&self.inner);
        let id = if to.is_empty() { g.active_id(&HashSet::new()).ok_or(NO_AGENT)? } else { to.to_string() };
        let a = g.agent(&id)?.clone();
        if !to.is_empty() && !available(&a) {
            return Err(format!("{} is not available right now.", a.name));
        }
        if is_task(&id) && !g.chats_of(user).contains_key(&chat_key(&project.id, &id)) {
            return Err("That task is no longer there.".into());
        }
        let k = key(user, &project.id, &id);
        if how == Delivery::Background {
            no_freebuff(&a)?;
            let id = self.new_task(&mut g, &k, text)?;
            let from = g.conv(user, &project.id, &k.2).clone();
            let c = g.conv(user, &project.id, &id);
            (c.session_id, c.options) = (from.session_id, from.options);
            c.fork = c.session_id.is_some();
            self.begin(&mut g, user, text, files, project, &id)?;
            return Ok((id, false));
        }
        let busy_here = g.busy.contains(&k);
        let waiting = busy_here || g.conv(user, &project.id, &id).resume.is_some();
        if waiting && how != Delivery::Now {
            let q = &mut g.conv(user, &project.id, &id).queue;
            if q.len() >= MAX_QUEUE {
                return Err("Too many messages are waiting already.".into());
            }
            let mut item = Queued { id: Uuid::new_v4().to_string(), text: text.into(), files, sent: false };
            // Claude reads it at its next step, as in its terminal; "Send now" moves what it waits on to the background
            if busy_here {
                if let Some(s) = live_session(&k) {
                    item.sent = s.say(&item.id, &prompt_of(user, text, &item.files), how == Delivery::Force);
                }
            }
            let sent = item.sent;
            q.push(item);
            if how == Delivery::Force && !sent {
                // a Claude session about to start takes it as soon as it can, without ending the run
                match g.opening.get_mut(&k) {
                    Some(now) => *now = true,
                    None => self.interrupt(&mut g, &k),
                }
            }
            self.user_changed(&mut g, user);
            return Ok((id, true));
        }
        // Ctrl+Enter with messages already waiting and no run to interrupt: send the queue and this draft together
        if how == Delivery::Force && !g.conv(user, &project.id, &id).queue.is_empty() {
            let q = &mut g.conv(user, &project.id, &id).queue;
            if q.len() >= MAX_QUEUE {
                return Err("Too many messages are waiting already.".into());
            }
            q.push(Queued { id: Uuid::new_v4().to_string(), text: text.into(), files, sent: false });
            g.forced.insert(k.clone());
            self.advance(&mut g, &k, &project, true);
            self.user_changed(&mut g, user);
            return Ok((id, true));
        }
        if g.conv(user, &project.id, &id).resume.is_some() {
            return Err("This chat is waiting for a limit to reset.".into());
        }
        self.begin(&mut g, user, text, files, project, &id)?;
        Ok((id, false))
    }
    /// End the run so the first waiting message goes out right away.
    fn interrupt(&self, g: &mut Inner, k: &Key) {
        g.forced.insert(k.clone());
        if let Some(c) = g.controllers.get(k) {
            c.cancel();
        }
    }
    /// The agent is free: send the next waiting message. After an error or Stop they wait for the user.
    fn advance(&'static self, g: &mut Inner, k: &Key, project: &Project, went_well: bool) {
        let forced = g.forced.remove(k);
        if g.busy.contains(k) || !g.chats.contains_key(&k.0) || !g.agent(&k.2).is_ok_and(available) {
            return;
        }
        let c = g.conv(&k.0, &k.1, &k.2);
        // a paused run goes first; a waiting message follows when it is done
        if c.resume.is_some() {
            return;
        }
        // a waiting message must not take the place of an answer the agent asked for
        let asks = c.messages.last().is_some_and(|m| m.answered != Some(true) && m.questions.as_ref().is_some_and(|q| !q.is_empty()));
        if c.queue.is_empty() || !(forced || went_well && !asks) {
            return;
        }
        // a Claude session that already holds some of them reads them itself, in a turn of its own; otherwise
        // they go out together as one new message
        if let Some(s) = live_session(k).filter(|_| c.queue.iter().any(|q| q.sent)) {
            for q in c.queue.iter_mut().filter(|q| !q.sent) {
                q.sent = s.say(&q.id, &prompt_of(&k.0, &q.text, &q.files), forced);
            }
            if c.queue.iter().all(|q| q.sent) {
                return;
            }
        }
        c.queue.iter_mut().for_each(|q| q.sent = false);
        // everything that waited goes out together, in the order it was written, as Claude Code does
        let all = std::mem::take(&mut c.queue);
        let text = all.iter().map(|q| q.text.as_str()).collect::<Vec<_>>().join("\n\n");
        let mut files: Vec<FileRef> = vec![];
        for f in all.into_iter().flat_map(|q| q.files) {
            if !files.iter().any(|x| x.root == f.root && x.path == f.path) {
                files.push(f);
            }
        }
        if let Err(e) = self.begin(g, &k.0, &text, files, project.clone(), &k.2) {
            eprintln!("queued message not sent: {e}");
        }
    }
    /// "Send now" on a waiting message: sends it with every other waiting message, interrupting a running turn.
    pub fn queue_send(&'static self, user: &str, id: &str, item: &str) -> Res<()> {
        let project = selected(user)?;
        let mut g = lock(&self.inner);
        if !available(g.agent(id)?) {
            return Err(format!("{} is not available right now.", g.agent(id)?.name));
        }
        let k = key(user, &project.id, id);
        let Some(q) = g.conv(user, &project.id, id).queue.iter_mut().find(|x| x.id == item) else {
            return Err("That message was already sent.".into());
        };
        if let Some(s) = live_session(&k) {
            // the agent stops waiting on what it runs (that goes on in the background) and reads it now
            if q.sent {
                s.hurry(item);
            } else {
                q.sent = s.say(item, &prompt_of(user, &q.text, &q.files), true);
            }
            if q.sent {
                self.user_changed(&mut g, user);
                return Ok(());
            }
        }
        if g.busy.contains(&k) {
            self.interrupt(&mut g, &k);
            self.user_changed(&mut g, user);
        } else {
            g.forced.insert(k.clone());
            self.advance(&mut g, &k, &project, true);
        }
        Ok(())
    }
    /// Take a waiting message back; it returns to the message box.
    pub fn queue_remove(&self, user: &str, id: &str, item: &str) -> Res<Queued> {
        let project = selected(user)?.id;
        let mut g = lock(&self.inner);
        g.agent(id)?;
        let q = &mut g.conv(user, &project, id).queue;
        let i = q.iter().position(|x| x.id == item).ok_or("That message was already sent.")?;
        let x = q.remove(i);
        if x.sent {
            if let Some(s) = live_session(&key(user, &project, id)) {
                s.take_back(&x.id);
            }
        }
        self.user_changed(&mut g, user);
        Ok(x)
    }

    // ------------------------------------------------------------ background tasks
    fn new_task(&self, g: &mut Inner, k: &Key, text: &str) -> Res<String> {
        if g.busy.iter().filter(|b| b.0 == k.0 && is_task(&b.2)).count() >= MAX_TASKS {
            return Err(format!("{MAX_TASKS} tasks are already running in the background. Wait for one to finish or stop one."));
        }
        let id = format!("{}~{}", base(&k.2), hex(&random::<4>()));
        g.conv(&k.0, &k.1, &id).title = Some(title_of(text));
        Ok(id)
    }
    /// Move the running turn out of the chat, which is free again right away.
    pub fn to_background(&'static self, user: &str, id: &str) -> Res<String> {
        let project = selected(user)?;
        let mut g = lock(&self.inner);
        let a = g.agent(id)?.clone();
        no_freebuff(&a)?;
        let k = key(user, &project.id, id);
        // Claude: as Ctrl+B in its terminal, what it waits on goes on in the background and the chat goes on;
        // the result comes back to this chat when it ends
        if let (true, Some(s)) = (g.busy.contains(&k), live_session(&k)) {
            let uuid = Uuid::new_v4().to_string();
            let note = "(The user moved what you are waiting on to the background. Do not wait for it: carry on with what does not need its result, or end your turn if nothing does. Its result comes to you when it ends.)";
            if s.say(&uuid, note, true) {
                g.notes.insert(uuid);
                return Ok(id.to_string());
            }
        }
        if is_task(id) {
            return Err("It already runs in the background.".into());
        }
        let reply = g.running.get(&k).map(|r| r.act.message_id.clone()).ok_or_else(|| format!("{} is not running anything for you.", a.name))?;
        let msgs = &g.conv(user, &k.1, id).messages;
        let i = msgs.iter().position(|m| m.id == reply).filter(|i| *i > 0).ok_or("That reply is no longer in the chat.")?;
        if msgs[i - 1].from.is_some() {
            return Err(format!("{} is working for another agent right now.", a.name));
        }
        let text = msgs[i - 1].text.clone();
        let new = self.new_task(&mut g, &k, &text)?;
        let c = g.conv(user, &k.1, id);
        let pair: Vec<ChatMessage> = c.messages.drain(i - 1..=i).collect();
        let (session, fork, options) = (c.session_id.clone(), c.fork, c.options.clone());
        c.fork = c.session_id.is_some();
        let t = g.conv(user, &k.1, &new);
        (t.messages, t.session_id, t.fork, t.options) = (pair, session, fork, options);
        let to = key(user, &k.1, &new);
        g.busy.remove(&k);
        g.busy.insert(to.clone());
        g.forced.remove(&k);
        if let Some(r) = g.running.remove(&k) {
            g.running.insert(to.clone(), r);
        }
        if let Some(c) = g.controllers.remove(&k) {
            g.controllers.insert(to.clone(), c);
        }
        for ctx in g.run_tokens.values_mut().filter(|c| c.reply == reply) {
            ctx.agent = new.clone();
        }
        g.moved.insert(reply, to);
        self.advance(&mut g, &k, &project, true);
        self.user_changed(&mut g, user);
        Ok(new)
    }
    /// Put a finished task away: into the past chats, or (`open`) as the agent's current chat.
    pub fn close_task(&self, user: &str, id: &str, open: bool) -> Res<()> {
        let project = selected(user)?.id;
        let mut g = lock(&self.inner);
        let k = key(user, &project, id);
        let ck = chat_key(&project, id);
        let c = g.chats_of(user).get(&ck).filter(|_| is_task(id)).cloned().ok_or("That task is no longer there.")?;
        if g.busy.contains(&k) {
            return Err("The task is still running: stop it first.".into());
        }
        if open {
            self.replace_chat(&mut g, user, &project, base(id), c)?;
        } else {
            archive(user, &project, base(id), &c)?;
        }
        g.chats_of(user).shift_remove(&ck);
        self.user_changed(&mut g, user);
        Ok(())
    }

    // ------------------------------------------------------------ chat settings and past chats
    pub fn set_options(&self, user: &str, id: &str, b: &Value) -> Res<()> {
        let project = selected(user)?.id;
        let mut g = lock(&self.inner);
        g.agent(id)?;
        if is_task(id) && !g.chats_of(user).contains_key(&chat_key(&project, id)) {
            return Err("That task is no longer there.".into());
        }
        let mut o = g.conv(user, &project, id).options.clone();
        if let Some(m) = b["model"].as_str() {
            let fine = m.len() <= 80 && !m.starts_with('-') && m.chars().all(|c| c.is_ascii_alphanumeric() || "-._:/[]@".contains(c));
            o.model = if fine { m.into() } else { return Err("That is not a model name.".into()) };
        }
        if let Some(e) = b["effort"].as_str() {
            let fine = ["", "low", "medium", "high", "xhigh", "max"].contains(&e);
            o.effort = if fine { e.into() } else { return Err("Effort is low, medium, high, xhigh or max.".into()) };
        }
        if let Some(m) = b["mode"].as_str() {
            o.mode = if m == "plan" { m.into() } else { String::new() };
        }
        g.conv(user, &project, id).options = o;
        self.user_changed(&mut g, user);
        Ok(())
    }
    /// The folder and environment for asking an agent what it can do in the selected project.
    pub fn command_place(&self, user: &str, id: &str) -> Res<(String, PathBuf, Env)> {
        let project = selected(user)?;
        let kind = self.kind(id)?;
        Ok((kind, projects::dir(user, &project), self.env_for(id)))
    }
    pub fn past_chats(&self, user: &str, id: &str) -> Res<Value> {
        let project = selected(user)?.id;
        let id = lock(&self.inner).agent(id)?.id.clone();
        let mut out: Vec<(i64, Value)> = fs::read_dir(history_dir(user, &project).join(id))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().strip_suffix(".json")?.to_string();
                let c = parse_conversation(&parse_json(&fs::read_to_string(e.path()).ok()?)?).0;
                let at = c.messages.last()?.at;
                Some((at, json!({ "id": name, "title": c.title, "at": at, "count": c.messages.len() })))
            })
            .collect();
        out.sort_by_key(|(at, _)| -at);
        Ok(out.into_iter().map(|x| x.1).collect())
    }
    /// Make a past chat the current one; the current one becomes a past chat.
    pub fn open_past(&self, user: &str, id: &str, chat: &str) -> Res<()> {
        let project = selected(user)?.id;
        let mut g = lock(&self.inner);
        let id = g.agent(id)?.id.clone();
        let file = past_file(user, &project, &id, chat)?;
        let v = fs::read_to_string(&file).ok().and_then(|s| parse_json::<Value>(&s)).ok_or("That chat is no longer there.")?;
        let mut old = parse_conversation(&v).0;
        old.resume = None;
        self.replace_chat(&mut g, user, &project, &id, old)?;
        self.user_changed(&mut g, user);
        drop(g);
        // only once it is safely stored with the current chats
        self.save_now();
        if !lock(&self.inner).dirty_users.contains(user) {
            let _ = fs::remove_file(file);
        }
        Ok(())
    }
    pub fn delete_past(&self, user: &str, id: &str, chat: &str) -> Res<()> {
        let project = selected(user)?.id;
        let id = lock(&self.inner).agent(id)?.id.clone();
        fs::remove_file(past_file(user, &project, &id, chat)?).map_err(|_| "That chat is no longer there.".into())
    }
    fn replace_chat(&self, g: &mut Inner, user: &str, project: &str, id: &str, mut c: Conversation) -> Res<()> {
        if g.busy.contains(&key(user, project, id)) {
            return Err(format!("{} is still answering in the current chat.", g.agent(id)?.name));
        }
        archive(user, project, id, g.conv(user, project, id))?;
        if let Some(s) = live_session(&key(user, project, id)) {
            s.end();
        }
        c.title = None;
        *g.conv(user, project, id) = c;
        Ok(())
    }

    fn begin(&'static self, g: &mut Inner, user: &str, text: &str, files: Vec<FileRef>, project: Project, id: &str) -> Res<()> {
        let k = key(user, &project.id, id);
        if g.busy.contains(&k) {
            return Err(format!("{} is still answering you.", g.agent(id)?.name));
        }
        let reply = g.claim(&k, text, &files, None);
        let plan = g.conv(user, &k.1, id).options.mode == "plan";
        self.user_changed(g, user);
        tokio::spawn(self.turn(k, text.to_string(), files, project, reply, plan));
        Ok(())
    }

    async fn turn(&'static self, mut k: Key, text: String, files: Vec<FileRef>, project: Project, mut reply: String, plan: bool) {
        let user = k.0.clone();
        let prompt = prompt_of(&user, &text, &files);
        let mut tried = HashSet::new();
        loop {
            tried.insert(k.2.clone());
            let (r, last) = self.execute(&k, &prompt, &reply, Role::Lead, &project, plan).await;
            // messages the agent read while it worked each got a reply of their own: the outcome is the last one's
            reply = last;
            let mut g = lock(&self.inner);
            k = g.moved.remove(&reply).unwrap_or(k);
            g.busy.remove(&k);
            let steering = g.steering.remove(&k);
            // the files the user attached aren't output of the run
            if let Some(out) = g.message(&k, &reply).and_then(|m| m.files.as_mut()) {
                out.retain(|f| !files.iter().any(|x| x.root == f.root && x.path == f.path));
            }
            g.finish(&k, &reply, &r);
            if steering && r.killed.is_some() {
                // paused between tool calls so a queued message can go next: the work done so far stays
                if let Some(m) = g.message(&k, &reply) {
                    m.role = "assistant".into();
                    if m.text == "(no reply)" {
                        m.text.clear();
                    }
                    m.note = None;
                }
            }
            if r.ok || r.killed.is_some() || !r.limited {
                self.advance(&mut g, &k, &project, r.ok || steering);
                return self.user_changed(&mut g, &user);
            }
            g.forced.remove(&k);
            // rate limit: park this agent, hand the message to the next free one, or keep it for after the reset
            let until = g.park(&k.2, &r);
            let next = if is_task(&k.2) {
                None
            } else {
                g.data
                    .order
                    .iter()
                    .find(|n| {
                        !tried.contains(*n)
                            && g.data.agents.get(*n).is_some_and(available)
                            && !g.busy.contains(&key(&k.0, &k.1, n))
                    })
                    .cloned()
            };
            if next.is_none() {
                g.conv(&k.0, &k.1, &k.2).resume =
                    Some(PendingRun { reply: reply.clone(), text: text.clone(), files: files.clone(), plan });
            }
            let then = match next.as_ref().and_then(|n| g.data.agents.get(n)) {
                Some(n) => format!(" Handing off to {}.", n.name),
                None => " Will resume automatically when the limit resets.".into(),
            };
            let why = r.error.filter(|e| !e.is_empty()).map(|e| format!("\n\n{e}")).unwrap_or_default();
            if let Some(m) = g.message(&k, &reply) {
                m.role = "system".into();
                m.text = format!("Limit reached (until {}).{then}{why}", local_time(until));
            }
            self.changed_in(&mut g);
            self.user_changed(&mut g, &user);
            let Some(next) = next else { return };
            // waiting messages go along
            let waiting = std::mem::take(&mut g.conv(&k.0, &k.1, &k.2).queue);
            k.2 = next;
            g.conv(&k.0, &k.1, &k.2).queue.extend(waiting);
            reply = g.claim(&k, &text, &files, None);
            self.user_changed(&mut g, &user);
        }
    }

    /// The user's answers to the questions on a message: sent to the agent that asked, as their next message.
    pub fn answer(&'static self, user: &str, agent: &str, message: &str, answers: &Value) -> Res<()> {
        let project = selected(user)?;
        let mut g = lock(&self.inner);
        let k = key(user, &project.id, agent);
        let a = g.agent(agent)?;
        let (name, free) = (a.name.clone(), available(a));
        let busy = g.busy.contains(&k);
        g.chats_of(user);
        let m = g.message(&k, message).filter(|m| m.questions.as_ref().is_some_and(|q| !q.is_empty()));
        let m = m.ok_or("That question is no longer in the chat.")?;
        if m.answered == Some(true) {
            return Err("You already answered this.".into());
        }
        if !free {
            return Err(format!("{name} is not available right now."));
        }
        if busy {
            return Err(format!("{name} is still answering you."));
        }
        let given: Vec<String> =
            answers.as_array().into_iter().flatten().map(|x| head16(js_str(x).trim(), 4000).to_string()).collect();
        if given.iter().all(String::is_empty) {
            return Err("Pick or type an answer first.".into());
        }
        let text: Vec<String> = m
            .questions
            .iter()
            .flatten()
            .enumerate()
            .map(|(i, q)| {
                let a = given.get(i).filter(|a| !a.is_empty()).map_or("(no answer, use your judgement)", String::as_str);
                format!("{}\n→ {a}", q.question)
            })
            .collect();
        m.answered = Some(true);
        self.begin(&mut g, user, &text.join("\n\n"), vec![], project, agent)
    }

    /// An agent asks the user something: shown as a card on the message it's writing.
    pub fn ask(&self, ctx: &RunContext, input: &Value) -> Res<()> {
        if ctx.role == Role::Member {
            return Err("You're working for the lead agent, not the user: put the question in your reply instead.".into());
        }
        let qs = parse_questions(input);
        if qs.is_empty() {
            return Err("Empty question".into());
        }
        self.add_questions(&mut lock(&self.inner), &key(&ctx.user, &ctx.project, &ctx.agent), &ctx.reply, qs);
        Ok(())
    }
    fn add_questions(&self, g: &mut Inner, k: &Key, reply: &str, qs: Vec<Question>) {
        let Some(m) = g.message(k, reply) else { return };
        let have = m.questions.get_or_insert_default();
        let n = have.len();
        for q in qs {
            if !have.iter().any(|h| h.question == q.question) {
                have.push(q);
            }
        }
        if have.len() > n {
            self.user_changed(g, &k.0);
        } else if n == 0 {
            m.questions = None;
        }
    }

    /// Runs one agent turn for a user, tracking tool calls as steps and live activity. Returns the outcome and the
    /// reply it belongs to (a message the agent read while it worked starts a new reply).
    async fn execute(&'static self, k: &Key, prompt: &str, reply: &str, role: Role, project: &Project, plan: bool) -> (RunResult, String) {
        let (user, _, agent) = k;
        let t0 = now_ms();
        let cancel = CancellationToken::new();
        let live = live_session(k);
        let (a, session, fork, options, token, pid) = {
            let mut g = lock(&self.inner);
            let Some(a) = g.data.agents.get(base(agent)).cloned() else {
                return (RunResult { error: Some(format!("Unknown agent {agent}")), ..Default::default() }, reply.into());
            };
            let act = Activity { message_id: reply.into(), started_at: t0, phase: "starting", label: "Starting…".into(), kind: None, step_started_at: t0 };
            g.running.insert(k.clone(), Running { act, steps: vec![] });
            g.controllers.insert(k.clone(), cancel.clone());
            if a.kind == "claude" && role == Role::Lead {
                g.opening.insert(k.clone(), false);
            }
            // a Claude session that goes on keeps its token, so `agent-hub` works in its later turns
            let kept = g.tokens.get(k).filter(|t| live.is_some() && g.run_tokens.contains_key(*t)).cloned();
            let token = kept.unwrap_or_else(|| hex(&random::<24>()));
            let ctx = RunContext { user: user.clone(), agent: agent.clone(), project: k.1.clone(), role, reply: reply.into() };
            g.run_tokens.insert(token.clone(), ctx);
            let pid = live.as_ref().map(|s| s.pid.clone()).unwrap_or_default();
            g.pids.insert(k.clone(), pid.clone());
            if let Some(m) = g.message(k, reply) {
                m.steps = Some(vec![]);
                m.mode = plan.then(|| "plan".into());
            }
            let c = g.conv(user, &k.1, agent);
            let (session, fork, options) = (c.session_id.clone(), c.fork, c.options.clone());
            self.user_changed(&mut g, user);
            (a, session, fork, options, token, pid)
        };
        let claude = a.kind == "claude";
        let sink = Arc::new(Live { hub: self, k: k.clone(), reply: Mutex::new(reply.into()), role });
        let r = match self.agent_env(user, &a, &token, project).await {
            Err(e) => RunResult { session_id: session, error: Some(e), ..Default::default() },
            Ok(env) => {
                let system = {
                    let mut g = lock(&self.inner);
                    let k = g.place(k, reply);
                    if let Some(r) = g.running.get_mut(&k) {
                        r.set("thinking", "Thinking…", None, now_ms());
                    }
                    self.user_changed(&mut g, user);
                    preamble(&g, user, &a, role, project)
                };
                let mut prompt = if claude { prompt.to_string() } else { use_skill(prompt) };
                if plan && a.kind == "freebuff" {
                    prompt = format!("Only make a plan for the following and reply with it. Do not change any file and do not run commands that change anything.\n\n{prompt}");
                }
                let auto: Arc<dyn runners::AutoTurn> = Arc::new(Auto { hub: self, k: k.clone(), project: project.clone(), role });
                let job = runners::Job {
                    kind: a.kind.clone(),
                    model: if claude && !options.model.is_empty() { options.model } else { a.model.clone() },
                    effort: options.effort,
                    plan,
                    session: session.clone(),
                    fork,
                    prompt,
                    system,
                    env,
                    cancel,
                    pid: Some(pid),
                    // a member's run for another agent is a one-off
                    slot: (claude && role == Role::Lead).then(|| slot(k)),
                    auto: (claude && role == Role::Lead).then_some(auto),
                };
                // on its own task, so a bug in a runner ends as an error message instead of a chat stuck on "busy"
                match tokio::spawn(runners::run(job, sink.clone())).await {
                    Ok(r) => r,
                    Err(e) => RunResult { session_id: session, error: Some(format!("Internal error: {e}")), ..Default::default() },
                }
            }
        };
        let reply = sink.reply();
        {
            let mut g = lock(&self.inner);
            let k = g.place(k, &reply);
            g.controllers.remove(&k);
            // it never opened (an error first): a forced message goes out with the queue
            if g.opening.remove(&k) == Some(true) {
                g.forced.insert(k.clone());
            }
            if claude && role == Role::Lead && live_session(&k).is_some() {
                g.tokens.insert(k.clone(), token);
            } else {
                g.run_tokens.remove(&token);
                g.pids.remove(&k);
            }
        }
        self.wrap_up(k, &reply, &r, t0, project).await;
        (r, reply)
    }

    /// The end of a reply: calls still open end, and the files the turn made are listed on it.
    async fn wrap_up(&self, k: &Key, reply: &str, r: &RunResult, t0: i64, project: &Project) {
        let (u, scope, text) = (k.0.clone(), projects::scope(project), r.text.clone());
        let files = tokio::task::spawn_blocking(move || files::generated_files(&u, &scope, t0, &text)).await.unwrap_or_default();
        let mut g = lock(&self.inner);
        let k = &g.place(k, reply);
        let open: Vec<String> = g.running.remove(k).map(|r| r.steps).unwrap_or_default();
        let now = now_ms();
        let Some(c) = g.chats.get_mut(&k.0).and_then(|c| c.get_mut(&chat_key(&k.1, &k.2))) else { return };
        // what went to the background goes on (its session reports when it ends)
        for s in c.messages.iter_mut().flat_map(|m| m.steps.iter_mut().flatten()) {
            if open.contains(&s.id) && s.status == "running" && !s.background {
                s.status = if r.ok { "done" } else { "error" }.into();
                s.ended_at = Some(now);
            }
        }
        if let Some(m) = c.messages.iter_mut().rev().find(|m| m.id == reply) {
            m.ended_at = Some(now);
            // keep the files found before a limit or a steered pause, and add the new ones
            let mut all = m.files.take().unwrap_or_default();
            for f in files {
                if !all.iter().any(|x| x.root == f.root && x.path == f.path) {
                    all.push(f);
                }
            }
            m.files = Some(all);
        }
    }

    async fn agent_env(&self, user: &str, a: &AgentConfig, token: &str, project: &Project) -> Res<Env> {
        let scratch = scratch_for(user, &a.id, &projects::scope(project));
        // the agent works in the project's folder and its apps only reach that
        let cwd = projects::dir(user, project);
        // every sandbox gets the same hub link: shared skills, shared MCP servers, git excludes, relay CLI.
        projects::prepare_sandbox(&cwd, (!project.personal).then_some(project));
        let (apps, connectors) = {
            let g = lock(&self.inner);
            (g.data.apps.clone(), g.data.connectors.clone())
        };
        let remote = connectors::tokens_for(&connectors).await;
        let mcp = artcraft::mcp_config_for(&format!("{user}-{}-{}", project.id, a.id), &a.kind, &apps, &cwd, &remote)?;
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let (cwd, scratch) = (s(&cwd), s(&scratch));
        let own = |x: &str| if project.personal { String::new() } else { x.to_string() };
        let mut env = self.env_for(&a.id);
        env.extend(
            [
                (if a.kind == "opencode" { "OPENCODE_CONFIG" } else { "AGENT_HUB_MCP_CONFIG" }, s(&mcp)),
                ("AGENT_HUB_SELF", a.id.clone()),
                ("AGENT_HUB_USER", user.into()),
                ("AGENT_HUB_TOKEN", token.into()),
                ("AGENT_HUB_URL", format!("http://127.0.0.1:{}", cfg().port)),
                ("AGENT_HUB_HOME", cwd.clone()),
                ("AGENT_HUB_SCRATCHPAD", scratch.clone()),
                ("AGENT_HUB_SKILLS", s(&cfg().skills)),
                // where programs may write a log the hub reads for progress (`<pid>.log`)
                ("AGENT_HUB_PROGRESS", s(&crate::monitor::progress_dir())),
                ("AGENT_HUB_PROJECT", own(&project.id)),
                ("AGENT_HUB_PROJECT_DIR", own(&cwd)),
                ("AGENT_HUB_CWD", cwd),
                ("BLENDER_LEARNING_HOME", s(&cfg().skills.join("blender-learning"))),
                ("TMPDIR", scratch.clone()),
                ("TMP", scratch.clone()),
                ("TEMP", scratch),
            ]
            .map(|(k, v)| (k.to_string(), v)),
        );
        Ok(env)
    }

    // ------------------------------------------------------------ agent-to-agent relay
    pub fn run_context(&self, token: &str) -> Option<RunContext> {
        lock(&self.inner).run_tokens.get(token).cloned()
    }
    pub fn list_for_agents(&self, ctx: &RunContext) -> Value {
        let g = lock(&self.inner);
        g.data
            .order
            .iter()
            .filter_map(|id| g.data.agents.get(id))
            .map(|a| json!({ "id": a.id, "name": a.name, "available": available(a), "busy": g.busy.contains(&key(&ctx.user, &ctx.project, &a.id)) }))
            .collect()
    }

    /// Deliver a message from one agent to another, inside the same user's chats; returns a job id.
    pub fn relay(&'static self, ctx: &RunContext, to: &str, text: &str) -> Res<String> {
        let project = projects::get(&ctx.user, &ctx.project)?;
        let mut g = lock(&self.inner);
        let src = g.agent(&ctx.agent)?.clone();
        let Some(dst) = g.data.agents.get(to) else {
            return Err(format!("Unknown agent \"{to}\". Known: {}", g.data.order.join(", ")));
        };
        if to == base(&ctx.agent) {
            return Err("An agent cannot message itself.".into());
        }
        if !available(dst) {
            return Err(format!("{} is not available (disabled, not connected or rate-limited).", dst.name));
        }
        let k = key(&ctx.user, &ctx.project, to);
        if g.busy.contains(&k) {
            return Err(format!("{} is busy right now (if it messaged you, just reply in your normal answer instead).", dst.name));
        }
        let job = Uuid::new_v4().to_string();
        let now = now_ms();
        g.jobs.retain(|_, j| now - j.at <= JOB_MS);
        g.jobs.insert(job.clone(), Job { user: ctx.user.clone(), done: false, reply: None, error: None, at: now });
        let reply = g.claim(&k, text, &[], Some(src.name.clone()));
        self.user_changed(&mut g, &ctx.user);
        let prompt = format!(
            "[Message from agent \"{0}\" (id: {1}) via Agent Hub. Just answer in your normal response: it is returned to {0} automatically. Do NOT run `agent-hub send` to reply; {0} is waiting on you and can't receive messages right now.]\n\n{text}",
            src.name, src.id
        );
        tokio::spawn(self.relay_turn(k, prompt, reply, project, job.clone()));
        Ok(job)
    }

    async fn relay_turn(&'static self, k: Key, prompt: String, reply: String, project: Project, job: String) {
        let (r, _) = self.execute(&k, &prompt, &reply, Role::Member, &project, false).await;
        let mut g = lock(&self.inner);
        g.busy.remove(&k);
        let error = r.error.clone().unwrap_or_default();
        if r.limited {
            g.park(&k.2, &r);
            if let Some(m) = g.message(&k, &reply) {
                m.role = "system".into();
                m.text = format!("{}Limit reached. {error}", before(&r.text));
            }
            self.changed_in(&mut g);
        }
        g.finish(&k, &reply, &r);
        let text = g.message(&k, &reply).map_or_else(|| error.clone(), |m| m.text.clone());
        let (ok, err) = if r.ok {
            (Some(text), None)
        } else if r.killed.is_some() && !r.text.is_empty() {
            (Some(format!("{}\n\n[{error}]", r.text)), None)
        } else {
            (None, Some(text))
        };
        g.jobs.insert(job, Job { user: k.0.clone(), done: true, reply: ok, error: err, at: now_ms() });
        // what the user queued meanwhile isn't affected by how this went
        self.advance(&mut g, &k, &project, true);
        self.user_changed(&mut g, &k.0);
    }

    pub fn relay_result(&self, ctx: &RunContext, job: &str) -> Res<Value> {
        let g = lock(&self.inner);
        let j = g.jobs.get(job).filter(|j| j.user == ctx.user).ok_or("Unknown or expired job")?;
        let mut v = json!({ "done": j.done, "at": j.at });
        for (k, x) in [("reply", &j.reply), ("error", &j.error)] {
            if let Some(x) = x {
                v[k] = json!(x);
            }
        }
        Ok(v)
    }

    // ------------------------------------------------------------ accounts
    /// Message count across a user's chats (for the Users page).
    pub fn chat_stats(&self, user: &str) -> usize {
        lock(&self.inner).chats_of(user).values().map(|c| c.messages.len()).sum()
    }
    /// Drop a deleted user's in-memory chats and end their runs (files on disk are kept for the admin).
    pub fn forget_user(&self, user: &str) {
        let running = {
            let g = lock(&self.inner);
            g.controllers.iter().filter(|(k, _)| k.0 == user).for_each(|(_, c)| c.cancel());
            g.dirty_users.contains(user) && g.chats.contains_key(user)
        };
        if running {
            self.save_now();
        }
        lock(&self.inner).chats.remove(user);
    }
}

fn full_order(agents: &IndexMap<String, AgentConfig>, wanted: impl Iterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for id in wanted.chain(agents.keys().cloned()) {
        if agents.contains_key(&id) && !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

/// Like `toLocaleString()` in en-US.
fn local_time(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_millis_opt(ms).single().map(|t| t.format("%-m/%-d/%Y, %-I:%M:%S %p").to_string()).unwrap_or_default()
}

// ---------------------------------------------------------------- live progress
impl Running {
    fn set(&mut self, phase: &'static str, label: &str, kind: Option<String>, since: i64) {
        self.act.phase = phase;
        self.act.label = label.into();
        self.act.kind = kind;
        self.act.step_started_at = since;
    }
    /// Show the latest step in progress, or "Thinking…".
    fn refresh(&mut self, c: &Conversation) {
        let found = self.steps.last().and_then(|id| step_of(c, id));
        match found {
            Some(s) => self.set("working", &s.label, Some(s.kind.clone()), s.started_at),
            None => self.set("thinking", "Thinking…", None, now_ms()),
        }
    }
}

/// A step of the chat, newest first (a background task's step may be on an earlier reply).
fn step_of<'a>(c: &'a Conversation, id: &str) -> Option<&'a Step> {
    c.messages.iter().rev().find_map(|m| m.steps.as_ref()?.iter().rev().find(|s| s.id == id))
}
/// Where a step is: (message, step).
fn step_at(c: &Conversation, id: &str) -> Option<(usize, usize)> {
    c.messages.iter().enumerate().rev().find_map(|(i, m)| Some((i, m.steps.as_ref()?.iter().rposition(|s| s.id == id)?)))
}

/// The to-do tools of the CLIs: Claude's TodoWrite, OpenCode's todowrite, Freebuff's write_todos.
fn todos_of(name: &str, input: &Value) -> Option<Vec<Todo>> {
    if !["todowrite", "write_todos", "todo_write"].contains(&name.to_lowercase().as_str()) {
        return None;
    }
    let items = input["todos"].as_array()?;
    Some(
        items
            .iter()
            .take(100)
            .filter_map(|t| {
                let content = [&t["content"], &t["task"], &t["title"], &t["text"]].into_iter().find_map(|v| v.as_str())?;
                let status = match t["status"].as_str() {
                    Some(s) => s.to_string(),
                    None if truthy(&t["completed"]) => "completed".into(),
                    None => "pending".into(),
                };
                let active_form = t["activeForm"].as_str().unwrap_or("").to_string();
                Some(Todo { content: head16(content.trim(), 300).into(), status, active_form: head16(&active_form, 300).into() })
            })
            .collect(),
    )
}

/// Turns a runner's reports into the reply's text and steps.
struct Live {
    hub: &'static Hub,
    k: Key,
    /// the reply being written: a message the agent reads while it works starts a new one
    reply: Mutex<String>,
    role: Role,
}
impl Live {
    fn reply(&self) -> String {
        lock(&self.reply).clone()
    }
}
impl Sink for Live {
    fn text(&self, chunk: &str) {
        let reply = self.reply();
        let mut g = lock(&self.hub.inner);
        let k = &g.place(&self.k, &reply);
        let Some(m) = g.message(k, &reply) else { return };
        m.text.push_str(chunk);
        if let Some(r) = g.running.get_mut(k).filter(|r| r.steps.is_empty() && r.act.phase != "writing") {
            r.set("writing", "Writing the reply…", None, now_ms());
        }
        self.hub.live(k, json!({ "type": "delta", "agentId": k.2, "messageId": reply, "text": chunk }));
    }

    fn tool(&self, ev: ToolEv) {
        let reply = self.reply();
        let mut g = lock(&self.hub.inner);
        let k = &g.place(&self.k, &reply);
        if let (ToolEv::Start { name, input, parent, .. }, Role::Lead) = (&ev, self.role) {
            if is_question_tool(name) {
                self.hub.add_questions(&mut g, k, &reply, parse_questions(input));
            }
            // the agent's own plan (not a sub-agent's) is shown beside the chat
            if let (None, Some(t)) = (parent, todos_of(name, input)) {
                if let Some(c) = g.chats.get_mut(&k.0).and_then(|c| c.get_mut(&chat_key(&k.1, &k.2))) {
                    c.todos = t;
                    self.hub.user_changed(&mut g, &k.0);
                }
            }
        }
        let Inner { chats, running, .. } = &mut *g;
        let Some(c) = chats.get_mut(&k.0).and_then(|c| c.get_mut(&chat_key(&k.1, &k.2))) else { return };
        let Some(ri) = c.messages.iter().rposition(|m| m.id == reply) else { return };
        let mut run = running.get_mut(k);
        let here = len16(&c.messages[ri].text);
        let asked_any = c.messages[ri].questions.as_ref().is_some_and(|q| !q.is_empty());
        let add = |c: &mut Conversation, i: usize, s: Step| {
            let steps = c.messages[i].steps.get_or_insert_default();
            steps.push(s);
            let over = steps.len().saturating_sub(MAX_STEPS);
            steps.drain(..over);
        };
        let mut idle_tools = false;
        // (message, step) shown
        let shown: (usize, Step) = match ev {
            ToolEv::Thought { id, text, offset } => {
                let input = Some(clip(&text, 6000, 0));
                match step_at(c, &id).filter(|(i, _)| *i == ri) {
                    Some((i, j)) => {
                        let s = &mut c.messages[i].steps.as_mut().unwrap()[j];
                        s.input = input;
                        (i, s.clone())
                    }
                    None => {
                        let now = now_ms();
                        let s = Step {
                            id,
                            label: "Thought".into(),
                            kind: "thought".into(),
                            status: "done".into(),
                            started_at: now,
                            ended_at: Some(now),
                            offset: Some(offset.unwrap_or(here)),
                            input,
                            ..Default::default()
                        };
                        add(c, ri, s.clone());
                        (ri, s)
                    }
                }
            }
            ToolEv::Said { id, parent, text } => {
                // a sub-agent's words, on the reply that holds its call
                let Some((i, _)) = step_at(c, &parent) else { return };
                let input = Some(clip(&text, 12_000, 0));
                match step_at(c, &id) {
                    Some((i, j)) => {
                        let s = &mut c.messages[i].steps.as_mut().unwrap()[j];
                        s.input = input;
                        (i, s.clone())
                    }
                    None => {
                        let now = now_ms();
                        let offset = Some(len16(&c.messages[i].text));
                        let s = Step { id, parent: Some(parent), label: "Said".into(), kind: "said".into(), status: "done".into(), started_at: now, ended_at: Some(now), offset, input, ..Default::default() };
                        add(c, i, s.clone());
                        (i, s)
                    }
                }
            }
            ToolEv::OutputFile { id, path } => {
                let Some((i, j)) = step_at(c, &id) else { return };
                let s = &mut c.messages[i].steps.as_mut().unwrap()[j];
                s.extra.insert("outputFile".into(), json!(path));
                (i, s.clone())
            }
            ToolEv::Start { id, name, input, at, offset, parent } => {
                let i = describe_call(&name, &input);
                let s = Step {
                    id: id.clone(),
                    parent,
                    label: i.label,
                    detail: i.detail,
                    kind: i.kind.into(),
                    input: i.input,
                    status: "running".into(),
                    started_at: at.unwrap_or_else(now_ms),
                    offset: Some(offset.unwrap_or(here)),
                    ..Default::default()
                };
                add(c, ri, s.clone());
                if let Some(run) = run.as_deref_mut() {
                    run.steps.retain(|x| *x != id);
                    run.steps.push(id);
                    run.refresh(c);
                }
                (ri, s)
            }
            ToolEv::End { id, error, output } => {
                if let Some(run) = run.as_deref_mut() {
                    if let Some(i) = run.steps.iter().position(|x| *x == id) {
                        run.steps.remove(i);
                        idle_tools = run.steps.is_empty();
                    }
                }
                let Some((i, j)) = step_at(c, &id) else { return };
                let s = &mut c.messages[i].steps.as_mut().unwrap()[j];
                // a call that only went to the background ends with its task
                if !s.background {
                    // a question that made it into the chat isn't a failure, even if the CLI's own form can't open
                    let asked = s.kind == "ask" && asked_any;
                    s.status = if error && !asked { "error" } else { "done" }.into();
                    s.ended_at = Some(now_ms());
                    if asked {
                        s.input = None;
                    } else if !output.is_empty() {
                        // another agent's answer is kept longer than a command's output
                        let reply = s.kind == "agent" || s.kind == "relay";
                        s.output = Some(if reply { clip(&output, 12_000, 2_000) } else { clip_output(&output) });
                    }
                }
                let s = s.clone();
                if let Some(run) = run.as_deref_mut() {
                    run.refresh(c);
                }
                (i, s)
            }
            ToolEv::Task { id, status: None, .. } => {
                let Some((i, j)) = step_at(c, &id) else { return };
                let s = &mut c.messages[i].steps.as_mut().unwrap()[j];
                s.background = true;
                s.status = "running".into();
                s.ended_at = None;
                (i, s.clone())
            }
            ToolEv::Task { id, status: Some(status), output } => {
                let Some((i, j)) = step_at(c, &id) else { return };
                let s = &mut c.messages[i].steps.as_mut().unwrap()[j];
                // calls that never went to the background ended with their call
                if !s.background {
                    return;
                }
                s.status = if status == "completed" { "done" } else { "error" }.into();
                s.ended_at = Some(now_ms());
                s.extra.remove("progress");
                let output = if output.trim().is_empty() && status != "completed" { format!("The task {status}.") } else { output };
                if !output.is_empty() {
                    let reply = s.kind == "agent" || s.kind == "relay";
                    s.output = Some(if reply { clip(&output, 12_000, 2_000) } else { clip_output(&output) });
                }
                let s = s.clone();
                if let Some(run) = run.as_deref_mut() {
                    run.refresh(c);
                }
                (i, s)
            }
        };
        let (i, s) = shown;
        let act = run.as_ref().map(|r| json!(r.act)).unwrap_or(Value::Null);
        let ev = json!({ "type": "step", "agentId": k.2, "messageId": c.messages[i].id, "step": s, "activity": act });
        // without a run going on, steps of background work change the state (no live event updates it otherwise)
        let quiet = run.is_none();
        self.hub.live(k, ev);
        if quiet {
            self.hub.user_changed(&mut g, &k.0);
        }
        if idle_tools && !asked_any && live_session(k).is_none() {
            // other CLIs take a waiting message only between runs: end this one once the running calls finished
            let ck = chat_key(&k.1, &k.2);
            let waiting = g.chats.get(&k.0).and_then(|c| c.get(&ck)).is_some_and(|c| !c.queue.is_empty() && c.resume.is_none());
            if waiting && g.forced.insert(k.clone()) {
                g.steering.insert(k.clone());
                if let Some(c) = g.controllers.get(k) {
                    c.cancel();
                }
            }
        }
    }

    fn taken(&self, uuid: &str) {
        let reply = self.reply();
        let mut g = lock(&self.hub.inner);
        if g.notes.remove(uuid) {
            return;
        }
        let k = g.place(&self.k, &reply);
        let Some(c) = g.chats.get_mut(&k.0).and_then(|c| c.get_mut(&chat_key(&k.1, &k.2))) else { return };
        let Some(qi) = c.queue.iter().position(|q| q.id == uuid) else { return };
        let q = c.queue.remove(qi);
        let now = now_ms();
        let said = ChatMessage {
            id: Uuid::new_v4().to_string(),
            role: "user".into(),
            text: q.text,
            at: now,
            pending: Some(false),
            files: (!q.files.is_empty()).then_some(q.files),
            ..Default::default()
        };
        let ri = c.messages.iter().rposition(|m| m.id == reply && m.pending == Some(true));
        let fresh = ri.is_some_and(|i| c.messages[i].text.trim().is_empty() && c.messages[i].steps.as_ref().is_none_or(|s| s.is_empty()));
        let mut next = None;
        match ri {
            // nothing written yet: the message goes before the reply, which answers it
            Some(i) if fresh => c.messages.insert(i, said),
            // the reply so far ends where the agent read the message; what follows answers it
            Some(i) => {
                let mode = c.messages[i].mode.clone();
                c.messages[i].pending = Some(false);
                c.messages[i].ended_at = Some(now);
                c.messages.push(said);
                let id = Uuid::new_v4().to_string();
                c.messages.push(ChatMessage { id: id.clone(), role: "assistant".into(), at: now, pending: Some(true), steps: Some(vec![]), mode, ..Default::default() });
                next = Some(id);
            }
            // between turns: the session answers it in a turn of its own
            None => c.messages.push(said),
        }
        if let Some(id) = next {
            *lock(&self.reply) = id.clone();
            if let Some(r) = g.running.get_mut(&k) {
                r.act.message_id = id.clone();
            }
            // questions the agent asks go to the reply it is writing
            for ctx in g.run_tokens.values_mut().filter(|x| x.reply == reply) {
                ctx.reply = id.clone();
            }
        }
        self.hub.user_changed(&mut g, &k.0);
    }

    fn open(&self) {
        let mut g = lock(&self.hub.inner);
        let k = g.place(&self.k, &self.reply());
        let now = g.opening.remove(&k).unwrap_or(false);
        // stopped while it started: what waits keeps waiting for the user
        if g.controllers.get(&k).is_none_or(|c| c.is_cancelled()) {
            return;
        }
        let Some(s) = live_session(&k) else { return };
        let Some(c) = g.chats.get_mut(&k.0).and_then(|c| c.get_mut(&chat_key(&k.1, &k.2))) else { return };
        // written while the session was starting; "Send now" on the last of them
        let n = c.queue.iter().filter(|q| !q.sent).count();
        for (i, q) in c.queue.iter_mut().filter(|q| !q.sent).enumerate() {
            q.sent = s.say(&q.id, &prompt_of(&k.0, &q.text, &q.files), now && i + 1 == n);
        }
        self.hub.user_changed(&mut g, &k.0);
    }

    fn ended(&self) {
        let reply = self.reply();
        let mut g = lock(&self.hub.inner);
        let k = g.place(&self.k, &reply);
        if !g.busy.contains(&k) {
            g.pids.remove(&k);
        }
        if let Some(t) = g.tokens.remove(&k) {
            if !g.busy.contains(&k) {
                g.run_tokens.remove(&t);
            }
        }
        let Some(c) = g.chats.get_mut(&k.0).and_then(|c| c.get_mut(&chat_key(&k.1, &k.2))) else { return };
        // nothing goes on in the background now
        let now = now_ms();
        for s in c.messages.iter_mut().flat_map(|m| m.steps.iter_mut().flatten()) {
            if s.background && s.status == "running" {
                s.status = "error".into();
                s.ended_at = Some(now);
                s.extra.remove("progress");
                s.output.get_or_insert_with(|| "Stopped: its session ended.".into());
            }
        }
        // messages it had not read yet wait again
        let resend = c.queue.iter().any(|q| q.sent);
        c.queue.iter_mut().for_each(|q| q.sent = false);
        if resend && !g.busy.contains(&k) {
            if let Ok(p) = projects::get(&k.0, &k.1) {
                g.forced.insert(k.clone());
                self.hub.advance(&mut g, &k, &p, true);
            }
        }
        self.hub.user_changed(&mut g, &k.0);
    }
}

/// A turn that a Claude session starts by itself, mostly when something it ran in the background ended: it gets
/// a reply of its own in the chat.
struct Auto {
    hub: &'static Hub,
    k: Key,
    project: Project,
    role: Role,
}
impl runners::AutoTurn for Auto {
    fn start(&self) -> Option<(Arc<dyn Sink>, tokio::sync::oneshot::Sender<RunResult>)> {
        let hub = self.hub;
        let k = self.k.clone();
        let t0 = now_ms();
        let cancel = CancellationToken::new();
        let reply = {
            let mut g = lock(&hub.inner);
            if g.busy.contains(&k) || !g.chats.contains_key(&k.0) {
                return None;
            }
            g.busy.insert(k.clone());
            let m = g.push(&k, "assistant", "", true);
            m.steps = Some(vec![]);
            let reply = m.id.clone();
            let act = Activity { message_id: reply.clone(), started_at: t0, phase: "thinking", label: "Thinking…".into(), kind: None, step_started_at: t0 };
            g.running.insert(k.clone(), Running { act, steps: vec![] });
            g.controllers.insert(k.clone(), cancel.clone());
            if let Some(t) = g.tokens.get(&k).cloned() {
                if let Some(ctx) = g.run_tokens.get_mut(&t) {
                    ctx.reply = reply.clone();
                }
            }
            hub.user_changed(&mut g, &k.0);
            reply
        };
        let live = Arc::new(Live { hub, k: k.clone(), reply: Mutex::new(reply), role: self.role });
        let (tx, mut rx) = tokio::sync::oneshot::channel::<RunResult>();
        let project = self.project.clone();
        let sink = live.clone();
        tokio::spawn(async move {
            let lost = || RunResult { error: Some("Claude Code ended.".into()), ..Default::default() };
            let r = tokio::select! {
                r = &mut rx => r.unwrap_or_else(|_| lost()),
                _ = cancel.cancelled() => {
                    if let Some(s) = live_session(&k) {
                        s.interrupt();
                    }
                    let mut r = rx.await.unwrap_or_else(|_| lost());
                    r.ok = false;
                    r.killed = Some(crate::proc::Killed::Stopped);
                    r.error = Some("Stopped by you.".into());
                    r
                }
            };
            let reply = live.reply();
            hub.wrap_up(&k, &reply, &r, t0, &project).await;
            let mut g = lock(&hub.inner);
            g.busy.remove(&k);
            g.controllers.remove(&k);
            g.finish(&k, &reply, &r);
            if !r.ok && r.limited && r.killed.is_none() {
                g.park(&k.2, &r);
                hub.changed_in(&mut g);
            }
            hub.advance(&mut g, &k, &project, r.ok);
            hub.user_changed(&mut g, &k.0);
        });
        Some((sink, tx))
    }
}

// ---------------------------------------------------------------- what agents are told
/// What an agent is told about the hub, the user and the folders it may use.
fn preamble(g: &Inner, user: &str, a: &AgentConfig, role: Role, project: &Project) -> String {
    let home = projects::dir(user, project).display().to_string();
    let scope = projects::scope(project);
    let mut v = vec![format!("You are \"{}\" (id: {}) inside Agent Hub, working for the user \"{user}\".", a.name, a.id)];
    v.extend(team_preamble(g, user, a, role, project, &home));
    if !project.personal {
        v.extend([
            String::new(),
            format!("Project sandbox: \"{}\" (id {}) at {home}.", project.name, project.id),
            format!("Your working directory is {home}: this is a git repository for this project (files, branches, commits, remotes). Work on the project inside it unless the user says otherwise. It also has the same hub link as every sandbox: the `agent-hub` CLI and token for messaging the other agents, shared MCP servers and shared skills."),
        ]);
    }
    let whose = if project.personal { format!("{user}'s private folder") } else { format!("the project's folder, private to {user}") };
    let uploads = if project.personal { "uploads" } else { ".agent-hub/uploads" };
    let elsewhere = if project.personal { format!("projects under {home}/projects") } else { format!("other projects and folders outside {home}") };
    v.extend([
        String::new(),
        "Files:".into(),
        format!("- {home} — {whose}, and your working directory. Save everything you make here (organise it in sub-folders). Files attached to messages are under {home}/{uploads}."),
        format!("- {} (also $TMPDIR) — persistent scratchpad for temporary files. Never write to /tmp.", scratch_for(user, &a.id, &scope).display()),
        format!("- Other users' folders under {} are private: never read, list or change them.", cfg().users.display()),
        format!("- {user}'s {elsewhere} are off limits in this chat: don't read, list or change them."),
    ]);
    v.extend(toolbox_lines());
    if role == Role::Lead {
        v.push(format!("Asking {user}: when you can't go on without a decision that is {user}'s to make, run `agent-hub ask \"<question>\" --option \"<choice>\" --option \"<choice>: <what it means>\"` (add --multi if several can apply; run it once per question; options are optional). It shows a form in the chat. Then end your turn right away: the answer arrives as the next message. Don't use a built-in question tool, and don't ask about things you can decide yourself."));
    }
    v.push("Replies are shown as Markdown.".into());
    v.push("When you create or change files, give their full paths in your reply: the hub turns them into view/download links.".into());

    let apps = artcraft::installed(&g.data.apps);
    if !apps.is_empty() || cfg().blender_mcp.is_some() {
        v.extend(source_files(user));
    }
    if !apps.is_empty() {
        v.extend([String::new(), "ArtCraft apps (shared MCP servers named after each app; use them, not hand-written scripts, for these jobs, and save each app's own project file):".into()]);
        v.extend(apps.iter().map(|x| format!("- {}: {}", x.id, x.purpose)));
        v.push(format!("They run headless and only reach {home}. Always pass absolute paths. Check your work with the app's inspect/render tools before you report it done."));
    }
    let services = live_services(g);
    if !services.is_empty() {
        v.extend([String::new(), "Online services (MCP servers on the hub owner's accounts; they spend real credits, so check prices first when a tool offers it and say what you spent):".into()]);
        v.extend(services.iter().map(|c| format!("- {}: {}", c.id, c.purpose)));
        v.push(format!("Download what they generate into {home} so the user and the ArtCraft apps can use it."));
    }
    if cfg().blender_mcp.is_some() {
        v.extend([String::new(), "Blender (MCP server named blender; shared by every agent): use its blender_run_python / blender_run_script / blender_render tools for 3D scenes, models, animation and rendering. Every scene is saved as a .blend in the project (e.g. sources/scenes/shot07.blend), and that file is the work: open it, change it with a few lines of bpy, save it. Blender runs headless with --factory-startup; use absolute paths inside your allowed folders and the blender-learning skill's helpers when useful.".into()]);
        if on_path("bl") {
            v.push("Keep the shared MCP server for short jobs. Change a saved scene with your own headless Blender: `bl sources/scenes/shot07.blend scripts/edit_shot07.py` opens the file, runs the few lines in the script and those save it (bx.save_scene() keeps a backup copy and gathers outside media into sources/media/). Render shots and films from the saved .blend (film-pipeline's render_frames.py --blend …), started with `job start` and wrapped in `gpu-run`; enable the GPU in every script, because --factory-startup forgets it.".into());
        }
    }
    if cfg().browser_mcp.is_some() {
        v.extend([String::new(), "The user's own browsers (MCP server named browser): when the user wants something done in their browser, on a site they are signed in to, or a page only their browser can open, use browser_list, then browser_snapshot / browser_click / browser_type / browser_screenshot. Zen and Brave connect through the Agent Hub extension; if none is connected, tell the user to open the extension's popup and pair it. These are the user's real accounts: never buy, post, send, delete or change settings unless they asked for exactly that. The user may force their own font on every page; browser_screenshot and browser_eval switch the site's own fonts back on for a few seconds, so judge typography and layout from those, not from what the user describes seeing.".into()]);
    }
    v.extend(skills::preamble());
    v.join("\n")
}

/// The user edits the work by hand in Blender and the ArtCraft apps: what lives in their files, not in code.
fn source_files(user: &str) -> Vec<String> {
    vec![
        String::new(),
        format!("Source files ({user} opens and edits the work by hand, so it must live in files Blender and the ArtCraft apps open, never only in code):"),
        "- Every piece of work is a file of the app made for it, and that file is the source: a .blend for 3D, animation and Blender edits; a FilmCraft .fcproj for video edits; an EffectCraft .ecproj for titles and motion graphics; a SoundCraft .scraft for music edits and mixes; a PhotoCraft .psd with named layers for images; VectorCraft .svg for logos and vector art; WordCraft .docx, GridCraft .xlsx, DeckCraft .pptx and DesignCraft layouts for documents. MP4s, PNGs, WAVs and PDFs are exports of those files, made from them again after every change.".into(),
        "- Build and change the work in those files: through the app's MCP tools, or with a few lines of bpy that open the saved .blend, change it and save it. A script that builds a whole scene, edit or picture from nothing is not a source: don't keep the work in one, and don't make final output with one (ffmpeg or Python assembling a film, titles drawn by code, a scene rebuilt on every run). If something can only be done in code, do it in code once and save the result into the app's file.".into(),
        "- Make the files easy to edit by hand: clear names for objects, collections, materials, layers, tracks, clips and markers; real keyframes, not drivers, handlers or expressions that only work while a script runs; modifiers and node setups left live, not applied; images, footage and sound next to the file with relative paths; one file per shot or piece, and the edit that brings them together in FilmCraft or Blender's video editor.".into(),
        "- Python is for what the apps can't do: analysis (beats, timings, QA), batch exports and renders of the saved files, and short edits of a file. Keep it short and never the only copy of anything. When a skill's kit draws its look in Python, render its parts (background, overlays, text) as separate clips and put them together in a FilmCraft or EffectCraft project, with the text kept editable there.".into(),
        "- Folders, the same in every project (project-workflow skill, \"Folders\"): sources/ for those files (sources/scenes, edit, titles, sound, images, docs) and sources/media/ for every image, texture, footage, sound, font and rendered clip they use; out/ for deliverables only (versioned exports); scripts/ for all code; work/ for frames, tests and anything that can be made again; backups/ for earlier copies of sources. Notes stay at the top.".into(),
        "- The sources folder must open complete on its own when it is downloaded: every file a source uses lies inside sources/media/ and is reached by a relative path, never in out/, work/, uploads, the cache or another project. Copy material into sources/media/ before you use it; encode rendered shots and titles into sources/media/ for the edit. bx.save_scene() does this for .blend files; before you report work done, run `python3 $AGENT_HUB_SKILLS/project-workflow/scripts/sources_check.py sources` (--fix copies outside files in and relinks them) until it finds nothing missing.".into(),
        format!("- {user} may have changed a file by hand since you last saved it: open it and work from what is in it now, keep their changes, and never write a file over them from a script or an older copy. Before a big change keep a backup copy (project-workflow skill)."),
        "- When you report work, give the path of each source file next to its exports.".into(),
    ]
}

/// What every sandbox has installed, and how agents share downloads, long jobs and the GPU. Only what this hub
/// has: the image sets AGENT_HUB_TOOLBOX and AGENT_HUB_CACHE, a native hub may have neither.
fn toolbox_lines() -> Vec<String> {
    let mut v = Vec::new();
    if var("AGENT_HUB_TOOLBOX").is_some() {
        v.push("- Installed in every sandbox, so use them and don't download them again: python3 (3.13) with numpy, scipy, Pillow (shapes Arabic), OpenCV, soundfile, librosa, pyloudnorm, faster-whisper, python-docx, python-pptx, openpyxl, pypdf, fontTools, matplotlib and yt-dlp; uv; Node.js with puppeteer-core and headless Chromium ($CHROME_PATH); ffmpeg and ffprobe (NVENC on the GPU), ImageMagick, sox, poppler-utils, jq, ps. Arabic and display fonts are installed (fc-list). The toolbox skill lists everything.".to_string());
    }
    if let Some(c) = var("AGENT_HUB_CACHE") {
        v.push(format!("- Downloads are shared by every project in {c}: pip, uv and npm packages, and Hugging Face models such as Whisper. Put extra Python packages in a project venv (`uv venv --system-site-packages`, then `uv pip install …`) and any other program you fetch in {c}/tools (its bin/ is on PATH), never in the project or the scratchpad."));
    }
    if on_path("job") {
        v.push("- Anything that runs longer than a few minutes (renders, encodes, downloads): start it with `job start <name> -- <command>`. It keeps running after your turn and logs in the project: `job list`, `job log <name>`, `job wait <name>`, `job stop <name>`. Make long jobs restartable (skip outputs that already exist).".into());
        v.push("- When a job ends and you have not looked at it since, the hub tells you in this chat. So don't sit waiting for a long job: go on with other work, or end your turn and say that you will be told. Whether something still runs is what `job list` or `job wait` say (running, or the exit code), never the end of a log: `tail`, `head` and `grep` on a log can't tell a finished job from a quiet one. Never wait with `tail -f` (it doesn't end when the job does), and don't detach long work yourself with nohup, setsid or `&`: nothing reports back when that ends.".into());
    }
    if on_path("gpu-run") {
        v.push("- The GPU is shared by every project and agent: run GPU-heavy work (renders, NVENC encodes of a whole film, CUDA) as `gpu-run <command>`, which lets one such job run at a time; `gpu-run --status` shows who has it. Never stop processes that aren't yours.".into());
    }
    if skills::names().iter().any(|n| n == "project-workflow") {
        v.push("- Working method: load the project-workflow skill at the start of a project or session. Keep README.md, AGENTS.md and HANDOFF.md current, write the user's corrections down as dated rules, back up before you change working files, test before long runs, and check the result yourself before you say it is done.".into());
    }
    if !v.is_empty() {
        v.splice(0..0, [String::new(), "Tools and working method:".into()]);
    }
    v
}

/// Whether a command is on this process's PATH (agents inherit it).
fn on_path(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

fn live_services(g: &Inner) -> Vec<&'static crate::connectors_list::Connector> {
    connectors::status().into_iter().filter(|(c, on, _)| *on && g.data.connectors.iter().any(|x| x == c.id)).map(|x| x.0).collect()
}

/// How this agent works with the others: team lead, team member, or on request only.
fn team_preamble(g: &Inner, user: &str, a: &AgentConfig, role: Role, project: &Project, home: &str) -> Vec<String> {
    if role == Role::Member {
        return vec![
            "You are a member of a team: the lead agent gave you one part of the user's request.".into(),
            format!("Do your part completely and well, save what you make under {home}, and reply with a short summary, the full paths of your files and anything the lead must know. Don't hand work back or to others."),
        ];
    }
    let apps: Vec<&str> = artcraft::installed(&g.data.apps).iter().map(|x| x.id).collect();
    let services: Vec<&str> = live_services(g).iter().map(|c| c.id).collect();
    let part = |name: &str, l: &[&str]| if l.is_empty() { String::new() } else { format!(" · {name}: {}", l.join(", ")) };
    let describe = |o: &AgentConfig| format!("- {}: {}{}{}", o.id, o.name, part("apps", &apps), part("services", &services));
    let others = g.others(&a.id);
    // agents that can take work for this user right now
    let team: Vec<_> = others.iter().filter(|o| available(o) && !g.busy.contains(&key(user, &project.id, &o.id))).collect();
    if !g.data.team_mode || team.is_empty() {
        let mut v = vec!["To ask another agent something, run `agent-hub send <agent-id> \"<message>\"` (waits for the reply). Other agents:".to_string()];
        v.extend(others.iter().map(|o| format!("{}{}", describe(o), if available(o) { "" } else { " (currently unavailable)" })));
        if others.is_empty() {
            v.push("- (none)".into());
        }
        v.push("Only message another agent when the user asks you to or it clearly helps the task.".into());
        return v;
    }
    let mut v = vec![
        String::new(),
        format!("TEAM MODE — a standing rule from {user}: every request is done by the whole team, without them asking."),
        "You lead this request. Your teammates, free right now:".into(),
    ];
    v.extend(team.iter().map(|o| describe(o)));
    v.extend([
        "How to work:".into(),
        "1. Make a short plan that splits the request into parts that can run in parallel. Give EVERY teammate at least one meaningful, self-contained part (a sub-task, a section, research, a draft, data, or an independent check of the result), matching what each is good at. Keep the hardest or most central part yourself.".into(),
        "2. Hand each part off without waiting:  agent-hub send --no-wait <agent-id> \"<brief>\"   (prints a job id)".into(),
        format!("   A brief must stand alone: the goal, inputs with absolute paths, exactly what to produce, where to save it (under {home}) and what to put in the reply."),
        "3. Do your own part while they work, then collect their results:  agent-hub wait <job-id> [<job-id> …]".into(),
        format!("4. Check their work (open the files), fix or redo what's wrong, combine everything, and answer {user} once, saying briefly who did what."),
        "Small requests still involve the team: give teammates a quick part such as a second opinion or a check, with a short brief. If a teammate fails or isn't available, do its part yourself.".into(),
    ]);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_accounts() {
        assert!(is_claude_account("claude-2") && is_claude_account("claude-12"));
        assert!(!is_claude_account("claude") && !is_claude_account("claude-") && !is_claude_account("claude-x") && !is_claude_account("claude~ab"));
        assert!(claude_dir("claude").is_none());
        assert!(claude_dir("claude-3").unwrap().ends_with("accounts/claude-3"));
        let a = merge_agent(claude_account("claude-3"), &json!({"name": "Work account", "enabled": true, "kind": "opencode"}));
        assert_eq!((a.name.as_str(), a.kind.as_str(), a.enabled), ("Work account", "claude", true));
    }

    #[test]
    fn old_state_is_kept() {
        let def = default_agents().remove(0);
        let saved = json!({"name":"My Claude","model":"opus","enabled":true,"connected":true,"connectInfo":null,"kind":"x","note":"mine","messages":[1],"busy":true,"lastCheck":12.5});
        let a = merge_agent(def, &saved);
        assert_eq!((a.name.as_str(), a.model.as_str(), a.enabled, a.kind.as_str()), ("My Claude", "opus", true, "claude"));
        assert_eq!((a.connect_info.as_str(), a.last_check), ("Not checked yet", Some(12)));
        assert_eq!(a.extra.keys().collect::<Vec<_>>(), ["note"]);
    }

    #[test]
    fn interrupted_messages() {
        let (c, clean) = parse_conversation(&json!({"sessionId":"s","messages":[
            {"id":"1","role":"user","text":"hi","at":1.5},
            {"id":"2","role":"assistant","text":"","at":2,"pending":true,"steps":[{"id":"a","label":"x","kind":"tool","status":"running","startedAt":1}],"later":1}]}));
        assert!(clean);
        assert_eq!(c.session_id.as_deref(), Some("s"));
        let m = &c.messages[1];
        assert_eq!((m.text.as_str(), m.pending, m.steps.as_ref().unwrap()[0].status.as_str()), ("(interrupted)", Some(false), "error"));
        assert_eq!(m.extra["later"], 1);
        assert!(!parse_conversation(&json!({"messages":[{"nope":1}]})).1);
    }
}
