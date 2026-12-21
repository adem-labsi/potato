//! Claude Code as a session: one process per chat, fed the chat's messages on its input (stream-json), as the
//! Claude Code terminal works. A message sent while Claude works reaches it at its next step; "Send now" moves
//! what the turn waits on to the background instead of killing it; Stop ends the turn but not what runs in the
//! background; and a background command or sub-agent that ends starts a turn of its own in the same chat.
//! The process ends once a turn is over and nothing waits or runs in the background.
use crate::config::cfg;
use crate::js::*;
use crate::proc::{self, args, Killed, Spec};
use crate::runners::{
    get, killed_note, list, nonempty_str, parse_reset, pick, task_output, AutoTurn, Job, RunResult, Sink, ToolEv, LIMIT,
    MAX_BUFFER,
};
use crate::steps::output_text;
use regex::Regex;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

static SESSIONS: LazyLock<Mutex<HashMap<String, Arc<Session>>>> = LazyLock::new(Default::default);
static OUTPUT_FILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"Output is being written to: (\S+?)\.?(?:\s|$)").unwrap());

/// The running session of a chat, if any.
pub fn session(slot: &str) -> Option<Arc<Session>> {
    lock(&SESSIONS).get(slot).filter(|s| !lock(&s.st).closed).cloned()
}

pub struct Session {
    slot: String,
    tx: mpsc::UnboundedSender<String>,
    st: Mutex<State>,
    pub pid: Arc<AtomicU32>,
    kill: CancellationToken,
    /// the CLI moves what a turn waits on to the background for a message (interrupt with send_now)
    send_now: AtomicBool,
    auto: Option<Arc<dyn AutoTurn>>,
    requests: AtomicU64,
    effort: String,
    system: String,
}

struct State {
    /// the input is closed: the process ends, it takes no more messages
    closed: bool,
    in_turn: bool,
    /// who gets the outcome of the turn under way
    waiter: Option<oneshot::Sender<RunResult>>,
    /// where the turn's progress goes
    sink: Arc<dyn Sink>,
    model: String,
    plan: bool,
    /// messages sent that the CLI has not taken in yet
    sent: Vec<String>,
    /// background tasks (task ids) still running
    bg: HashSet<String>,
    /// task id → the tool call that started it
    calls: HashMap<String, String>,
    session: Option<String>,
    thoughts: usize,
    t: Turn,
}

/// What one turn produced so far.
#[derive(Default)]
struct Turn {
    text: String,
    /// text of the current block that already arrived piece by piece
    streamed: String,
    model: String,
    context: i64,
    blocked: bool,
    resets: Option<i64>,
    compacted: bool,
    /// the last words of each sub-agent, by the call that started it
    said: HashMap<String, String>,
}

enum Call {
    Text(String),
    Tool(ToolEv),
    Taken(String),
}

fn user_line(uuid: &str, text: &str, now: bool) -> String {
    let mut v = json!({
        "type": "user", "uuid": uuid, "session_id": "", "parent_tool_use_id": null,
        "message": { "role": "user", "content": [{ "type": "text", "text": text }] },
    });
    if now {
        v["priority"] = json!("now");
    }
    v.to_string()
}

/// Runs a turn: in the chat's session when it has one, otherwise in a new one.
pub async fn run(job: Job, sink: Arc<dyn Sink>) -> RunResult {
    let uuid = Uuid::new_v4().to_string();
    let slot = job.slot.clone().unwrap_or_else(|| uuid.clone());
    if let Some(s) = session(&slot) {
        if let Some(rx) = s.attach(&job, sink.clone(), &uuid) {
            sink.open();
            return s.wait(rx, &job).await;
        }
    }
    let (s, rx) = Session::start(&job, sink.clone(), slot, &uuid);
    sink.open();
    s.wait(rx, &job).await
}

impl Session {
    fn start(job: &Job, sink: Arc<dyn Sink>, slot: String, uuid: &str) -> (Arc<Self>, oneshot::Receiver<RunResult>) {
        let (tx, rx_in) = mpsc::unbounded_channel();
        let (done, rx) = oneshot::channel();
        let s = Arc::new(Session {
            slot: slot.clone(),
            tx,
            st: Mutex::new(State {
                closed: false,
                in_turn: true,
                waiter: Some(done),
                sink,
                model: job.model.clone(),
                plan: job.plan,
                sent: vec![uuid.to_string()],
                bg: HashSet::new(),
                calls: HashMap::new(),
                session: job.session.clone(),
                thoughts: 0,
                t: Turn::default(),
            }),
            pid: job.pid.clone().unwrap_or_default(),
            kill: CancellationToken::new(),
            send_now: AtomicBool::new(false),
            auto: job.auto.clone(),
            requests: AtomicU64::new(0),
            effort: job.effort.clone(),
            system: job.system.clone(),
        });
        let _ = s.tx.send(user_line(uuid, &job.prompt, false));
        if let Some(old) = lock(&SESSIONS).insert(slot, s.clone()) {
            // one that was closing: it finishes on its own
            drop(old);
        }
        let me = s.clone();
        let job = job.clone();
        tokio::spawn(async move { me.process(job, rx_in).await });
        (s, rx)
    }

    async fn process(self: Arc<Self>, job: Job, rx_in: mpsc::UnboundedReceiver<String>) {
        let mut a = args(&[
            "-p", "--input-format", "stream-json", "--output-format", "stream-json", "--include-partial-messages",
            "--verbose", "--replay-user-messages",
            // without this, thinking blocks arrive empty
            "--settings", r#"{"showThinkingSummaries":true}"#,
        ]);
        a.extend(if job.plan { args(&["--permission-mode", "plan"]) } else { args(&["--dangerously-skip-permissions"]) });
        let mut opt = |k: &str, v: &str| {
            if !v.is_empty() {
                a.extend([k.to_string(), v.to_string()]);
            }
        };
        opt("--model", &job.model);
        opt("--effort", &job.effort);
        opt("--resume", job.session.as_deref().unwrap_or(""));
        opt("--append-system-prompt", &job.system);
        opt("--mcp-config", get(&job.env, "AGENT_HUB_MCP_CONFIG").unwrap_or(""));
        if job.fork && job.session.is_some() {
            a.push("--fork-session".into());
        }
        let me = self.clone();
        let mut on_line = move |line: &str| me.line(line);
        let out = proc::run(Spec {
            cmd: "claude",
            args: &a,
            cwd: &crate::runners::cwd_of(&job.env),
            env: &job.env,
            // the session lives as long as its work; each turn has its own time limit
            timeout: Duration::from_secs(30 * 86_400),
            cancel: Some(self.kill.clone()),
            on_line: Some(&mut on_line),
            on_err: None,
            max: MAX_BUFFER,
            stdin: Some(rx_in),
            pid: Some(&self.pid),
        })
        .await;
        // it ends only once nothing runs in the background: what is left over has no one to report to
        proc::group(self.pid.load(Ordering::Relaxed), libc::SIGKILL);
        // a newer session may already have this chat: then what is left to do is the newer one's
        let replaced = {
            let mut g = lock(&SESSIONS);
            let mine = g.get(&self.slot).is_some_and(|s| Arc::ptr_eq(s, &self));
            if mine {
                g.remove(&self.slot);
            }
            !mine && g.contains_key(&self.slot)
        };
        let (waiter, sink, text, session) = {
            let mut st = lock(&self.st);
            st.closed = true;
            st.in_turn = false;
            (st.waiter.take(), st.sink.clone(), std::mem::take(&mut st.t.text), st.session.clone())
        };
        if let Some(w) = waiter {
            let mut r = RunResult { text, session_id: session, ..Default::default() };
            match out.killed {
                Some(k) => {
                    r.killed = Some(k);
                    r.error = Some(killed_note(k));
                }
                None => {
                    r.limited = LIMIT.is_match(&out.stderr);
                    r.reset_at = parse_reset(&out.stderr);
                    let code = out.code.map_or("null".into(), |c| c.to_string());
                    r.error = Some(pick(&[&out.stderr, &format!("Claude Code ended (exit code {code}).")], 2000));
                }
            }
            let _ = w.send(r);
        }
        if !replaced {
            sink.ended();
        }
    }

    /// Waits for the turn's outcome. Stop, or the time limit, ends the turn (not the session).
    async fn wait(self: &Arc<Self>, mut rx: oneshot::Receiver<RunResult>, job: &Job) -> RunResult {
        let lost = |s: &Self| RunResult { session_id: lock(&s.st).session.clone(), error: Some("Claude Code ended.".into()), ..Default::default() };
        let why = tokio::select! {
            r = &mut rx => return r.unwrap_or_else(|_| lost(self)),
            _ = job.cancel.cancelled() => Killed::Stopped,
            _ = tokio::time::sleep(cfg().agent_timeout) => Killed::Timeout,
        };
        self.interrupt();
        let mut r = match tokio::time::timeout(Duration::from_secs(20), &mut rx).await {
            Ok(r) => r.unwrap_or_else(|_| lost(self)),
            Err(_) => {
                // it doesn't answer: end it
                self.kill.cancel();
                rx.await.unwrap_or_else(|_| lost(self))
            }
        };
        r.ok = false;
        r.limited = false;
        r.killed = Some(why);
        r.error = Some(killed_note(why));
        r
    }

    /// The next turn of the chat, in this session; None when it takes no more messages.
    fn attach(&self, job: &Job, sink: Arc<dyn Sink>, uuid: &str) -> Option<oneshot::Receiver<RunResult>> {
        let mut st = lock(&self.st);
        if st.closed || st.waiter.is_some() {
            return None;
        }
        // a different effort or setup needs a new process: only while nothing runs in this one
        if (job.effort != self.effort || job.system != self.system) && !st.in_turn && st.bg.is_empty() && st.sent.is_empty() {
            st.closed = true;
            let _ = self.tx.send(String::new());
            return None;
        }
        let (done, rx) = oneshot::channel();
        st.waiter = Some(done);
        st.sink = sink;
        if !st.in_turn {
            st.in_turn = true;
            st.t = Turn::default();
        }
        if job.model != st.model && !job.model.is_empty() {
            st.model = job.model.clone();
            self.request(json!({ "subtype": "set_model", "model": job.model }));
        }
        if job.plan != st.plan {
            st.plan = job.plan;
            let mode = if job.plan { "plan" } else { "bypassPermissions" };
            self.request(json!({ "subtype": "set_permission_mode", "mode": mode }));
        }
        st.sent.push(uuid.to_string());
        let _ = self.tx.send(user_line(uuid, &job.prompt, false));
        Some(rx)
    }

    fn request(&self, req: Value) {
        let n = self.requests.fetch_add(1, Ordering::Relaxed);
        let _ = self.tx.send(json!({ "type": "control_request", "request_id": format!("hub-{n}"), "request": req }).to_string());
    }

    /// A message for the agent while it works: it reads it at its next step. `now`: as soon as possible,
    /// moving what it waits on to the background. False when the session takes no more messages.
    pub fn say(&self, uuid: &str, text: &str, now: bool) -> bool {
        let mut st = lock(&self.st);
        if st.closed {
            return false;
        }
        st.sent.push(uuid.to_string());
        let fallback = now && !self.send_now.load(Ordering::Relaxed);
        let _ = self.tx.send(user_line(uuid, text, fallback));
        if now && !fallback {
            self.request(json!({ "subtype": "interrupt", "send_now": true, "message_uuid": uuid }));
        }
        true
    }
    /// "Send now" on a message already sent.
    pub fn hurry(&self, uuid: &str) {
        if self.send_now.load(Ordering::Relaxed) {
            self.request(json!({ "subtype": "interrupt", "send_now": true, "message_uuid": uuid }));
        } else {
            self.interrupt();
        }
    }
    /// Take back a message the agent has not read yet.
    pub fn take_back(&self, uuid: &str) {
        lock(&self.st).sent.retain(|x| x != uuid);
        self.request(json!({ "subtype": "cancel_async_message", "message_uuid": uuid }));
    }
    /// Ends the turn under way; what runs in the background goes on.
    pub fn interrupt(&self) {
        self.request(json!({ "subtype": "interrupt" }));
    }
    /// Stops one background command or sub-agent, by the tool call that started it.
    pub fn stop_task(&self, call: &str) -> bool {
        let st = lock(&self.st);
        let Some(task) = st.calls.iter().find(|(_, c)| *c == call).map(|(t, _)| t.clone()) else { return false };
        self.request(json!({ "subtype": "stop_task", "task_id": task }));
        true
    }
    /// Ends the session and everything it runs.
    pub fn end(&self) {
        self.kill.cancel();
    }
    pub fn background_count(&self) -> usize {
        lock(&self.st).bg.len()
    }

    /// Closes the input when the session has nothing left to do; it then ends.
    fn close_if_idle(st: &mut State, tx: &mpsc::UnboundedSender<String>) {
        if !st.closed && !st.in_turn && st.sent.is_empty() && st.bg.is_empty() && st.waiter.is_none() {
            st.closed = true;
            let _ = tx.send(String::new());
        }
    }

    fn line(self: &Arc<Self>, line: &str) {
        let Some(ev) = parse_json::<Value>(line) else { return };
        // a turn the session starts by itself: the hub gives it a reply first
        let starts = ev["type"] == "assistant" || ev["type"] == "stream_event" || (ev["type"] == "system" && ev["subtype"] == "init");
        if starts && !lock(&self.st).in_turn {
            let got = self.auto.as_ref().and_then(|a| a.start());
            let mut st = lock(&self.st);
            if !st.in_turn {
                st.in_turn = true;
                st.t = Turn::default();
                if let Some((sink, done)) = got {
                    st.sink = sink;
                    st.waiter = Some(done);
                }
            }
        }
        let mut calls = vec![];
        let (sink, finished) = {
            let mut st = lock(&self.st);
            let finished = self.event(&mut st, &ev, &mut calls);
            (st.sink.clone(), finished)
        };
        for c in calls {
            match c {
                Call::Text(t) => sink.text(&t),
                Call::Tool(e) => sink.tool(e),
                Call::Taken(u) => sink.taken(&u),
            }
        }
        if let Some((w, r)) = finished {
            let _ = w.send(r);
        }
        if ev["type"] == "system" && ev["subtype"] == "task_notification" {
            // the CLI usually starts a turn about it; when it doesn't, the session ends after a while
            let me = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(30)).await;
                let mut st = lock(&me.st);
                Self::close_if_idle(&mut st, &me.tx);
            });
        }
    }

    /// Reads one event; returns the turn's outcome when it ended.
    fn event(&self, st: &mut State, ev: &Value, calls: &mut Vec<Call>) -> Option<(oneshot::Sender<RunResult>, RunResult)> {
        if let Some(s) = nonempty_str(&ev["session_id"]) {
            st.session = Some(s.into());
        }
        let content = list(&ev["message"]["content"]);
        let sub = nonempty_str(&ev["parent_tool_use_id"]).map(String::from);
        match (ev["type"].as_str().unwrap_or(""), ev["subtype"].as_str().unwrap_or("")) {
            ("system", "init") => {
                if ev.to_string().contains("interrupt_send_now_v1") {
                    self.send_now.store(true, Ordering::Relaxed);
                }
            }
            ("stream_event", _) if sub.is_none() => {
                let e = &ev["event"];
                let t = &mut st.t;
                if e["type"] == "message_start" {
                    t.streamed.clear();
                } else if let (true, Some(d)) = (e["delta"]["type"] == "text_delta", nonempty_str(&e["delta"]["text"])) {
                    let chunk = format!("{}{d}", if t.text.is_empty() || !t.streamed.is_empty() { "" } else { "\n\n" });
                    t.streamed += d;
                    t.text += &chunk;
                    calls.push(Call::Text(chunk));
                }
            }
            ("rate_limit_event", _) => {
                let i = &ev["rate_limit_info"];
                // one event per kind of limit: a later "allowed" one doesn't lift a limit that was reached
                if i["status"] == "rejected" && !truthy(&i["isUsingOverage"]) {
                    st.t.blocked = true;
                    st.t.resets = st.t.resets.max(i["resetsAt"].as_i64().map(|s| s * 1000));
                }
            }
            ("system", "compact_boundary") => st.t.compacted = true,
            ("system", "task_started") => {
                if let (Some(task), Some(call)) = (nonempty_str(&ev["task_id"]), nonempty_str(&ev["tool_use_id"])) {
                    st.calls.insert(task.into(), call.into());
                    if truthy(&ev["is_backgrounded"]) {
                        st.bg.insert(task.into());
                        calls.push(Call::Tool(ToolEv::Task { id: call.into(), status: None, output: String::new() }));
                    }
                }
            }
            ("system", "task_updated") => {
                // moved to the background later: by "Send now", or by the CLI after a while
                let task = js_str(&ev["task_id"]);
                if ev["patch"]["is_backgrounded"] == true && st.bg.insert(task.clone()) {
                    if let Some(call) = st.calls.get(&task) {
                        calls.push(Call::Tool(ToolEv::Task { id: call.clone(), status: None, output: String::new() }));
                    }
                }
            }
            ("system", "background_tasks_changed") => {
                st.bg = list(&ev["tasks"]).iter().filter_map(|t| nonempty_str(&t["task_id"]).map(String::from)).collect();
            }
            ("system", "task_notification") => {
                if let Some(call) = nonempty_str(&ev["tool_use_id"]) {
                    st.bg.remove(&js_str(&ev["task_id"]));
                    let out = st.t.said.remove(call).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| {
                        let file = nonempty_str(&ev["output_file"]).map(task_output).unwrap_or_default();
                        if file.trim().is_empty() { js_str(&ev["summary"]) } else { file }
                    });
                    calls.push(Call::Tool(ToolEv::Task { id: call.into(), status: Some(js_str(&ev["status"])), output: out }));
                }
            }
            ("assistant", _) => {
                let m = &ev["message"];
                if sub.is_none() && m["usage"].is_object() && m["model"] != "<synthetic>" {
                    let n = |k: &str| m["usage"][k].as_i64().unwrap_or(0);
                    st.t.model = js_str(&m["model"]);
                    st.t.context = n("input_tokens") + n("cache_read_input_tokens") + n("cache_creation_input_tokens") + n("output_tokens");
                }
                for (i, c) in content.iter().enumerate() {
                    match (c["type"].as_str(), &sub) {
                        (Some("thinking"), None) => {
                            let t = js_str(&c["thinking"]);
                            if !t.trim().is_empty() {
                                calls.push(Call::Tool(ToolEv::Thought { id: format!("thought-{}", st.thoughts), text: t, offset: None }));
                                st.thoughts += 1;
                            }
                        }
                        // a sub-agent's own words go to its card, not the reply
                        (Some("text"), Some(p)) => {
                            if let Some(t) = nonempty_str(&c["text"]) {
                                st.t.said.insert(p.clone(), t.into());
                                let id = format!("said-{}-{i}", js_str(&m["id"]));
                                calls.push(Call::Tool(ToolEv::Said { id, parent: p.clone(), text: t.into() }));
                            }
                        }
                        (Some("text"), None) => {
                            if let Some(t) = nonempty_str(&c["text"]) {
                                let tt = &mut st.t;
                                let chunk = match t.strip_prefix(tt.streamed.as_str()).filter(|_| !tt.streamed.is_empty()) {
                                    Some(rest) => rest.to_string(),
                                    None => format!("{}{t}", if tt.text.is_empty() { "" } else { "\n\n" }),
                                };
                                tt.streamed.clear();
                                if !chunk.is_empty() {
                                    tt.text += &chunk;
                                    calls.push(Call::Text(chunk));
                                }
                            }
                        }
                        (Some("tool_use"), _) if truthy(&c["id"]) => calls.push(Call::Tool(ToolEv::Start {
                            id: js_str(&c["id"]),
                            name: c["name"].as_str().unwrap_or("tool").into(),
                            input: c["input"].clone(),
                            at: None,
                            offset: None,
                            parent: sub.clone(),
                        })),
                        _ => {}
                    }
                }
            }
            ("user", _) => {
                let results: Vec<&Value> = content.iter().filter(|c| c["type"] == "tool_result" && truthy(&c["tool_use_id"])).collect();
                for c in &results {
                    let id = js_str(&c["tool_use_id"]);
                    let output = output_text(&c["content"]);
                    if let Some(m) = OUTPUT_FILE.captures(&output) {
                        calls.push(Call::Tool(ToolEv::OutputFile { id: id.clone(), path: m[1].to_string() }));
                    }
                    calls.push(Call::Tool(ToolEv::End { id, error: truthy(&c["is_error"]), output }));
                }
                // one of the hub's messages, as the CLI took it in
                let uuid = js_str(&ev["uuid"]);
                if results.is_empty() && sub.is_none() {
                    if let Some(i) = st.sent.iter().position(|x| *x == uuid) {
                        st.sent.remove(i);
                        // what follows answers it
                        st.t.text.clear();
                        st.t.streamed.clear();
                        calls.push(Call::Taken(uuid));
                    }
                }
            }
            ("result", _) => {
                let t = std::mem::take(&mut st.t);
                st.in_turn = false;
                let is_err = truthy(&ev["is_error"]);
                let errors: Vec<String> = list(&ev["errors"]).iter().map(js_str).collect();
                let mut result_text = if ev["result"].is_null() { errors.join("\n") } else { js_str(&ev["result"]) };
                let mut r = RunResult { text: t.text, session_id: st.session.clone(), ..Default::default() };
                if !t.model.is_empty() {
                    let window = ev["modelUsage"][t.model.as_str()]["contextWindow"].as_i64();
                    let output = ev["usage"]["output_tokens"].as_i64();
                    r.usage = Some(json!({ "model": t.model, "context": t.context, "window": window, "output": output }));
                }
                if is_err {
                    r.limited = t.blocked || LIMIT.is_match(&result_text);
                    r.reset_at = parse_reset(&result_text).or(t.resets.filter(|_| t.blocked));
                    r.error = Some(pick(&[&result_text, "Claude Code reported an error."], 2000));
                } else {
                    r.ok = true;
                    if r.text.is_empty() && result_text.is_empty() && t.compacted {
                        result_text = "Conversation summarized to free up context.".into();
                    }
                    if r.text.is_empty() && !result_text.is_empty() {
                        calls.push(Call::Text(result_text.clone()));
                        r.text = result_text;
                    }
                }
                let w = st.waiter.take();
                Self::close_if_idle(st, &self.tx);
                return w.map(|w| (w, r));
            }
            _ => {}
        }
        None
    }
}
