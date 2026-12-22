//! The user's own browsers (Zen, Brave, …) through the Agent Hub extension: no debug port, no socat.
//! The extension opens a WebSocket to the hub with the key it got when it was paired; agents send it
//! commands through `POST /api/browser/call` (the `browser-mcp` server does that for them).
//! A browser only takes commands from agents working for the user who paired it.
use crate::js::*;
use axum::extract::ws::{Message, WebSocket};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

struct Conn {
    user: String,
    /// "zen", "brave", … as the extension names its browser
    name: String,
    agent: String,
    since: i64,
    tx: mpsc::UnboundedSender<String>,
}

#[derive(Default)]
struct Browsers {
    conns: HashMap<u64, Conn>,
    /// command id → who waits for its answer
    waiting: HashMap<u64, (u64, oneshot::Sender<Result<Value, String>>)>,
}

static B: LazyLock<Mutex<Browsers>> = LazyLock::new(Default::default);
static NEXT: AtomicU64 = AtomicU64::new(1);

/// Longest a command may take (the agent may ask for less).
const MAX_WAIT: Duration = Duration::from_secs(300);

/// Serve one connected extension until it goes away.
pub async fn serve(mut ws: WebSocket, user: String, name: String, agent: String) {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let name = clean_name(&name);
    lock(&B).conns.insert(id, Conn { user: user.clone(), name: name.clone(), agent: head16(&agent, 300).into(), since: now_ms(), tx });
    println!("[agent-hub] browser connected: {name} for {user}");
    let _ = ws.send(Message::Text(json!({ "type": "hello", "id": id, "user": user }).to_string().into())).await;
    let mut ping = tokio::time::interval(Duration::from_secs(20));
    loop {
        tokio::select! {
            out = rx.recv() => match out {
                Some(s) => if ws.send(Message::Text(s.into())).await.is_err() { break },
                None => break,
            },
            msg = ws.recv() => match msg {
                Some(Ok(Message::Text(t))) => answer(id, t.as_str()),
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {}
            },
            _ = ping.tick() => if ws.send(Message::Ping(Default::default())).await.is_err() { break },
        }
    }
    let mut b = lock(&B);
    b.conns.remove(&id);
    // commands this browser had not answered fail now instead of waiting out their time
    let gone: Vec<u64> = b.waiting.iter().filter(|(_, (c, _))| *c == id).map(|(k, _)| *k).collect();
    for k in gone {
        if let Some((_, w)) = b.waiting.remove(&k) {
            let _ = w.send(Err(format!("{name} disconnected before it answered")));
        }
    }
    println!("[agent-hub] browser disconnected: {name} for {user}");
}

fn clean_name(s: &str) -> String {
    let s: String = s.chars().filter(|c| c.is_alphanumeric() || " -_.".contains(*c)).collect();
    let s = head16(s.trim(), 40).to_lowercase();
    if s.is_empty() { "browser".into() } else { s }
}

fn answer(conn: u64, text: &str) {
    let Some(v) = parse_json::<Value>(text) else { return };
    let Some(id) = v["id"].as_u64() else { return }; // keep-alive and other notes
    let mut b = lock(&B);
    // only the browser that was asked may answer
    if b.waiting.get(&id).is_some_and(|(c, _)| *c == conn) {
        let (_, w) = b.waiting.remove(&id).expect("checked");
        let r = match v.get("error").filter(|e| !e.is_null()) {
            Some(e) => Err(e.as_str().map_or_else(|| e.to_string(), str::to_string)),
            None => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
        };
        let _ = w.send(r);
    }
}

/// The user's connected browsers.
pub fn list(user: &str) -> Vec<Value> {
    let b = lock(&B);
    let mut v: Vec<(&u64, &Conn)> = b.conns.iter().filter(|(_, c)| c.user == user).collect();
    v.sort_by_key(|(id, _)| **id);
    v.into_iter().map(|(id, c)| json!({ "id": id, "name": c.name, "userAgent": c.agent, "connectedAt": c.since })).collect()
}

/// Which browser a command goes to: by id or name (start of it is enough); with one connected, that one.
fn pick(user: &str, want: &str) -> Result<(u64, String, mpsc::UnboundedSender<String>), String> {
    let b = lock(&B);
    let mine: Vec<(&u64, &Conn)> = b.conns.iter().filter(|(_, c)| c.user == user).collect();
    let names = || mine.iter().map(|(_, c)| c.name.as_str()).collect::<Vec<_>>().join(", ");
    if mine.is_empty() {
        return Err("No browser is connected. Install the Agent Hub extension in Zen or Brave (browser-extension/ in the hub's repo), open its popup and pair it with your hub account.".into());
    }
    let want = want.trim().to_lowercase();
    let hit: Vec<&(&u64, &Conn)> = if want.is_empty() {
        mine.iter().collect()
    } else {
        let exact: Vec<_> = mine.iter().filter(|(id, c)| c.name == want || id.to_string() == want).collect();
        if exact.is_empty() { mine.iter().filter(|(_, c)| c.name.starts_with(&want)).collect() } else { exact }
    };
    match hit[..] {
        [(id, c)] => Ok((**id, c.name.clone(), c.tx.clone())),
        [] => Err(format!("No connected browser is called “{want}”. Connected: {}", names())),
        _ if want.is_empty() => Err(format!("More than one browser is connected ({}): say which one with `browser`.", names())),
        // the same browser connected twice (two profiles): the newest
        _ => {
            let (id, c) = hit.iter().max_by_key(|(id, _)| **id).expect("not empty");
            Ok((**id, c.name.clone(), c.tx.clone()))
        }
    }
}

/// Run one command in one of the user's browsers and wait for its answer.
pub async fn call(user: &str, browser: &str, method: &str, params: Value, wait: Option<u64>) -> Res<Value> {
    if method == "browsers" {
        return Ok(json!({ "browsers": list(user) }));
    }
    let (conn, name, tx) = pick(user, browser)?;
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (done, rx) = oneshot::channel();
    lock(&B).waiting.insert(id, (conn, done));
    if tx.send(json!({ "id": id, "method": method, "params": params }).to_string()).is_err() {
        lock(&B).waiting.remove(&id);
        return Err(format!("{name} just disconnected"));
    }
    let limit = wait.map_or(Duration::from_secs(60), |s| Duration::from_secs(s.max(1))).min(MAX_WAIT);
    match tokio::time::timeout(limit, rx).await {
        Ok(Ok(r)) => r.map(|v| json!({ "browser": name, "result": v })),
        Ok(Err(_)) => Err(format!("{name} disconnected before it answered")),
        Err(_) => {
            lock(&B).waiting.remove(&id);
            Err(format!("{name} did not answer within {} s", limit.as_secs()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_tidy() {
        assert_eq!(clean_name("Brave"), "brave");
        assert_eq!(clean_name("  <Zen>\n "), "zen");
        assert_eq!(clean_name(""), "browser");
    }

    #[tokio::test]
    async fn commands_reach_the_users_browser_only() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let conn = NEXT.fetch_add(1, Ordering::Relaxed);
        lock(&B).conns.insert(conn, Conn { user: "ana-t".into(), name: "zen".into(), agent: String::new(), since: 0, tx });
        assert!(call("bob-t", "", "tabs", json!({}), Some(1)).await.unwrap_err().contains("No browser"));
        assert!(call("ana-t", "brave", "tabs", json!({}), Some(1)).await.unwrap_err().contains("Connected: zen"));
        let job = tokio::spawn(async { call("ana-t", "z", "tabs", json!({ "x": 1 }), Some(5)).await });
        let sent: Value = serde_json::from_str(&rx.recv().await.unwrap()).unwrap();
        assert_eq!(sent["method"], "tabs");
        // another browser can't answer for this one
        answer(conn + 1000, &json!({ "id": sent["id"], "result": "forged" }).to_string());
        answer(conn, &json!({ "id": sent["id"], "result": [1, 2] }).to_string());
        assert_eq!(job.await.unwrap().unwrap(), json!({ "browser": "zen", "result": [1, 2] }));
        lock(&B).conns.remove(&conn);
    }
}
