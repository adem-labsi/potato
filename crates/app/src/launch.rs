//! Starting up: one window per session, and the local hub's container.
use crate::client::{client, DEFAULT_SERVER};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

pub fn container() -> String {
    std::env::var("AGENT_HUB_CONTAINER").unwrap_or_else(|_| "potato".into())
}

fn socket() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    dir.join(std::env::var("AGENT_HUB_SOCKET").unwrap_or_else(|_| "agent-hub-app.sock".into()))
}

/// True when a window is already open (it is asked to come to the front).
pub fn raise_existing() -> bool {
    let Ok(mut s) = UnixStream::connect(socket()) else { return false };
    let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
    s.write_all(token.as_bytes()).is_ok()
}

pub fn listen(on_raise: impl Fn(String) + Send + 'static) {
    let p = socket();
    let _ = std::fs::remove_file(&p);
    let Ok(l) = UnixListener::bind(&p) else { return };
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let mut token = String::new();
            let _ = s.set_read_timeout(Some(Duration::from_secs(1)));
            let _ = s.take(4096).read_to_string(&mut token);
            on_raise(token);
        }
    });
}

/// Recreate the host folders of the container's bind mounts. Deleting the clone (or one of its runtime
/// folders) would otherwise make `podman start` fail with "cannot stat ...: No such file or directory".
fn ensure_bind_dirs(name: &str) {
    let format = r#"{{range .Mounts}}{{.Type}} {{.Source}}{{"\n"}}{{end}}"#;
    let Ok(out) = Command::new("podman").args(["inspect", "--format", format, name]).output() else { return };
    if !out.status.success() {
        return;
    }
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some(path) = line.strip_prefix("bind ") {
            let _ = std::fs::create_dir_all(path);
        }
    }
}

/// Makes sure the hub answers, starting its container when it's the one on this computer.
pub fn ensure_hub() -> Result<(), String> {
    if client().healthy() {
        return Ok(());
    }
    let server = client().server();
    if server != DEFAULT_SERVER {
        return Err(format!("No Agent Hub answers at {server}."));
    }
    let name = container();
    ensure_bind_dirs(&name);
    let out = Command::new("podman").args(["start", &name]).output().map_err(|e| format!("podman could not be started: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let until = Instant::now() + Duration::from_secs(60);
    while Instant::now() < until {
        if client().healthy() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let logs = Command::new("podman").args(["logs", "--tail", "15", &name]).output();
    let logs = logs.map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))).unwrap_or_default();
    Err(format!("The hub didn't answer within a minute.\n\n{}", logs.trim()))
}
