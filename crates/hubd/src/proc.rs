//! Child processes in their own process group, so a timeout or Stop also ends everything they started.
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use std::sync::atomic::{AtomicU32, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::process::Command;
use tokio::time::{sleep_until, Instant};
use tokio_util::sync::CancellationToken;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Killed {
    Timeout,
    Stopped,
}

#[derive(Debug)]
pub struct ProcOut {
    /// None: ended by a signal; -1: could not start
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub killed: Option<Killed>,
}

pub type Env = Vec<(String, String)>;
pub type OnLine<'a> = &'a mut (dyn FnMut(&str) + Send);

pub struct Spec<'a> {
    pub cmd: &'a str,
    pub args: &'a [String],
    pub cwd: &'a Path,
    pub env: &'a Env,
    pub timeout: Duration,
    pub cancel: Option<CancellationToken>,
    pub on_line: Option<OnLine<'a>>,
    pub on_err: Option<OnLine<'a>>,
    pub max: usize,
    /// lines to write to the program's input; an empty line, or the sender going away, closes it
    pub stdin: Option<mpsc::UnboundedReceiver<String>>,
    /// set to the program's pid once it started
    pub pid: Option<&'a AtomicU32>,
}

pub fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

pub fn group(pid: u32, sig: i32) {
    if pid > 1 {
        // SAFETY: plain syscall; the group was created by `process_group(0)` for this child
        unsafe { libc::kill(-(pid as i32), sig) };
    }
}

pub fn command(cmd: &str, args: &[String], cwd: &Path, env: &Env) -> Command {
    let mut c = Command::new(cmd);
    c.args(args)
        .current_dir(cwd)
        // the hub's own secrets are none of the agents' business
        .env_remove("HUB_SECRET")
        .env_remove("ADMIN_PASSWORD")
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    c
}

/// Splits a byte stream into trimmed, non-empty lines.
struct Lines<'a> {
    buf: Vec<u8>,
    all: Vec<u8>,
    max: usize,
    cb: Option<OnLine<'a>>,
}
impl Lines<'_> {
    fn emit(&mut self, line: &[u8]) {
        let s = String::from_utf8_lossy(line);
        let s = s.trim();
        if let (false, Some(cb)) = (s.is_empty(), self.cb.as_mut()) {
            cb(s);
        }
    }
    fn feed(&mut self, data: &[u8]) {
        if self.all.len() < self.max {
            self.all.extend_from_slice(data);
        }
        if self.cb.is_none() {
            return;
        }
        let scanned = self.buf.len();
        self.buf.extend_from_slice(data);
        let mut start = 0;
        let mut from = scanned;
        while let Some(i) = self.buf[from..].iter().position(|b| *b == b'\n') {
            let line = self.buf[start..from + i].to_vec();
            start = from + i + 1;
            from = start;
            self.emit(&line);
        }
        self.buf.drain(..start);
    }
    fn end(&mut self) {
        let rest = std::mem::take(&mut self.buf);
        self.emit(&rest);
    }
}

pub async fn run(s: Spec<'_>) -> ProcOut {
    let piped = s.stdin.is_some();
    let mut child = match command(s.cmd, s.args, s.cwd, s.env).stdin(if piped { Stdio::piped() } else { Stdio::null() }).spawn() {
        Ok(c) => c,
        Err(e) => return ProcOut { code: Some(-1), stdout: String::new(), stderr: format!("{}: {e}", s.cmd), killed: None },
    };
    let pid = child.id().unwrap_or(0);
    if let Some(p) = s.pid {
        p.store(pid, Ordering::Relaxed);
    }
    if let (Some(mut rx), Some(mut input)) = (s.stdin, child.stdin.take()) {
        tokio::spawn(async move {
            while let Some(line) = rx.recv().await {
                if line.is_empty() || input.write_all(format!("{line}\n").as_bytes()).await.is_err() {
                    break;
                }
                let _ = input.flush().await;
            }
        });
    }
    let mut so = child.stdout.take().expect("piped");
    let mut se = child.stderr.take().expect("piped");
    let mut out = Lines { buf: vec![], all: vec![], max: s.max, cb: s.on_line };
    let mut err = Lines { buf: vec![], all: vec![], max: s.max, cb: s.on_err };
    let (mut b1, mut b2) = (vec![0u8; 64 * 1024], vec![0u8; 16 * 1024]);
    let (mut o_open, mut e_open) = (true, true);
    let mut status = None;
    let mut killed = None;
    let deadline = Instant::now() + s.timeout;
    let far = Instant::now() + Duration::from_secs(86_400 * 365);
    let mut kill_at = None;
    // a background process may keep the pipes open after the CLI itself ended: don't wait for it forever
    let mut grace = None;
    let linger = Duration::from_secs(3);
    let cancel = s.cancel.unwrap_or_default();

    while status.is_none() || o_open || e_open {
        tokio::select! {
            r = so.read(&mut b1), if o_open => match r {
                Ok(n) if n > 0 => { out.feed(&b1[..n]); if grace.is_some() { grace = Some(Instant::now() + linger) } }
                _ => o_open = false,
            },
            r = se.read(&mut b2), if e_open => match r {
                Ok(n) if n > 0 => { err.feed(&b2[..n]); if grace.is_some() { grace = Some(Instant::now() + linger) } }
                _ => e_open = false,
            },
            r = child.wait(), if status.is_none() => {
                status = Some(r.ok().and_then(|s| s.code()));
                grace = Some(Instant::now() + linger);
            }
            _ = sleep_until(grace.unwrap_or(far)), if grace.is_some() => break,
            _ = sleep_until(deadline), if killed.is_none() && status.is_none() => {
                killed = Some(Killed::Timeout);
                group(pid, libc::SIGTERM);
                kill_at = Some(Instant::now() + Duration::from_secs(5));
            }
            _ = cancel.cancelled(), if killed.is_none() && status.is_none() => {
                killed = Some(Killed::Stopped);
                group(pid, libc::SIGTERM);
                kill_at = Some(Instant::now() + Duration::from_secs(5));
            }
            _ = sleep_until(kill_at.unwrap_or(far)), if kill_at.is_some() && status.is_none() => {
                group(pid, libc::SIGKILL);
                kill_at = None;
            }
        }
    }
    if killed.is_some() {
        group(pid, libc::SIGKILL); // whatever ignored SIGTERM
    }
    out.end();
    err.end();
    ProcOut {
        code: status.flatten(),
        stdout: String::from_utf8_lossy(&out.all).into_owned(),
        stderr: String::from_utf8_lossy(&err.all).into_owned(),
        killed,
    }
}
