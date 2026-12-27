//! Drives `claude auth login` and `freebuff login` headlessly: hands their URL to the user's browser and
//! pipes Claude's pasted code back.
use crate::hub::hub;
use crate::js::*;
use crate::proc::{self, args, Env};
use crate::steps::strip_ansi;
use regex::Regex;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

struct Login {
    stop: CancellationToken,
    closed: CancellationToken,
    stdin: mpsc::Sender<String>,
    output: Arc<Mutex<String>>,
}

static CLAUDE: Mutex<Option<Arc<Login>>> = Mutex::new(None);
/// the Claude account (agent id) the login under way is for
static CLAUDE_FOR: Mutex<String> = Mutex::new(String::new());
static FREEBUFF: Mutex<Option<Arc<Login>>> = Mutex::new(None);

/// Starts the CLI and waits for the URL it prints; the process then keeps waiting for the approval.
/// A login that was already running is ended.
async fn start(slot: &'static Mutex<Option<Arc<Login>>>, cmd: &str, a: &[&str], env: Env, url: &'static Regex, wait: u64, keep: Option<Duration>) -> Res<String> {
    if let Some(old) = lock(slot).take() {
        old.stop.cancel();
    }
    let mut child = proc::command(cmd, &args(a), Path::new("."), &env)
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{cmd}: {e}"))?;
    let (tx, mut rx) = mpsc::channel::<String>(4);
    let login = Arc::new(Login { stop: CancellationToken::new(), closed: CancellationToken::new(), stdin: tx, output: Arc::default() });
    *lock(slot) = Some(login.clone());
    let (found, result) = oneshot::channel::<Res<String>>();
    let me = login.clone();
    tokio::spawn(async move {
        let pid = child.id().unwrap_or(0);
        let mut stdin = child.stdin.take().expect("piped");
        let (mut so, mut se) = (child.stdout.take().expect("piped"), child.stderr.take().expect("piped"));
        let (mut b1, mut b2) = ([0u8; 4096], [0u8; 4096]);
        let (mut o_open, mut e_open) = (true, true);
        let mut raw: Vec<u8> = vec![];
        let mut found = Some(found);
        let mut status = None;
        let end = tokio::time::sleep(keep.unwrap_or(Duration::from_secs(86_400)));
        tokio::pin!(end);
        while status.is_none() || o_open || e_open {
            let n = tokio::select! {
                r = so.read(&mut b1), if o_open => { let n = r.unwrap_or(0); o_open = n > 0; raw.extend_from_slice(&b1[..n]); n }
                r = se.read(&mut b2), if e_open => { let n = r.unwrap_or(0); e_open = n > 0; raw.extend_from_slice(&b2[..n]); n }
                Some(line) = rx.recv() => { let _ = stdin.write_all(line.as_bytes()).await; let _ = stdin.flush().await; 0 }
                s = child.wait(), if status.is_none() => { status = Some(s.ok().and_then(|s| s.code())); 0 }
                _ = me.stop.cancelled() => break,
                _ = &mut end => break,
            };
            if n > 0 {
                let text = strip_ansi(&String::from_utf8_lossy(&raw));
                if let (Some(m), true) = (url.find(&text), found.is_some()) {
                    let _ = found.take().unwrap().send(Ok(m.as_str().into()));
                }
                *lock(&me.output) = text;
            }
        }
        if status.is_none() {
            proc::group(pid, libc::SIGTERM);
            if tokio::time::timeout(Duration::from_secs(5), child.wait()).await.is_err() {
                proc::group(pid, libc::SIGKILL);
                let _ = child.wait().await;
            }
        }
        if let Some(f) = found {
            let said = lock(&me.output).trim().to_string();
            let code = status.flatten().map_or("null".into(), |c| c.to_string());
            let _ = f.send(Err(if said.is_empty() { format!("exited with {code} before printing a URL") } else { tail16(&said, 500).into() }));
        }
        me.closed.cancel();
        let mut s = lock(slot);
        if s.as_ref().is_some_and(|l| Arc::ptr_eq(l, &me)) {
            *s = None;
        }
    });
    match tokio::time::timeout(Duration::from_secs(wait), result).await {
        Ok(Ok(r)) => r,
        Ok(Err(_)) => Err(format!("{cmd} login failed")),
        Err(_) => {
            login.stop.cancel();
            Err(format!("No login URL printed: {}", tail16(lock(&login.output).trim(), 500)))
        }
    }
}

/// Signs the Claude account `id` in: "claude" is the first one, the others (claude-2…) keep theirs in a folder
/// of their own.
pub async fn start_claude(id: &str, console: bool) -> Res<String> {
    static URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"https://\S+").unwrap());
    let mode = if console { "--console" } else { "--claudeai" };
    if hub().kind(id)? != "claude" {
        return Err("That is not a Claude account.".into());
    }
    let mut env: Env = hub().env_for(id).into_iter().filter(|(k, _)| k == "CLAUDE_CONFIG_DIR").collect();
    env.push(("BROWSER".into(), "false".into()));
    *lock(&CLAUDE_FOR) = id.to_string();
    // abandoned after 10 minutes
    start(&CLAUDE, "claude", &["auth", "login", mode], env, &URL, 30, Some(Duration::from_secs(600))).await
}

pub async fn submit_claude_code(code: &str) -> Res<(bool, String)> {
    let Some(l) = lock(&CLAUDE).clone() else {
        return Err("No login in progress. Click \"Log in with Claude\" again.".into());
    };
    let before = lock(&l.output).len();
    let _ = l.stdin.send(format!("{}\n", code.trim())).await;
    let _ = tokio::time::timeout(Duration::from_secs(60), l.closed.cancelled()).await;
    l.stop.cancel();
    let said = lock(&l.output).get(before..).unwrap_or("").trim().to_string();
    let id = lock(&CLAUDE_FOR).clone();
    let (ok, info) = hub().connect(if id.is_empty() { "claude" } else { &id }).await?;
    Ok((ok, if ok || said.is_empty() { info } else { format!("{info}\n{said}") }))
}

pub async fn start_freebuff(mut env: Env) -> Res<String> {
    static URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"https?://[^\s"'<>]+"#).unwrap());
    env.push(("NO_COLOR".into(), "1".into()));
    start(&FREEBUFF, "freebuff", &["login"], env, &URL, 60, None).await
}
