//! Drives the agent CLIs (Claude Code, OpenCode, Freebuff): one function per CLI that runs a turn, and one that
//! checks the connection.
use crate::config::{cfg, var};
use crate::js::*;
use crate::proc::{self, args, Env, Killed, ProcOut, Spec};
use crate::steps::{error_message, is_question_tool, output_text, strip_ansi};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::{sleep_until, Instant};
use tokio_util::sync::CancellationToken;

static LIMIT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)usage limit|rate[ _-]?limit|hit your limit|limit reached|quota|too many requests|\b429\b|insufficient[_ ]credit|credit balance|overloaded").unwrap()
});
static ERROR_FIELD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"error(?:\.error)?="([^"]+)""#).unwrap());
static STREAM_ERROR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)stream error|APICallError").unwrap());

/// Progress reported while an agent runs. `offset` is the length of the reply's text at that point
/// (default: what was streamed so far).
pub enum ToolEv {
    /// `parent`: the sub-agent's call this one was made by
    Start { id: String, name: String, input: Value, at: Option<i64>, offset: Option<usize>, parent: Option<String> },
    End { id: String, error: bool, output: String },
    /// A call that keeps working after it returned (a background command or sub-agent): `status` is None when it
    /// went to the background, then its outcome ("completed", "failed", "killed"…) with what it printed or answered.
    Task { id: String, status: Option<String>, output: String },
    Thought { id: String, text: String, offset: Option<usize> },
}
pub trait Sink: Send + Sync {
    fn text(&self, chunk: &str);
    fn tool(&self, ev: ToolEv);
}
struct Quiet;
impl Sink for Quiet {
    fn text(&self, _: &str) {}
    fn tool(&self, _: ToolEv) {}
}

#[derive(Debug, Default)]
pub struct RunResult {
    pub ok: bool,
    pub text: String,
    pub session_id: Option<String>,
    pub limited: bool,
    pub reset_at: Option<i64>,
    pub error: Option<String>,
    /// killed by Stop or by the run timeout
    pub killed: Option<Killed>,
    /// { model, context, window, output } when the CLI reports it
    pub usage: Option<Value>,
}

#[derive(Clone)]
pub struct Job {
    pub kind: String,
    pub model: String,
    /// Claude only: low … max, or empty
    pub effort: String,
    /// only make a plan, change nothing
    pub plan: bool,
    pub session: Option<String>,
    /// continue a copy of the session
    pub fork: bool,
    pub prompt: String,
    pub system: String,
    pub env: Env,
    pub cancel: CancellationToken,
}

/// Claude's sign-in is renewed by whichever of its processes needs it first; two at once (a chat and a
/// background task) make one of them fail before it starts. It works again moments later.
pub fn auth_clash(r: &RunResult) -> bool {
    static CLASH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)another Claude Code process is refreshing|exited mid-refresh|OAuth session expired and could not be refreshed").unwrap());
    !r.ok && r.killed.is_none() && r.text.trim().is_empty() && r.error.as_deref().is_some_and(|e| CLASH.is_match(e))
}

/// Runs the job; Claude is tried again (up to 3 more times) when its sign-in renewal clashed with another run.
pub async fn run(job: Job, sink: Arc<dyn Sink>) -> RunResult {
    let mut tries = 0;
    loop {
        let r = run_once(job.clone(), sink.clone()).await;
        if job.kind != "claude" || tries == 3 || !auth_clash(&r) {
            return r;
        }
        tries += 1;
        eprintln!("[agent-hub] Claude sign-in renewal clashed with another run; trying again ({tries}/3)");
        tokio::select! {
            _ = tokio::time::sleep(std::time::Duration::from_secs(10 * tries)) => {}
            _ = job.cancel.cancelled() => return r,
        }
    }
}

async fn run_once(job: Job, sink: Arc<dyn Sink>) -> RunResult {
    match job.kind.as_str() {
        "claude" => run_claude(job, &*sink).await,
        "freebuff" => run_freebuff(job, &*sink, None).await,
        _ => run_opencode(job, &*sink).await,
    }
}

fn get<'a>(env: &'a Env, k: &str) -> Option<&'a str> {
    env.iter().rev().find(|(n, v)| n == k && !v.is_empty()).map(|(_, v)| v.as_str())
}
fn cwd_of(env: &Env) -> PathBuf {
    get(env, "AGENT_HUB_CWD").map_or_else(|| cfg().workspace.clone(), PathBuf::from)
}
/// A short command whose whole output is wanted.
async fn quick(cmd: &str, a: &[String], env: &Env, secs: u64) -> ProcOut {
    let timeout = Duration::from_secs(secs);
    proc::run(Spec { cmd, args: a, cwd: &cwd_of(env), env, timeout, cancel: None, on_line: None, on_err: None, max: MAX_BUFFER }).await
}
const MAX_BUFFER: usize = 4 * 1024 * 1024;

fn timeout_note() -> String {
    let min = (cfg().agent_timeout.as_secs_f64() / 60.0).round();
    format!("Timed out after {min} min (raise AGENT_TIMEOUT_MIN to allow longer runs).")
}
fn killed_note(k: Killed) -> String {
    match k {
        Killed::Stopped => "Stopped by you.".into(),
        Killed::Timeout => timeout_note(),
    }
}
fn exit_text(code: Option<i32>) -> String {
    code.map_or("null".into(), |c| c.to_string())
}
/// First non-empty of the candidates, trimmed and shortened.
fn pick(c: &[&str], n: usize) -> String {
    let s = c.iter().find(|s| !s.is_empty()).copied().unwrap_or("");
    head16(s.trim(), n).to_string()
}
/// Claude style: "Claude AI usage limit reached|1735689600"
fn parse_reset(text: &str) -> Option<i64> {
    static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\|(\d{10})\b").unwrap());
    match RE.captures(text) {
        Some(c) => Some(c[1].parse::<i64>().ok()? * 1000),
        None => parse_reset_words(text, chrono::Local::now()),
    }
}
/// "You've hit your 5-hour limit · resets 8:10pm (UTC)" or "… resets Dec 21, 9am (…)": Claude Code writes the
/// time in its own time zone, which is the hub's (same machine). The next such time from `now`.
fn parse_reset_words<Tz: chrono::TimeZone>(text: &str, now: chrono::DateTime<Tz>) -> Option<i64> {
    use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bresets\s+(?:at\s+)?(?:([a-z]{3})[a-z]*\.?\s+(\d{1,2}),?\s+(?:at\s+)?)?(\d{1,2})(?::(\d{2}))?\s*([ap]m)\b").unwrap()
    });
    let c = RE.captures(text)?;
    let (h, m): (u32, u32) = (c[3].parse().ok()?, c.get(4).map_or(Some(0), |m| m.as_str().parse().ok())?);
    let h = h % 12 + if c[5].eq_ignore_ascii_case("pm") { 12 } else { 0 };
    let time = NaiveTime::from_hms_opt(h, m, 0)?;
    let today = now.date_naive();
    let date = match (c.get(1), c.get(2)) {
        (Some(mon), Some(day)) => {
            let months = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
            let mon = months.iter().position(|x| x.eq_ignore_ascii_case(mon.as_str()))? as u32 + 1;
            let day: u32 = day.as_str().parse().ok()?;
            let d = NaiveDate::from_ymd_opt(today.year(), mon, day)?;
            // December's limit that resets in January
            if d < today - Duration::days(1) { NaiveDate::from_ymd_opt(today.year() + 1, mon, day)? } else { d }
        }
        _ => today,
    };
    let mut at = now.timezone().from_local_datetime(&date.and_time(time)).earliest()?;
    if at <= now && c.get(1).is_none() {
        at = at + Duration::days(1);
    }
    Some(at.timestamp_millis())
}
fn nonempty_str(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.is_empty())
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

// ---------------------------------------------------------------- Claude Code
async fn run_claude(job: Job, sink: &dyn Sink) -> RunResult {
    let mut a = args(&[
        "-p", "--output-format", "stream-json", "--include-partial-messages", "--verbose",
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
    // after `--`, so a message starting with "-" isn't read as an option
    a.extend(["--".to_string(), job.prompt.clone()]);

    let mut text = String::new();
    let mut session = job.session.clone();
    let (mut thoughts, mut result_err, mut result_text) = (0, false, String::new());
    // text of the current block that already arrived piece by piece
    let mut streamed = String::new();
    let (mut model, mut context, mut usage) = (String::new(), 0, None);
    let (mut blocked, mut resets, mut compacted) = (false, None, false);
    // the last words of each sub-agent, by the call that started it: its answer once it works in the background
    let mut said: HashMap<String, String> = HashMap::new();
    let mut on_line = |line: &str| {
        let Some(ev) = parse_json::<Value>(line) else { return };
        if let Some(s) = nonempty_str(&ev["session_id"]) {
            session = Some(s.into());
        }
        let content = list(&ev["message"]["content"]);
        if ev["type"] == "stream_event" {
            let e = &ev["event"];
            if truthy(&ev["parent_tool_use_id"]) {
                return;
            }
            if e["type"] == "message_start" {
                streamed.clear();
            } else if let (true, Some(t)) = (e["delta"]["type"] == "text_delta", nonempty_str(&e["delta"]["text"])) {
                let chunk = format!("{}{t}", if text.is_empty() || !streamed.is_empty() { "" } else { "\n\n" });
                streamed += t;
                text += &chunk;
                sink.text(&chunk);
            }
        } else if ev["type"] == "rate_limit_event" {
            let i = &ev["rate_limit_info"];
            // one event per kind of limit: a later "allowed" one doesn't lift a limit that was reached
            if i["status"] == "rejected" && !truthy(&i["isUsingOverage"]) {
                blocked = true;
                resets = resets.max(i["resetsAt"].as_i64().map(|s| s * 1000));
            }
        } else if ev["subtype"] == "compact_boundary" {
            compacted = true;
        } else if ev["type"] == "system" && ev["subtype"] == "task_started" && truthy(&ev["is_backgrounded"]) {
            if let Some(id) = nonempty_str(&ev["tool_use_id"]) {
                sink.tool(ToolEv::Task { id: id.into(), status: None, output: String::new() });
            }
        } else if ev["type"] == "system" && ev["subtype"] == "task_notification" {
            if let Some(id) = nonempty_str(&ev["tool_use_id"]) {
                let out = said.remove(id).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| {
                    let file = nonempty_str(&ev["output_file"]).map(task_output).unwrap_or_default();
                    if file.trim().is_empty() { js_str(&ev["summary"]) } else { file }
                });
                sink.tool(ToolEv::Task { id: id.into(), status: Some(js_str(&ev["status"])), output: out });
            }
        } else if ev["type"] == "assistant" {
            // a sub-agent's own words aren't part of the reply; its tool calls are shown as steps
            let sub = truthy(&ev["parent_tool_use_id"]);
            let parent = nonempty_str(&ev["parent_tool_use_id"]).map(String::from);
            let m = &ev["message"];
            if !sub && m["usage"].is_object() && m["model"] != "<synthetic>" {
                let n = |k: &str| m["usage"][k].as_i64().unwrap_or(0);
                model = js_str(&m["model"]);
                context = n("input_tokens") + n("cache_read_input_tokens") + n("cache_creation_input_tokens") + n("output_tokens");
            }
            for c in content {
                match c["type"].as_str() {
                    Some("thinking") if !sub => {
                        let t = js_str(&c["thinking"]);
                        if !t.trim().is_empty() {
                            sink.tool(ToolEv::Thought { id: format!("thought-{thoughts}"), text: t, offset: None });
                            thoughts += 1;
                        }
                    }
                    Some("text") if sub => {
                        if let (Some(p), Some(t)) = (&parent, nonempty_str(&c["text"])) {
                            said.insert(p.clone(), t.into());
                        }
                    }
                    Some("text") => {
                        if let Some(t) = nonempty_str(&c["text"]) {
                            let chunk = match t.strip_prefix(streamed.as_str()).filter(|_| !streamed.is_empty()) {
                                Some(rest) => rest.to_string(),
                                None => format!("{}{t}", if text.is_empty() { "" } else { "\n\n" }),
                            };
                            streamed.clear();
                            if !chunk.is_empty() {
                                text += &chunk;
                                sink.text(&chunk);
                            }
                        }
                    }
                    Some("tool_use") if truthy(&c["id"]) => sink.tool(ToolEv::Start {
                        id: js_str(&c["id"]),
                        name: c["name"].as_str().unwrap_or("tool").into(),
                        input: c["input"].clone(),
                        at: None,
                        offset: None,
                        parent: parent.clone(),
                    }),
                    _ => {}
                }
            }
        } else if ev["type"] == "user" {
            for c in content.iter().filter(|c| c["type"] == "tool_result" && truthy(&c["tool_use_id"])) {
                sink.tool(ToolEv::End { id: js_str(&c["tool_use_id"]), error: truthy(&c["is_error"]), output: output_text(&c["content"]) });
            }
        } else if ev["type"] == "result" {
            result_err = truthy(&ev["is_error"]);
            let errors: Vec<String> = list(&ev["errors"]).iter().map(js_str).collect();
            result_text = if ev["result"].is_null() { errors.join("\n") } else { js_str(&ev["result"]) };
            if !model.is_empty() {
                let window = ev["modelUsage"][model.as_str()]["contextWindow"].as_i64();
                let output = ev["usage"]["output_tokens"].as_i64();
                usage = Some(json!({ "model": model, "context": context, "window": window, "output": output }));
            }
        }
    };
    let out = proc::run(Spec {
        cmd: "claude",
        args: &a,
        cwd: &cwd_of(&job.env),
        env: &job.env,
        timeout: cfg().agent_timeout,
        cancel: Some(job.cancel),
        on_line: Some(&mut on_line),
        on_err: None,
        max: MAX_BUFFER,
    })
    .await;

    let mut r = RunResult { text, session_id: session, usage, ..Default::default() };
    if let Some(k) = out.killed {
        r.killed = Some(k);
        r.error = Some(killed_note(k));
    } else if result_err || out.code != Some(0) {
        // not the whole output: every run reports its rate limits there, reached or not
        let all = format!("{result_text}\n{}", out.stderr);
        r.limited = blocked || LIMIT.is_match(&all);
        r.reset_at = parse_reset(&all).or(resets.filter(|_| blocked));
        r.error = Some(pick(&[&result_text, &out.stderr, &format!("exit code {}", exit_text(out.code))], 2000));
    } else {
        r.ok = true;
        if r.text.is_empty() && result_text.is_empty() && compacted {
            result_text = "Conversation summarized to free up context.".into();
        }
        if r.text.is_empty() && !result_text.is_empty() {
            sink.text(&result_text);
            r.text = result_text;
        }
    }
    r
}

/// The end of what a background task wrote to its output file.
fn task_output(path: &str) -> String {
    use std::io::{Read, Seek, SeekFrom};
    const TAIL: u64 = 16_000;
    let Ok(mut f) = fs::File::open(path) else { return String::new() };
    let len = f.metadata().map_or(0, |m| m.len());
    let _ = f.seek(SeekFrom::Start(len.saturating_sub(TAIL)));
    let mut b = vec![];
    let _ = f.take(TAIL).read_to_end(&mut b);
    let t = String::from_utf8_lossy(&b);
    // a cut-off first line is dropped
    let t = if len > TAIL { t.split_once('\n').map_or(&*t, |x| x.1) } else { &t };
    t.trim_end().to_string()
}

/// Commands that need Claude's own terminal, change the setup shared by everyone, or that the app does itself.
const CLAUDE_HIDDEN: &[&str] = &[
    "clear", "agents", "auto-mode-setup", "autocompact", "color", "config", "output-style", "effort", "fast", "focus",
    "heapdump", "import", "mcp", "model", "reload-plugins", "reload-skills", "rename", "ultrareview", "usage-credits",
    "extra-usage", "list-agents", "workflow-launch-exec", "loop", "schedule", "update-config", "fewer-permission-prompts",
    "claude-approvals", "eval-builder", "plugin-authoring", "design-sync", "doctor", "skill-doctor", "debug",
    "team-onboarding", "built-in-browser", "chrome-browser", "computer-use", "android-widget-builder",
    "iphone-widget-builder", "import-memory", "morning",
];

/// The slash commands an agent knows in a folder: [{ name, description, hint, skill }].
pub async fn list_commands(kind: &str, cwd: &Path, env: &Env) -> Value {
    static CACHE: LazyLock<Mutex<HashMap<PathBuf, (i64, Value)>>> = LazyLock::new(Default::default);
    if kind != "claude" {
        return shared_skills();
    }
    if let Some((at, v)) = lock(&CACHE).get(cwd) {
        if now_ms() - at < 10 * 60_000 {
            return v.clone();
        }
    }
    match tokio::time::timeout(Duration::from_secs(40), claude_commands(cwd, env)).await {
        Ok(Some(v)) => {
            lock(&CACHE).insert(cwd.into(), (now_ms(), v.clone()));
            v
        }
        _ => shared_skills(),
    }
}
fn shared_skills() -> Value {
    crate::skills::described().into_iter().map(|(n, d)| json!({ "name": n, "description": d, "hint": "", "skill": true })).collect()
}
/// Asks the CLI itself; this starts no conversation and uses no tokens.
async fn claude_commands(cwd: &Path, env: &Env) -> Option<Value> {
    use std::process::Stdio;
    use tokio::io::{AsyncBufReadExt, BufReader};
    let a = args(&["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"]);
    let mut child = proc::command("claude", &a, cwd, env).stdin(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true).spawn().ok()?;
    let (pid, mut stdin) = (child.id().unwrap_or(0), child.stdin.take()?);
    let ask = json!({ "type": "control_request", "request_id": "commands", "request": { "subtype": "initialize" } });
    stdin.write_all(format!("{ask}\n").as_bytes()).await.ok()?;
    let mut lines = BufReader::new(child.stdout.take()?).lines();
    let mut found = None;
    while let Ok(Some(l)) = lines.next_line().await {
        let Some(ev) = parse_json::<Value>(&l) else { continue };
        if ev["type"] == "control_response" {
            found = Some(command_list(&ev["response"]["response"]["commands"]));
            break;
        }
    }
    proc::group(pid, libc::SIGKILL);
    let _ = child.wait().await;
    found.filter(|v| !list(v).is_empty())
}
fn command_list(all: &Value) -> Value {
    list(all)
        .iter()
        .filter_map(|c| {
            let name = nonempty_str(&c["name"])?;
            if name.starts_with('_') || CLAUDE_HIDDEN.contains(&name) {
                return None;
            }
            let text = nonempty_str(&c["menuDescription"]).or(nonempty_str(&c["description"])).unwrap_or("");
            Some(json!({ "name": name, "description": head16(text, 300), "hint": js_str(first(c, &["argumentHint"])), "skill": !truthy(&c["builtin"]) }))
        })
        .collect()
}

type Check = (bool, String);

pub async fn check(kind: &str, model: &str, env: &Env) -> Check {
    match kind {
        "claude" => check_claude(env).await,
        "freebuff" => check_freebuff(model, env).await,
        _ => check_opencode(model, env).await,
    }
}

async fn check_claude(env: &Env) -> Check {
    if get(env, "CLAUDE_CODE_OAUTH_TOKEN").or(get(env, "ANTHROPIC_API_KEY")).is_some() {
        // A token is configured: verify it with a tiny prompt.
        let out = quick("claude", &args(&["-p", "Reply with just: OK", "--output-format", "json"]), env, 120).await;
        let j = parse_json::<Value>(out.stdout.trim()).unwrap_or(Value::Null);
        if out.code == Some(0) && j.is_object() && !truthy(&j["is_error"]) {
            return (true, "Token works".into());
        }
        let result = if truthy(&j["result"]) { js_str(&j["result"]) } else { String::new() };
        return (false, pick(&[&result, &out.stderr, &out.stdout, &format!("exit {}", exit_text(out.code))], 500));
    }
    let out = quick("claude", &args(&["auth", "status", "--json"]), env, 30).await;
    let j = parse_json::<Value>(out.stdout.trim()).unwrap_or(Value::Null);
    if truthy(&j["loggedIn"]) {
        let sub = &j["subscriptionType"];
        let sub = if truthy(sub) { format!(", {}", js_str(sub)) } else { String::new() };
        return (true, format!("Logged in ({}{sub})", j["authMethod"].as_str().unwrap_or("unknown")));
    }
    if out.code == Some(-1) {
        return (false, format!("claude CLI not found: {}", head16(&out.stderr, 200)));
    }
    (false, "Not logged in. Follow the guide steps.".into())
}

// ------------------------------------------------------------------- OpenCode
/// OpenCode 2 runs turns in a shared background service, which ignores this run's config (MCP servers)
/// and environment (hub token). `--standalone` gives the run its own server; OpenCode 1 always does that
/// and doesn't know the flag. The two also spell the log level differently.
async fn opencode_flags(env: &Env) -> Vec<String> {
    static FLAGS: Mutex<Option<Vec<String>>> = Mutex::new(None);
    if let Some(f) = &*lock(&FLAGS) {
        return f.clone();
    }
    let o = quick("opencode", &args(&["run", "--help"]), env, 30).await;
    let flags = if format!("{}{}", o.stdout, o.stderr).contains("--standalone") {
        args(&["--standalone", "--print-logs", "--log-level", "error"])
    } else {
        args(&["--print-logs", "--log-level", "ERROR"])
    };
    if o.code == Some(0) {
        *lock(&FLAGS) = Some(flags.clone()); // otherwise ask again next time
    }
    flags
}
fn provider_message(line: &str) -> String {
    ERROR_FIELD.captures(line).map_or_else(|| tail16(line, 300).to_string(), |m| m[1].to_string())
}

async fn run_opencode(job: Job, sink: &dyn Sink) -> RunResult {
    static FATAL: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)unauthori[sz]ed|forbidden|invalid api key|401|403").unwrap());
    static NOISE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)level=(INFO|WARN|DEBUG|TRACE)").unwrap());
    // error logs on stderr: OpenCode retries provider errors (e.g. "Free usage limit reached") forever
    // without printing anything, so the hub watches them and ends the run itself
    let mut a = args(&["run"]);
    a.extend(opencode_flags(&job.env).await);
    a.extend(args(&["--thinking", "--format", "json", "--auto", "-m", &job.model]));
    if job.plan {
        a.extend(args(&["--agent", "plan"])); // OpenCode's own read-only agent
    }
    let session = job.session.clone().filter(|s| !s.is_empty());
    if let Some(s) = &session {
        a.extend(args(&["-s", s]));
        if job.fork {
            a.push("--fork".into());
        }
    }
    // opencode run has no system-prompt flag: introduce the hub at the start of each new session
    let fresh = session.is_none() && !job.system.is_empty();
    let prompt = if fresh { format!("{}\n\n---\n\n{}", job.system, job.prompt) } else { job.prompt.clone() };
    a.extend(["--".to_string(), prompt]);

    let mut r = RunResult { session_id: session, ..Default::default() };
    let mut errors: Vec<String> = vec![];
    let mut retry_after = 0i64;
    let mut seen: HashSet<String> = HashSet::new();
    let local = job.cancel.child_token();
    let mut provider_error = String::new();
    let mut on_err = |line: &str| {
        if !line.contains("level=ERROR") || !(STREAM_ERROR.is_match(line) || line.to_lowercase().contains("provider")) {
            return;
        }
        let msg = provider_message(line);
        // fatal for this turn: limits and auth problems won't fix themselves by retrying
        if LIMIT.is_match(&msg) || FATAL.is_match(&msg) {
            provider_error = msg;
            local.cancel();
        }
    };
    let mut on_line = |line: &str| {
        let Some(ev) = parse_json::<Value>(line) else { return };
        if let Some(s) = nonempty_str(&ev["sessionID"]) {
            r.session_id = Some(s.into());
        }
        let part = &ev["part"];
        if part["type"] == "reasoning" && !js_str(&part["text"]).trim().is_empty() {
            sink.tool(ToolEv::Thought { id: js_str(&part["id"]), text: js_str(&part["text"]), offset: None });
        }
        // v1: callID + state.time; v2: partID + time
        let id = js_str(first(part, &["partID", "callID", "id"]));
        if part["type"] == "tool" && !id.is_empty() {
            let state = &part["state"];
            if seen.insert(id.clone()) {
                // tools are usually reported once finished, so use the recorded start time
                let at = [&state["time"]["start"], &part["time"]["start"]].into_iter().find_map(Value::as_f64);
                sink.tool(ToolEv::Start {
                    id: id.clone(),
                    name: part["tool"].as_str().unwrap_or("tool").into(),
                    input: state["input"].clone(),
                    at: at.map(|x| x as i64).filter(|x| *x != 0),
                    offset: None,
                    parent: None,
                });
            }
            if state["status"] == "completed" || state["status"] == "error" {
                let meta = &state["metadata"];
                let exit = first(meta, &["exit"]).as_f64().or_else(|| meta["metadata"]["exit"].as_f64()).filter(|x| *x != 0.0);
                let mut output = output_text(first(state, &["error", "output"]));
                if let Some(x) = exit {
                    output = format!("{}\nExit code {x}", output.trim_end()).trim().into();
                }
                sink.tool(ToolEv::End { id, error: state["status"] == "error" || exit.is_some(), output });
            }
        }
        if ev["type"] == "text" {
            if let Some(t) = nonempty_str(&part["text"]) {
                let chunk = format!("{}{t}", if r.text.is_empty() { "" } else { "\n\n" });
                r.text += &chunk;
                sink.text(&chunk);
            }
        }
        if ev["type"] == "error" || truthy(&ev["error"]) {
            let err = first(&ev, &["error"]);
            let err = if err.is_null() { &ev } else { err };
            errors.push(error_message(err));
            let after = [&err["retryAfterMs"], &err["data"]["retryAfterMs"]].into_iter().find_map(Value::as_f64);
            retry_after = after.map(|x| x as i64).filter(|x| *x != 0).unwrap_or(retry_after);
        }
    };
    let out = proc::run(Spec {
        cmd: "opencode",
        args: &a,
        cwd: &cwd_of(&job.env),
        env: &job.env,
        timeout: cfg().agent_timeout,
        cancel: Some(local.clone()),
        on_line: Some(&mut on_line),
        on_err: Some(&mut on_err),
        max: MAX_BUFFER,
    })
    .await;

    if !provider_error.is_empty() {
        r.limited = LIMIT.is_match(&provider_error);
        r.error = Some(format!("OpenCode: {provider_error}"));
        return r;
    }
    if let Some(k) = out.killed {
        r.killed = Some(k);
        r.error = Some(killed_note(k));
        return r;
    }
    let stderr = out.stderr.lines().filter(|l| !NOISE.is_match(l)).collect::<Vec<_>>().join("\n");
    let stderr = stderr.trim();
    if out.code != Some(0) || !errors.is_empty() || (r.text.is_empty() && seen.is_empty() && !stderr.is_empty()) {
        r.limited = LIMIT.is_match(&format!("{}\n{stderr}", errors.join("\n")));
        r.reset_at = (retry_after != 0).then(|| now_ms() + retry_after);
        let mut once = HashSet::new();
        errors.retain(|e| once.insert(e.clone()));
        r.error = Some(pick(&[&errors.join("\n"), stderr, &format!("exit code {}", exit_text(out.code))], 2000));
        return r;
    }
    r.ok = true;
    r
}

async fn check_opencode(model: &str, env: &Env) -> Check {
    let mut a = args(&["run"]);
    a.extend(opencode_flags(env).await);
    a.extend(args(&["--format", "json", "-m", model, "Reply with just: OK"]));
    let cancel = CancellationToken::new();
    let mut provider_error = String::new();
    let mut on_err = |line: &str| {
        // a provider error means it will only retry forever: report it now
        if line.contains("level=ERROR") && STREAM_ERROR.is_match(line) {
            provider_error = provider_message(line);
            cancel.cancel();
        }
    };
    let out = proc::run(Spec {
        cmd: "opencode",
        args: &a,
        cwd: &cwd_of(env),
        env,
        timeout: Duration::from_secs(120),
        cancel: Some(cancel.clone()),
        on_line: None,
        on_err: Some(&mut on_err),
        max: MAX_BUFFER,
    })
    .await;
    if out.code == Some(-1) {
        return (false, format!("opencode CLI not found: {}", head16(&out.stderr, 200)));
    }
    if !provider_error.is_empty() {
        return (false, format!("OpenCode: {provider_error}"));
    }
    if out.killed == Some(Killed::Timeout) {
        return (false, "No answer within 2 minutes (network or provider problem).".into());
    }
    let answered = out.stdout.lines().any(|l| parse_json::<Value>(l).is_some_and(|v| v["type"] == "text"));
    if out.code == Some(0) && answered {
        return (true, format!("Model {model} answered"));
    }
    let exit = format!("exit {}", exit_text(out.code));
    let all = [&out.stderr, &out.stdout, &exit].into_iter().find(|s| !s.is_empty()).unwrap();
    (false, tail16(all.trim(), 500).into())
}

// ------------------------------------------------------------- model lists
type Option3 = (&'static str, &'static str, &'static str);
const FREEBUFF_MODELS: &[Option3] = &[
    ("deepseek/deepseek-v4-flash-fast", "DeepSeek V4 Flash", "free · default"),
    ("", "Freebuff default", "free"),
    ("z-ai/glm-5.3-flash", "GLM 5.3 Flash", "free"),
    ("google/gemini-3.8-flash", "Gemini 3.8 Flash", "free"),
    ("openai/gpt-6.1-sol", "GPT 6.1 Sol", "free"),
    ("mimo/mimo-v2.6-pro", "MiMo V2.6 Pro", "free"),
];
const CLAUDE_MODELS: &[Option3] = &[
    ("", "Default", "Claude Code default"),
    ("fable", "Fable", "alias · latest"),
    ("opus", "Opus", "alias · latest"),
    ("sonnet", "Sonnet", "alias · latest"),
    ("haiku", "Haiku", "alias · latest"),
    ("claude-fable-5-2", "Fable 5.2", "claude-fable-5-2"),
    ("claude-opus-5-5", "Opus 5.5", "claude-opus-5-5"),
    ("claude-sonnet-5-5", "Sonnet 5.5", "claude-sonnet-5-5"),
    ("claude-haiku-5-5", "Haiku 5.5", "claude-haiku-5-5"),
];

pub async fn list_models(kind: &str, env: &Env) -> Value {
    static CACHE: Mutex<Option<(i64, Value)>> = Mutex::new(None);
    static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\w.-]+/\S+$").unwrap());
    static FREE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)-free$").unwrap());
    let fixed = |l: &[Option3]| l.iter().map(|(v, l, h)| json!({ "value": v, "label": l, "hint": h })).collect();
    match kind {
        "freebuff" => return fixed(FREEBUFF_MODELS),
        "claude" => return fixed(CLAUDE_MODELS),
        _ => {}
    }
    if let Some((at, m)) = &*lock(&CACHE) {
        if now_ms() - at < 10 * 60_000 {
            return m.clone();
        }
    }
    let out = quick("opencode", &args(&["models"]), env, 60).await;
    let mut ids: Vec<&str> = out.stdout.lines().map(str::trim).filter(|l| ID.is_match(l)).collect();
    let free = |id: &str| id.split_once('/').is_some_and(|(_, n)| n.to_lowercase().contains("free"));
    // DeepSeek first, then free models, then alphabetical
    ids.sort_by(|a, b| {
        let rank = |id: &str| (!id.to_lowercase().contains("deepseek"), !free(id));
        rank(a).cmp(&rank(b)).then_with(|| locale_cmp(a, b))
    });
    let models: Value = ids
        .iter()
        .map(|id| {
            let (provider, name) = id.split_once('/').unwrap_or((id, ""));
            let hint = format!("{provider}{}", if free(id) { " · free" } else { "" });
            json!({ "value": id, "label": FREE.replace(name, ""), "hint": hint })
        })
        .collect();
    if !ids.is_empty() {
        *lock(&CACHE) = Some((now_ms(), models.clone()));
    }
    models
}

// --------------------------------------------------------------------- Freebuff
fn freebuff_dir(env: &Env) -> PathBuf {
    var("MANICODE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| {
        let home = get(env, "HOME").map(String::from).or_else(|| var("HOME")).unwrap_or_else(|| "/".into());
        Path::new(&home).join(".config/manicode")
    })
}

/// Apply the hub's model choice to Freebuff's settings.json (`freebuffModel`), and give it its tree-sitter
/// WASM, which it needs beside the native binary or in its config dir.
fn apply_freebuff_model(model: &str, dir: &Path) {
    let go = || -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        let wasm = dir.join("tree-sitter.wasm");
        let src = Path::new("/opt/freebuff/tree-sitter.wasm");
        if !wasm.exists() && src.exists() {
            let _ = fs::copy(src, wasm);
        }
        let file = dir.join("settings.json");
        let mut s: Map<String, Value> = fs::read_to_string(&file).ok().and_then(|s| parse_json(&s)).unwrap_or_default();
        if model.trim().is_empty() {
            s.shift_remove("freebuffModel");
        } else {
            s.insert("freebuffModel".into(), model.trim().into());
        }
        write_atomic(&file, &pretty(&s), 0o600)
    };
    if let Err(e) = go() {
        eprintln!("freebuff settings update failed: {e}");
    }
}

struct ChatDir {
    dir: PathBuf,
    project: String,
    name: String,
}
/// Every Freebuff chat folder, newest first (they are named by date).
fn chat_dirs(config: &Path) -> Vec<ChatDir> {
    let ls = |d: &Path| fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
    let root = config.join("projects");
    let mut out = vec![];
    for project in ls(&root) {
        let chats = root.join(&project).join("chats");
        for name in ls(&chats) {
            out.push(ChatDir { dir: chats.join(&name), project: project.clone(), name });
        }
    }
    out.sort_by(|a, b| b.name.cmp(&a.name));
    out
}
fn read_chat(dir: &Path) -> Vec<Value> {
    fs::read_to_string(dir.join("chat-messages.json")).ok().and_then(|s| parse_json(&s)).unwrap_or_default()
}
fn message_text(m: &Value) -> String {
    if m["variant"] != "ai" {
        return String::new();
    }
    let t: String = list(&m["blocks"])
        .iter()
        .filter(|b| b["type"] == "text" && b["textType"] != "reasoning")
        .filter_map(|b| b["content"].as_str())
        .collect();
    if t.is_empty() { m["content"].as_str().unwrap_or("").into() } else { t }
}
fn assistant_text(msgs: &[Value]) -> String {
    msgs.iter().map(message_text).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// Follows a Freebuff chat log during one turn.
struct Follow<'a> {
    sink: &'a dyn Sink,
    config: PathBuf,
    project: String,
    before: HashSet<PathBuf>,
    chat: Option<PathBuf>,
    /// messages of earlier turns, not to be replayed
    baseline: usize,
    session: Option<String>,
    text: String,
    current: String,
    tools: HashMap<String, bool>,
    thoughts: HashMap<String, usize>,
    idle: u32,
    stamp: String,
}
impl Follow<'_> {
    /// Reports what is new in the log; true when the turn is over.
    fn scan(&mut self) -> bool {
        if self.chat.is_none() {
            // the newest chat folder that did not exist before this run
            self.chat = chat_dirs(&self.config)
                .into_iter()
                .find(|c| c.project == self.project && !self.before.contains(&c.dir) && c.dir.join("chat-messages.json").exists())
                .map(|c| c.dir);
        }
        let Some(chat) = &self.chat else { return false };
        let msgs = read_chat(chat);
        if msgs.is_empty() {
            return false;
        }
        self.session = chat.file_name().map(|n| n.to_string_lossy().into_owned());
        let new = msgs.get(self.baseline..).unwrap_or(&[]);
        // wait until Freebuff has actually recorded this turn's user message
        if self.baseline > 0 && !new.iter().any(|m| m["variant"] == "user") {
            return false;
        }
        let blocks: usize = msgs.iter().map(|m| list(&m["blocks"]).len()).sum();
        let complete = msgs.iter().filter(|m| truthy(&m["isComplete"])).count();
        let stamp = format!("{}:{}:{blocks}:{complete}", msgs.len(), msgs.last().map_or(0, |m| m.to_string().len()));
        if stamp != self.stamp {
            self.stamp = stamp;
            self.idle = 0;
        }

        // tool steps (only from this turn)
        let (mut ti, mut thought, mut pending, mut asking) = (0, 0, false, false);
        let mut offset = 0; // where we are in assistant_text(new)
        for m in new.iter().filter(|m| m["variant"] == "ai") {
            let own = len16(&message_text(m));
            let base = if offset > 0 && own > 0 { offset + 2 } else { offset };
            let mut in_msg = 0;
            for b in list(&m["blocks"]) {
                let at = Some(base + in_msg.min(own));
                if let (true, Some(content)) = (b["type"] == "text", b["content"].as_str()) {
                    let n = len16(content);
                    if b["textType"] != "reasoning" {
                        in_msg += n;
                    } else if !content.trim().is_empty() {
                        let id = format!("thought-{thought}");
                        thought += 1;
                        if self.thoughts.insert(id.clone(), n) != Some(n) {
                            self.sink.tool(ToolEv::Thought { id, text: content.into(), offset: at });
                        }
                    }
                }
                if b["type"] != "tool" {
                    continue;
                }
                let id = if truthy(&b["toolCallId"]) { js_str(&b["toolCallId"]) } else { format!("fb-tool-{ti}") };
                let name = nonempty_str(&b["toolName"]).unwrap_or("tool");
                let done = !b["output"].is_null();
                pending |= !done;
                // its question form waits for keys in the terminal: the hub asks the user instead
                asking |= !done && is_question_tool(name);
                let prev = self.tools.get(&id).copied();
                if prev.is_none() {
                    self.sink.tool(ToolEv::Start { id: id.clone(), name: name.into(), input: b["input"].clone(), at: None, offset: at, parent: None });
                }
                if done && prev != Some(true) {
                    self.sink.tool(ToolEv::End { id: id.clone(), error: false, output: output_text(&b["output"]) });
                }
                self.tools.insert(id, done || prev == Some(true));
                ti += 1;
            }
            offset = base + own;
        }

        let full = assistant_text(new);
        if !full.is_empty() && full != self.current {
            if let Some(chunk) = full.strip_prefix(self.current.as_str()) {
                self.text += chunk;
                self.sink.text(chunk);
            } else {
                // Freebuff rewrote its text: keep the reply in sync and stream the new text
                self.text = full.clone();
                self.sink.text(&format!("\n\n{full}"));
            }
            self.current = full;
        }
        if asking {
            return true;
        }
        let last = |v: &str| msgs.iter().rposition(|m| m["variant"] == v);
        let (ai, user) = (last("ai"), last("user"));
        let finished = ai.is_some_and(|i| i >= self.baseline && truthy(&msgs[i]["isComplete"])) && !pending && user <= ai;
        if finished {
            self.idle += 1;
        }
        finished && self.idle >= 7
    }
}

/// Freebuff is an interactive TUI: keep it running in a project folder, feed the prompt through stdin
/// (bracketed paste), and follow its own chat log (~/.config/manicode/projects/…/chat-messages.json)
/// for the reply, tool calls and completion.
async fn run_freebuff(job: Job, sink: &dyn Sink, limit: Option<Duration>) -> RunResult {
    static READY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)Enter a coding task|/model|New chat|Freebuff").unwrap());
    static SIGNED_OUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)not logged in|sign in|login").unwrap());
    let cwd = cwd_of(&job.env);
    let config = freebuff_dir(&job.env);
    apply_freebuff_model(&job.model, &config);
    let known = chat_dirs(&config);
    let session = job.session.clone().filter(|s| !s.is_empty());
    // When continuing a chat, its log already contains earlier turns: only read what comes after them.
    let chat = session.as_ref().and_then(|s| known.iter().find(|c| c.name == *s)).map(|c| c.dir.clone());
    let mut a = args(&["--trust-agents", "--cwd", &cwd.to_string_lossy()]);
    if let Some(s) = &session {
        a.extend(args(&["--continue", s]));
    }
    let mut env = job.env.clone();
    let rg = "/usr/bin/rg";
    if Path::new(rg).exists() && var("CODEBUFF_RG_PATH").is_none() && get(&env, "CODEBUFF_RG_PATH").is_none() {
        env.push(("CODEBUFF_RG_PATH".into(), rg.into()));
    }
    env.extend([("TERM", "xterm-256color"), ("COLUMNS", "120"), ("LINES", "40")].map(|(k, v)| (k.into(), v.into())));

    let mut f = Follow {
        sink,
        project: cwd.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        before: known.into_iter().map(|c| c.dir).collect(),
        baseline: chat.as_deref().map_or(0, |d| read_chat(d).len()),
        chat,
        config,
        session,
        text: String::new(),
        current: String::new(),
        tools: HashMap::new(),
        thoughts: HashMap::new(),
        idle: 0,
        stamp: String::new(),
    };
    let mut child = match proc::command("freebuff", &a, &cwd, &env).stdin(std::process::Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => return RunResult { session_id: f.session, error: Some(format!("freebuff: {e}")), ..Default::default() },
    };
    let pid = child.id().unwrap_or(0);
    let mut stdin = child.stdin.take().expect("piped");
    let (mut so, mut se) = (child.stdout.take().expect("piped"), child.stderr.take().expect("piped"));
    // writing happens on the side: a long prompt must not block reading. stdin stays open until the run ends.
    let over = CancellationToken::new();
    let _guard = over.clone().drop_guard();
    let (go, wait_go) = tokio::sync::oneshot::channel::<()>();
    let paste = format!("\x1b[200~{}\x1b[201~\r", job.prompt);
    tokio::spawn(async move {
        if wait_go.await.is_ok() {
            let _ = stdin.write_all(paste.as_bytes()).await;
            let _ = stdin.flush().await;
            over.cancelled().await;
        }
    });

    let start = Instant::now();
    let deadline = start + limit.unwrap_or(cfg().agent_timeout);
    let far = start + Duration::from_secs(86_400 * 365);
    // give the TUI a moment to start and load its config before pasting
    let mut send_at = start + Duration::from_millis(2500);
    let (mut go, mut ready) = (Some(go), false);
    let mut poll = tokio::time::interval(Duration::from_millis(400));
    let (mut b1, mut b2) = (vec![0u8; 32 * 1024], vec![0u8; 8 * 1024]);
    let (mut stdout, mut stderr): (Vec<u8>, Vec<u8>) = (vec![], vec![]);
    let (mut o_open, mut e_open) = (true, true);
    let mut exited: Option<(Option<i32>, Instant)> = None;

    enum End {
        Done,
        Killed(Killed),
        Exited(Option<i32>),
    }
    let end = loop {
        if let Some((code, _)) = exited {
            if !o_open && !e_open {
                break End::Exited(code);
            }
        }
        tokio::select! {
            biased;
            _ = job.cancel.cancelled() => break End::Killed(Killed::Stopped),
            _ = sleep_until(deadline) => break End::Killed(Killed::Timeout),
            _ = sleep_until(exited.map_or(far, |e| e.1)), if exited.is_some() => break End::Exited(exited.and_then(|e| e.0)),
            _ = sleep_until(send_at), if go.is_some() => { let _ = go.take().unwrap().send(()); }
            _ = poll.tick() => if f.scan() { break End::Done },
            s = child.wait(), if exited.is_none() => {
                exited = Some((s.ok().and_then(|s| s.code()), Instant::now() + Duration::from_secs(2)));
            }
            r = so.read(&mut b1), if o_open => match r {
                Ok(n) if n > 0 => if stdout.len() < 200_000 {
                    stdout.extend_from_slice(&b1[..n]);
                    // the UI is up when it paints: send the prompt a little earlier than the fallback
                    if !ready && READY.is_match(&String::from_utf8_lossy(&stdout)) {
                        ready = true;
                        send_at = send_at.min(Instant::now() + Duration::from_millis(800));
                    }
                },
                _ => o_open = false,
            },
            r = se.read(&mut b2), if e_open => match r {
                Ok(n) if n > 0 => if stderr.len() < 100_000 { stderr.extend_from_slice(&b2[..n]) },
                _ => e_open = false,
            },
        }
    };
    proc::group(pid, libc::SIGTERM);
    tokio::spawn(async move {
        // keep reading, so it can't hang on a full pipe while it shuts down
        let (mut n1, mut n2) = (tokio::io::sink(), tokio::io::sink());
        let drain = async { tokio::join!(tokio::io::copy(&mut so, &mut n1), tokio::io::copy(&mut se, &mut n2)) };
        let _ = tokio::time::timeout(Duration::from_secs(2), drain).await;
        proc::group(pid, libc::SIGKILL);
        let _ = child.wait().await;
    });

    let mut r = RunResult::default();
    match end {
        End::Done => r.ok = true,
        End::Killed(k) => {
            r.killed = Some(k);
            r.error = Some(match limit {
                Some(_) if k == Killed::Timeout => "Timed out waiting for Freebuff to answer.".into(),
                _ => killed_note(k),
            });
        }
        // process ended on its own: give the log one last read
        End::Exited(_) if f.scan() => r.ok = true,
        End::Exited(code) => {
            let (out, err) = (String::from_utf8_lossy(&stdout), String::from_utf8_lossy(&stderr));
            let lines: Vec<String> = out.lines().map(|l| strip_ansi(l).trim().to_string()).filter(|l| !l.is_empty()).collect();
            let last = lines[lines.len().saturating_sub(4)..].join(" ");
            let all = format!("{out}\n{err}");
            r.limited = LIMIT.is_match(&all) || SIGNED_OUT.is_match(&all);
            r.error = Some(pick(&[err.trim(), &last, &format!("freebuff exited with code {}", exit_text(code))], 2000));
        }
    }
    r.text = f.text;
    r.session_id = f.session;
    r
}

async fn check_freebuff(model: &str, env: &Env) -> Check {
    let ver = quick("freebuff", &args(&["--version"]), env, 30).await;
    if ver.code == Some(-1) || (ver.code != Some(0) && ver.stdout.trim().is_empty()) {
        return (false, format!("freebuff CLI not found: {}", pick(&[&ver.stderr, &ver.stdout], 200)));
    }
    let version = ver.stdout.trim().lines().last().unwrap_or("installed").to_string();
    if !freebuff_dir(env).join("credentials.json").exists() {
        return (false, format!("Freebuff {version} is installed but not signed in. Click “Log in with Freebuff”, approve in the browser, then test again."));
    }
    let scratch = ["AGENT_HUB_SCRATCHPAD", "AGENT_HUB_CWD"]
        .iter()
        .find_map(|k| get(env, k))
        .map_or_else(|| cfg().workspace.join("freebuff-check"), PathBuf::from);
    let _ = fs::create_dir_all(&scratch);
    let mut env = env.clone();
    env.push(("AGENT_HUB_CWD".into(), scratch.to_string_lossy().into_owned()));
    let job = Job {
        kind: "freebuff".into(),
        model: model.into(),
        effort: String::new(),
        plan: false,
        fork: false,
        session: None,
        prompt: "Reply with just: OK".into(),
        system: String::new(),
        env,
        cancel: CancellationToken::new(),
    };
    let r = run_freebuff(job, &Quiet, Some(Duration::from_secs(120))).await;
    if r.ok {
        let m = if model.is_empty() { String::new() } else { format!(" ({model})") };
        return (true, format!("Freebuff {version} answered{m}"));
    }
    (false, pick(&[r.error.as_deref().unwrap_or(""), "No answer"], 500))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_clash_is_retried() {
        let r = |e: &str, text: &str| RunResult { error: Some(e.into()), text: text.into(), ..Default::default() };
        assert!(auth_clash(&r("Failed to refresh OAuth token: another Claude Code process is refreshing it or exited mid-refresh.", "")));
        assert!(!auth_clash(&r("Failed to refresh OAuth token: another Claude Code process is refreshing it", "half a reply")));
        assert!(!auth_clash(&r("exit code 1", "")));
    }

    #[test]
    fn limits_and_resets() {
        assert!(LIMIT.is_match("Claude AI usage limit reached|1735689600"));
        assert!(LIMIT.is_match("HTTP 429"));
        assert!(!LIMIT.is_match("error 14290"));
        assert_eq!(parse_reset("reached|1735689600"), Some(1_735_689_600_000));
        assert_eq!(parse_reset("reached|17356"), None);
        use chrono::{TimeZone, Utc};
        let now = Utc.with_ymd_and_hms(2026, 12, 20, 16, 17, 0).unwrap();
        let at = |t: &str| parse_reset_words(t, now).map(|ms| Utc.timestamp_millis_opt(ms).unwrap().to_rfc3339());
        assert_eq!(at("You've hit your 5-hour limit · resets 8:10pm (UTC)").as_deref(), Some("2026-12-20T20:10:00+00:00"));
        assert_eq!(at("limit · resets 9am (Europe/Paris)").as_deref(), Some("2026-12-21T09:00:00+00:00"));
        assert_eq!(at("weekly limit · resets Jan 2, 12am").as_deref(), Some("2027-01-02T00:00:00+00:00"));
        assert_eq!(at("resets Dec 22 at 3:30pm").as_deref(), Some("2026-12-22T15:30:00+00:00"));
        assert_eq!(at("nothing here"), None);
    }

    #[test]
    fn freebuff_text() {
        let m = [
            json!({"variant":"user","content":"q"}),
            json!({"variant":"ai","blocks":[{"type":"text","textType":"reasoning","content":"hm"},{"type":"text","content":"a"},{"type":"tool"},{"type":"text","content":"b"}]}),
            json!({"variant":"ai","content":"c"}),
        ];
        assert_eq!(assistant_text(&m), "ab\n\nc");
    }
}
