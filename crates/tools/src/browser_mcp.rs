//! `browser-mcp`: lets agents use the browsers the user has open on their desktop (Zen, Brave, …)
//! through the Agent Hub extension. No debug port and no socat: the extension connects to the hub and
//! this server sends it commands through `POST /api/browser/call` with the run's token.
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use base64::Engine;
use serde_json::{json, Map, Value};

pub struct Hub {
    url: String,
    token: String,
    cwd: PathBuf,
}

impl Hub {
    pub fn from_env() -> Self {
        let var = |k: &str| std::env::var(k).unwrap_or_default();
        let url = var("AGENT_HUB_URL");
        let cwd = [var("AGENT_HUB_CWD"), var("PWD")].into_iter().find(|s| !s.is_empty()).unwrap_or_else(|| ".".into());
        Self {
            url: if url.is_empty() { "http://127.0.0.1:3000".into() } else { url.trim_end_matches('/').into() },
            token: var("AGENT_HUB_TOKEN"),
            cwd: cwd.into(),
        }
    }

    fn call(&self, browser: &str, method: &str, params: Value, wait: u64) -> Result<Value> {
        if self.token.is_empty() {
            bail!("AGENT_HUB_TOKEN is not set: this server only works inside an Agent Hub run");
        }
        let agent = crate::download::agent(Duration::from_secs(wait + 15));
        let body = json!({ "browser": browser, "method": method, "params": params, "timeoutSec": wait });
        let mut res = agent
            .post(format!("{}/api/browser/call", self.url))
            .header("content-type", "application/json")
            .header("x-agent-hub-token", &self.token)
            .send(body.to_string())
            .context("the hub is unreachable")?;
        let text = res.body_mut().with_config().limit(96 * 1024 * 1024).read_to_string()?;
        let j: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        match j["error"].as_str().filter(|e| !e.is_empty()) {
            Some(e) => bail!("{e}"),
            None if !res.status().is_success() => bail!("HTTP {}", res.status().as_u16()),
            None => Ok(j),
        }
    }
}

fn props(extra: Value) -> Value {
    let mut p = Map::new();
    p.insert("browser".into(), json!({ "type": "string", "description": "Which browser, e.g. \"zen\" or \"brave\" (see browser_list). Needed only when more than one is connected." }));
    p.insert("tabId".into(), json!({ "type": "number", "description": "Tab to use (from browser_tabs). Default: the active tab of the focused window." }));
    if let Value::Object(e) = extra {
        p.extend(e);
    }
    Value::Object(p)
}
fn tool(name: &str, description: &str, extra: Value, required: &[&str]) -> Value {
    json!({ "name": name, "description": description, "inputSchema": { "type": "object", "properties": props(extra), "required": required } })
}
const TARGET: &str = "Pick the element with `ref` (from browser_snapshot), a CSS `selector`, or its visible `text`.";

pub fn tools() -> Value {
    let target = || {
        json!({
            "ref": { "type": "string", "description": "Element ref from the last browser_snapshot, e.g. \"e12\"" },
            "selector": { "type": "string", "description": "CSS selector" },
            "text": { "type": "string", "description": "Visible text of the element (links, buttons, labels)" }
        })
    };
    let merge = |mut a: Value, b: Value| {
        if let (Value::Object(a), Value::Object(b)) = (&mut a, b) {
            a.extend(b);
        }
        a
    };
    json!([
        { "name": "browser_list", "description": "The user's own browsers that are connected to the hub right now (Zen, Brave, …). They are the user's real browsers with their logins: act as the user asked, nothing more.", "inputSchema": { "type": "object", "properties": {} } },
        tool("browser_tabs", "List the open tabs (tabId, title, url, which is active) of a connected browser.", json!({}), &[]),
        tool("browser_open", "Open a URL in a new tab and wait for it to load. Returns the tab.", json!({
            "url": { "type": "string" },
            "background": { "type": "boolean", "description": "Open it without switching to it (default false)" }
        }), &["url"]),
        tool("browser_navigate", "In a tab: go to a URL, or go back, forward or reload. Waits for the page to load.", json!({
            "url": { "type": "string" },
            "go": { "type": "string", "enum": ["back", "forward", "reload"] }
        }), &[]),
        tool("browser_switch_tab", "Bring a tab to the front (also its window).", json!({}), &["tabId"]),
        tool("browser_close_tab", "Close a tab.", json!({}), &["tabId"]),
        tool("browser_snapshot", "Read the page: title, URL and its visible text as an outline. Links, buttons, fields and other things you can act on are marked [e12]; pass that ref to browser_click / browser_type. Take a new snapshot after the page changes.", json!({
            "selector": { "type": "string", "description": "Only this part of the page (CSS selector)" },
            "maxChars": { "type": "number", "description": "Cut the text at this length (default 30000)" }
        }), &[]),
        tool("browser_click", &format!("Click an element. {TARGET}"), target(), &[]),
        tool("browser_type", &format!("Type into a field (input, textarea, editable area) or choose an option of a <select>. {TARGET}"), merge(target(), json!({
            "value": { "type": "string", "description": "Text to type, or the option to choose" },
            "clear": { "type": "boolean", "description": "Replace what is there (default true)" },
            "submit": { "type": "boolean", "description": "Press Enter afterwards" }
        })), &["value"]),
        tool("browser_press", "Press a key (Enter, Escape, Tab, ArrowDown, a letter …) in the focused element, or in the element given by ref/selector.", merge(target(), json!({
            "key": { "type": "string" }
        })), &["key"]),
        tool("browser_scroll", "Scroll the page by a number of pixels, or until an element is in view.", merge(target(), json!({
            "dy": { "type": "number", "description": "Pixels down (negative: up). Default: one screen" }
        })), &[]),
        tool("browser_screenshot", "Screenshot of what the tab shows (it is brought to the front first). Optionally saved as a PNG file.", json!({
            "path": { "type": "string", "description": "Also save it here (relative paths: the working folder)" }
        }), &[]),
        tool("browser_eval", "Run JavaScript in the page and return the result (JSON). The code is a function body: use `return`. Sites with a strict content security policy may refuse it in Zen; Brave then falls back to its debugger.", json!({
            "code": { "type": "string" }
        }), &["code"]),
        tool("browser_wait", "Wait until some text or a CSS selector appears on the page.", json!({
            "text": { "type": "string" },
            "selector": { "type": "string" },
            "timeoutSec": { "type": "number", "description": "Default 15" }
        }), &[])
    ])
}

fn method_for(tool: &str) -> Option<&'static str> {
    Some(match tool {
        "browser_list" => "browsers",
        "browser_tabs" => "tabs",
        "browser_open" => "open",
        "browser_navigate" => "navigate",
        "browser_switch_tab" => "activate",
        "browser_close_tab" => "close",
        "browser_snapshot" => "snapshot",
        "browser_click" => "click",
        "browser_type" => "type",
        "browser_press" => "press",
        "browser_scroll" => "scroll",
        "browser_screenshot" => "screenshot",
        "browser_eval" => "eval",
        "browser_wait" => "wait",
        _ => return None,
    })
}

fn resolve(cwd: &Path, p: &str) -> PathBuf {
    let p = Path::new(p);
    if p.is_absolute() { p.into() } else { cwd.join(p) }
}

/// The answer as MCP content: snapshots as plain text, screenshots as an image.
fn content(hub: &Hub, tool: &str, args: &Value, v: Value) -> Result<Vec<Value>> {
    let r = &v["result"];
    let who = v["browser"].as_str().unwrap_or("");
    if tool == "browser_screenshot" {
        let url = r["dataUrl"].as_str().context("the browser sent no picture")?;
        let b64 = url.split_once(",").map_or(url, |x| x.1);
        let mut out = vec![json!({ "type": "image", "data": b64, "mimeType": "image/png" })];
        if let Some(p) = args["path"].as_str().filter(|p| !p.is_empty()) {
            let file = resolve(&hub.cwd, p);
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64).context("bad picture data")?;
            if let Some(d) = file.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(&file, bytes).with_context(|| format!("could not save {}", file.display()))?;
            out.push(json!({ "type": "text", "text": format!("Saved {}", file.display()) }));
        }
        return Ok(out);
    }
    let text = match (tool, r) {
        ("browser_snapshot", r) if r["text"].is_string() => {
            format!("{who} · tab {} · {}\n{}\n\n{}", r["tabId"], r["title"].as_str().unwrap_or(""), r["url"].as_str().unwrap_or(""), r["text"].as_str().unwrap_or(""))
        }
        ("browser_list", _) => serde_json::to_string_pretty(&v["browsers"]).unwrap_or_default(),
        (_, Value::String(s)) => s.clone(),
        (_, r) => serde_json::to_string_pretty(r).unwrap_or_default(),
    };
    Ok(vec![json!({ "type": "text", "text": text })])
}

fn call_tool(hub: &Hub, id: Value, params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or("");
    let Some(method) = method_for(name) else {
        return json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": format!("Unknown tool: {name}") } });
    };
    let args = params.get("arguments").cloned().filter(Value::is_object).unwrap_or_else(|| json!({}));
    let browser = args["browser"].as_str().unwrap_or("").to_string();
    let wait = match method {
        "wait" => args["timeoutSec"].as_u64().unwrap_or(15) + 10,
        "open" | "navigate" => 90,
        _ => 60,
    };
    let mut p = args.clone();
    if let Some(o) = p.as_object_mut() {
        o.remove("browser");
        o.remove("path");
    }
    let r = hub.call(&browser, method, p, wait).and_then(|v| content(hub, name, &args, v));
    let (content, error) = match r {
        Ok(c) => (c, false),
        Err(e) => (vec![json!({ "type": "text", "text": format!("{e:#}") })], true),
    };
    json!({ "jsonrpc": "2.0", "id": id, "result": { "content": content, "isError": error } })
}

/// Serve until the input ends, then finish the calls still running.
pub fn serve<W: Write + Send + 'static>(hub: Hub, input: impl BufRead, output: W) {
    let hub = Arc::new(hub);
    let output = Arc::new(Mutex::new(output));
    let send = |out: &Mutex<W>, msg: Value| {
        let mut o = out.lock().unwrap_or_else(|e| e.into_inner());
        let _ = writeln!(o, "{msg}").and_then(|_| o.flush());
    };
    let mut calls = vec![];
    for line in input.split(b'\n').map_while(Result::ok) {
        let Ok(msg) = serde_json::from_slice::<Value>(&line) else { continue };
        let Some(id) = msg.get("id").cloned() else { continue };
        let params = msg["params"].clone();
        let ok = |result: Value| json!({ "jsonrpc": "2.0", "id": id, "result": result });
        let reply = match msg["method"].as_str().unwrap_or("") {
            "initialize" => ok(json!({
                "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2024-11-05"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "browser", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "These tools drive the user's own desktop browsers (Zen, Brave) where they are signed in to their accounts. Use browser_snapshot to read a page and its [eN] refs to click or type. Don't buy, post, send, delete or change account settings unless the user asked for exactly that."
            })),
            "tools/list" => ok(json!({ "tools": tools() })),
            "ping" => ok(json!({})),
            "tools/call" => {
                let (hub, output) = (hub.clone(), output.clone());
                calls.retain(|c: &std::thread::JoinHandle<()>| !c.is_finished());
                calls.push(std::thread::spawn(move || send(&output, call_tool(&hub, id, &params))));
                continue;
            }
            m => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": format!("Method not found: {m}") } }),
        };
        send(&output, reply);
    }
    for c in calls {
        let _ = c.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_method() {
        for t in tools().as_array().unwrap() {
            assert!(method_for(t["name"].as_str().unwrap()).is_some(), "{}", t["name"]);
        }
    }

    #[test]
    fn screenshot_is_an_image_and_can_be_saved() {
        let d = tempfile::tempdir().unwrap();
        let hub = Hub { url: String::new(), token: String::new(), cwd: d.path().into() };
        let png = base64::engine::general_purpose::STANDARD.encode(b"\x89PNG..");
        let v = json!({ "browser": "brave", "result": { "dataUrl": format!("data:image/png;base64,{png}") } });
        let c = content(&hub, "browser_screenshot", &json!({ "path": "shots/a.png" }), v).unwrap();
        assert_eq!(c[0]["type"], "image");
        assert_eq!(std::fs::read(d.path().join("shots/a.png")).unwrap(), b"\x89PNG..");
    }

    #[test]
    fn without_a_token_it_says_so() {
        let hub = Hub { url: "http://127.0.0.1:9".into(), token: String::new(), cwd: ".".into() };
        let r = call_tool(&hub, json!(1), &json!({ "name": "browser_tabs", "arguments": {} }));
        assert_eq!(r["result"]["isError"], true);
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("AGENT_HUB_TOKEN"));
    }
}
