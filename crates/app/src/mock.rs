//! Development stand-in for hubd with rich sample data, to look at every screen without agents.
//!   agent-hub-app --mock <port> <folder with files/ and optionally web/, icons/>   (development builds)
//! Signs in anyone whose password is not "wrong". Sending a message streams a made-up reply.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

struct Hub {
    state: Mutex<Value>,
    clients: Mutex<Vec<Sender<Value>>>,
    dir: PathBuf,
}

const REPLY: &str = "Here is the **launch plan** for the garden shop.\n\n## What I made\n\n1. A poster in `/users/ann/projects/garden-shop/poster.png`\n2. A price list:\n   - herbs and *annuals*\n   - tools, see [the supplier](https://example.com/tools)\n3. ~~Old flyer~~ removed\n\n- [x] Poster\n- [ ] Print order\n\n| Item | Price | Stock |\n|:--|--:|:-:|\n| Lavender | 4.50 € | 120 |\n| Watering can, galvanised steel, 9 litres | 24.00 € | 18 |\n\n> Prices include VAT.\n\n```rust\nfn total(items: &[Item]) -> f64 {\n    items.iter().map(|i| i.price * i.amount as f64).sum() // a long comment so that this line has to scroll sideways in a tile\n}\n```\n\nRaw <b>HTML</b> stays text: <script>alert(1)</script>\n\n---\n\nDone. More at https://example.com/launch.";

fn apps(dir: &Path) -> Value {
    let a = |id: &str, name: &str, group: &str, purpose: &str, bridge: bool, opens: &str, primary: &str| {
        let words = |s: &str| s.split_whitespace().map(str::to_string).collect::<Vec<_>>();
        let web = id != "anicraft";
        json!({"id": id, "name": name, "group": group, "purpose": purpose, "web": web, "bridge": bridge, "roots": true, "opens": words(opens), "primary": words(primary),
            "installed": id != "soundcraft", "webInstalled": web && id != "soundcraft", "version": if id == "soundcraft" { Value::Null } else { json!("1.8.2") },
            "icon": dir.join(format!("icons/{id}.png")).exists().then(|| format!("/artcraft-icon/{id}"))})
    };
    json!([
        a("wordcraft", "WordCraft", "Documents", "Word processor: write and format documents (.docx, .odt, .rtf, .md), export PDF.", true, "docx odt rtf md txt html", "docx odt rtf md txt html"),
        a("gridcraft", "GridCraft", "Documents", "Spreadsheets: tables, formulas, charts (.xlsx, .csv, .ods).", true, "xlsx csv ods", "xlsx csv ods"),
        a("filmcraft", "FilmCraft", "Video & audio", "Video editing: timeline, cuts, color, titles, sound; export MP4 and more.", true, "mp4 mov png jpg", "mp4 mov"),
        a("soundcraft", "SoundCraft", "Video & audio", "Audio workstation: record, edit and mix tracks, bounce WAV/MP3.", false, "wav mp3", "wav mp3"),
        a("photocraft", "PhotoCraft", "Design & images", "Image editing: layers, masks, type, PSD files.", false, "psd png jpg jpeg webp", "psd png jpg jpeg webp"),
        a("anicraft", "AniCraft", "Design & images", "2D animation: frame-by-frame and tweened animation, export WebP/video. (No browser build: agents only.)", false, "", "")
    ])
}

fn sample(dir: &Path) -> Value {
    let t = now();
    let p = "projects/garden-shop";
    let file = |name: &str| json!({"root": "me", "path": format!("{p}/{name}"), "name": name, "size": dir.join("files").join(p).join(name).metadata().map_or(2048, |m| m.len()), "mtime": t - 60_000});
    let at = |s: &str| REPLY.split(s).next().unwrap().encode_utf16().count();
    let steps = json!([
        {"id": "s1", "kind": "thought", "label": "Thought", "status": "done", "startedAt": t - 300_000, "endedAt": t - 296_000, "offset": 0, "input": "The shop wants a calm look. I will start with the poster, then make the price list from the CSV and check the numbers before I answer."},
        {"id": "s2", "kind": "command", "label": "Ran a command", "detail": "ls -la projects/garden-shop", "status": "done", "startedAt": t - 296_000, "endedAt": t - 295_000, "offset": 0, "input": "ls -la projects/garden-shop", "output": "total 48\n-rw-r--r-- 1 ann ann  812 prices.csv\n-rw-r--r-- 1 ann ann 4096 logo.svg"},
        {"id": "s3", "kind": "render", "label": "Rendering the poster in Blender", "detail": "blender -b poster.blend -f 1", "status": "done", "startedAt": t - 295_000, "endedAt": t - 190_000, "offset": 0, "input": "blender -b poster.blend -f 1", "output": "Saved: poster.png\nTime: 01:45.12"},
        {"id": "s4", "kind": "tool", "label": "GridCraft: read prices.csv", "status": "error", "startedAt": t - 190_000, "endedAt": t - 188_000, "offset": at("\n\n| Item"), "input": "{\"path\":\"prices.csv\"}", "output": "error: row 14 has 3 columns, expected 4"},
        {"id": "s6", "kind": "agent", "label": "Running a sub-agent", "detail": "Check the supplier's prices", "status": "done", "startedAt": t - 188_000, "endedAt": t - 160_000, "offset": at("\n\n| Item"), "output": "I compared **42 items** with the supplier's list.\n\n- 41 match\n- Rosemary is 0.10 € too cheap\nagentId: a1\n<usage>tokens: 9</usage>"},
        {"id": "s6a", "kind": "command", "label": "Reading the price list", "detail": "cat prices.csv", "parent": "s6", "status": "done", "startedAt": t - 186_000, "endedAt": t - 185_000, "offset": 0, "input": "cat prices.csv", "output": "item,price"},
        {"id": "s6b", "kind": "command", "label": "Watching the export", "detail": "tail -f export.log", "background": true, "status": "running", "startedAt": t - 150_000, "offset": 0, "input": "tail -f export.log"},
        {"id": "s7", "kind": "relay", "label": "Messaging deepseek", "detail": "waiting for its reply", "status": "done", "startedAt": t - 188_000, "endedAt": t - 180_000, "offset": at("\n\n| Item"), "output": "Row 14 lacks the stock column."},
        {"id": "s5", "kind": "command", "label": "Ran a command", "detail": "python3 fix.py", "status": "done", "startedAt": t - 188_000, "endedAt": t - 187_000, "offset": at("\n\n| Item"), "input": "python3 fix.py"},
        {"id": "s8", "kind": "agent", "label": "Running a sub-agent", "detail": "Write the flyer text", "background": true, "status": "running", "startedAt": t - 90_000, "offset": REPLY.encode_utf16().count(), "input": "Write a short, friendly flyer text for the garden shop's opening. Use the price list in prices.csv."},
        {"id": "s8a", "kind": "said", "label": "Said", "parent": "s8", "status": "done", "startedAt": t - 88_000, "endedAt": t - 88_000, "offset": 0, "input": "I'll read the price list first, then draft three headlines."},
        {"id": "s8b", "kind": "command", "label": "Reading the price list", "detail": "head -20 prices.csv", "parent": "s8", "status": "done", "startedAt": t - 87_000, "endedAt": t - 86_000, "offset": 0, "input": "head -20 prices.csv", "output": "item,price,stock\nLavender,4.50,120"},
        {"id": "s8c", "kind": "said", "label": "Said", "parent": "s8", "status": "done", "startedAt": t - 60_000, "endedAt": t - 60_000, "offset": 0, "input": "Lavender and the watering cans sell best, so the headline leads with them."},
        {"id": "s9", "kind": "render", "label": "Rendering the flyer animation", "detail": "ffmpeg -i flyer_%04d.png -c:v libx264 flyer.mp4", "background": true, "status": "running", "startedAt": t - 70_000, "offset": REPLY.encode_utf16().count(), "input": "ffmpeg -i flyer_%04d.png -c:v libx264 flyer.mp4", "output": "frame=  412 fps= 31 q=28.0 size=    1024kB time=00:00:13.73 bitrate= 610.9kbits/s speed=1.03x", "progress": {"value": 0.46, "text": "00:13 of 00:30 · 1.03x"}}
    ]);
    let agent = |id: &str, name: &str, model: &str, connected: bool, enabled: bool, messages: Value| {
        json!({"id": id, "kind": id, "name": name, "model": model, "enabled": enabled, "connected": connected, "connectInfo": if connected { "Connected: replied in 2.1 s" } else { "Not connected yet" },
            "lastCheck": t, "limitedUntil": null, "busy": false, "queue": [], "options": {"model": "", "effort": "", "mode": ""}, "sessionId": null, "messages": messages, "apps": ["wordcraft", "gridcraft", "filmcraft", "photocraft"], "connectors": ["openart"], "activity": null, "todos": [], "procs": [], "session": null})
    };
    let claude = json!([
        {"id": "m0", "role": "system", "text": "Claude Code took over: OpenCode · DeepSeek reached its limit.", "at": t - 420_000},
        {"id": "m1", "role": "user", "text": "Make a poster and a price list for the garden shop. The logo is in /users/ann/projects/garden-shop/logo.svg, and the old site is https://example.com.", "at": t - 310_000, "files": [file("notes.md")]},
        {"id": "m2", "role": "assistant", "text": REPLY, "steps": steps, "run": {"model": "claude-opus-5-5", "context": 164_000, "window": 1_000_000, "output": 900}, "at": t - 180_000, "endedAt": t - 170_000, "files": [file("poster.png"), file("clip.mp4"), file("report.docx")]},
        {"id": "m3", "role": "user", "text": "Great! And a flyer?", "at": t - 120_000},
        {"id": "m4", "role": "assistant", "text": "Before I start, two questions.", "at": t - 100_000, "questions": [
            {"header": "Size", "question": "Which size should the flyer have?", "options": [{"label": "A5", "description": "Fits a letter box"}, {"label": "A6", "description": "Cheapest to print"}]},
            {"question": "Which extras do you want?", "multi": true, "options": [{"label": "QR code"}, {"label": "Map"}, {"label": "Opening hours"}]}
        ]}
    ]);
    let deepseek = json!([
        {"id": "d1", "role": "user", "from": "Claude Code", "text": "Check the numbers in prices.csv and tell me what is wrong.", "at": t - 190_000},
        {"id": "d2", "role": "assistant", "text": "Row 14 lacks the stock column. Everything else adds up: 42 items, **1,284.50 €** in total.\n\n![poster](/users/ann/projects/garden-shop/poster.png)", "at": t - 186_000, "note": "Stopped by you."},
        {"id": "d3", "role": "error", "text": "The provider answered 429: too many requests. Trying again in 20 s.", "at": t - 90_000}
    ]);
    let mut claude_agent = agent("claude", "Claude Code", "opus", true, true, claude);
    claude_agent["todos"] = json!([
        {"content": "Make the poster", "status": "completed", "activeForm": "Making the poster"},
        {"content": "Make the price list", "status": "completed", "activeForm": "Making the price list"},
        {"content": "Write the flyer", "status": "in_progress", "activeForm": "Writing the flyer"},
        {"content": "Render the flyer animation", "status": "pending", "activeForm": "Rendering the flyer animation"}]);
    claude_agent["procs"] = json!([{"pid": 4242, "name": "ffmpeg", "command": "ffmpeg -i flyer_%04d.png -c:v libx264 flyer.mp4", "startedAt": t - 70_000, "cpu": 312.0,
        "progress": {"value": 0.46, "text": "00:13 of 00:30 · 1.03x"}, "preview": {"v": 1, "name": "flyer_0013.png"}}]);
    claude_agent["session"] = json!({"background": 2});
    json!({
        "agents": {"claude": claude_agent, "opencode": agent("opencode", "OpenCode · DeepSeek", "opencode/deepseek-v4-flash-free", true, true, deepseek), "freebuff": agent("freebuff", "Freebuff", "", false, false, json!([]))},
        "order": ["claude", "opencode", "freebuff"], "activeId": "claude", "hasClaudeToken": true, "teamMode": true,
        "connectors": [
            {"id": "openart", "name": "OpenArt", "url": "https://mcp.openart.ai/mcp", "site": "https://openart.ai", "purpose": "Generate images and videos with OpenArt models; manage your OpenArt projects and library.", "connected": true, "connectedAt": t},
            {"id": "magnific", "name": "Magnific", "url": "https://mcp.magnific.com", "site": "https://magnific.com", "purpose": "Generate and edit images, video, audio and 3D; upscale; licensed stock photos, vectors and video.", "connected": false, "connectedAt": null}],
        "me": {"username": "ann", "role": "admin"},
        "projects": [
            {"id": "p1", "name": "Garden shop", "slug": "garden-shop", "description": "Poster, price list and flyers for the spring opening", "repoUrl": "https://github.com/example/garden-shop.git", "branch": "main", "createdAt": t, "updatedAt": t},
            {"id": "p2", "name": "Podcast intro", "slug": "podcast-intro", "description": "", "repoUrl": "", "branch": "main", "createdAt": t, "updatedAt": t},
            {"id": "personal", "name": "Personal (earlier work)", "slug": "", "description": "Chats and files from before projects", "repoUrl": "", "branch": null, "createdAt": 0, "updatedAt": 0, "personal": true}],
        "activeProjectId": "p1", "skills": ["blender-learning", "caveman", "claude-motion-prompts", "tenex-collage-edit", "tenex-liquid-glass-edit", "tenex-retro-desktop-edit"],
        "shared": {"apps": ["wordcraft", "gridcraft", "filmcraft", "photocraft"], "connectors": ["openart"], "blender": true}
    })
}

impl Hub {
    fn send(&self, ev: Value) {
        self.clients.lock().unwrap().retain(|c| c.send(ev.clone()).is_ok());
    }
    fn change(&self, f: impl FnOnce(&mut Value)) {
        let s = {
            let mut s = self.state.lock().unwrap();
            f(&mut s);
            s.clone()
        };
        self.send(json!({"type": "state", "state": s}));
    }

    /// A made-up run: a thought, a command, then the reply in small pieces; then what waits in the queue.
    fn reply(&self, text: String) {
        let id = format!("r{}", now());
        let plan = self.state.lock().unwrap()["agents"]["claude"]["options"]["mode"].clone();
        let act = |phase: &str, label: &str, kind: Value| json!({"messageId": id, "startedAt": now(), "phase": phase, "label": label, "kind": kind, "stepStartedAt": now()});
        self.change(|s| {
            let a = &mut s["agents"]["claude"];
            let m = a["messages"].as_array_mut().unwrap();
            m.push(json!({"id": format!("u{}", now()), "role": "user", "text": text, "at": now()}));
            m.push(json!({"id": id, "role": "assistant", "text": "", "at": now(), "pending": true, "steps": [], "mode": plan}));
            a["busy"] = json!(true);
            a["activity"] = act("thinking", "Thinking…", Value::Null);
        });
        for (n, kind, label) in [(1, "thought", "Thought"), (2, "command", "Ran a command"), (3, "render", "Rendering frame 12 of 48")] {
            let mut step = json!({"id": format!("{id}-{n}"), "kind": kind, "label": label, "status": "running", "startedAt": now(), "offset": 0, "input": "sleep 1 # sample"});
            for done in [false, true] {
                if done {
                    step["status"] = json!("done");
                    step["endedAt"] = json!(now());
                }
                let activity = act("working", label, json!(kind));
                self.state.lock().unwrap()["agents"]["claude"]["activity"] = activity.clone();
                self.send(json!({"type": "step", "agentId": "claude", "messageId": id, "step": step, "activity": activity}));
                std::thread::sleep(Duration::from_millis(700));
            }
            let mut s = self.state.lock().unwrap();
            let m = s["agents"]["claude"]["messages"].as_array_mut().unwrap().last_mut().unwrap();
            m["steps"].as_array_mut().unwrap().push(step);
        }
        let chars: Vec<char> = REPLY.chars().collect();
        for piece in chars.chunks(4) {
            let t: String = piece.iter().collect();
            {
                let mut s = self.state.lock().unwrap();
                let m = s["agents"]["claude"]["messages"].as_array_mut().unwrap().last_mut().unwrap();
                m["text"] = json!(format!("{}{t}", m["text"].as_str().unwrap()));
            }
            self.send(json!({"type": "delta", "agentId": "claude", "messageId": id, "text": t}));
            std::thread::sleep(Duration::from_millis(12));
        }
        self.change(|s| {
            let a = &mut s["agents"]["claude"];
            a["busy"] = json!(false);
            a["activity"] = Value::Null;
            if let Some(m) = a["messages"].as_array_mut().and_then(|m| m.iter_mut().find(|m| m["id"] == id.as_str())) {
                m.as_object_mut().unwrap().remove("pending");
            }
        });
        let next = {
            let mut s = self.state.lock().unwrap();
            let q = s["agents"]["claude"]["queue"].as_array_mut().unwrap();
            // everything that waited goes out together, like the hub does
            let all: Vec<String> = q.drain(..).map(|x| x["text"].as_str().unwrap_or("").to_string()).collect();
            (!all.is_empty()).then(|| all.join("\n\n"))
        };
        if let Some(t) = next {
            self.reply(t);
        }
    }
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap_or(b'?'));
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn inside(base: &Path, rel: &str) -> Option<PathBuf> {
    Path::new(rel).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)).then(|| base.join(rel))
}

fn respond(s: &mut TcpStream, status: u16, headers: &str, body: &[u8]) {
    let _ = write!(s, "HTTP/1.1 {status} X\r\ncontent-length: {}\r\nconnection: close\r\n{headers}\r\n", body.len());
    let _ = s.write_all(body);
}

fn send_file(s: &mut TcpStream, p: Option<PathBuf>, range: Option<String>) {
    let Some((mut f, size)) = p.filter(|p| p.is_file()).and_then(|p| Some((std::fs::File::open(&p).ok()?, p.metadata().ok()?.len(), p))).map(|(f, n, p)| {
        let kind = match p.extension().and_then(|e| e.to_str()).unwrap_or("") {
            "html" => "text/html; charset=utf-8",
            "js" => "text/javascript",
            "wasm" => "application/wasm",
            "png" => "image/png",
            "svg" => "image/svg+xml",
            "mp4" => "video/mp4",
            "wav" => "audio/wav",
            "css" => "text/css",
            _ => "application/octet-stream",
        };
        ((f, kind), n)
    }) else {
        return respond(s, 404, "", b"");
    };
    let from = range.as_deref().and_then(|r| r.strip_prefix("bytes=")?.split('-').next()?.parse::<u64>().ok());
    let start = from.unwrap_or(0).min(size);
    let _ = f.0.seek(SeekFrom::Start(start));
    let extra = if from.is_some() { format!("content-range: bytes {start}-{}/{size}\r\n", size - 1) } else { String::new() };
    let _ = write!(s, "HTTP/1.1 {} X\r\ncontent-type: {}\r\ncontent-length: {}\r\naccept-ranges: bytes\r\ncross-origin-opener-policy: same-origin\r\nconnection: close\r\n{extra}\r\n", if from.is_some() { 206 } else { 200 }, f.1, size - start);
    let _ = std::io::copy(&mut f.0, s);
}

pub fn run() {
    let mut args = std::env::args().skip(2);
    let port = args.next().unwrap_or("4810".into());
    let dir = PathBuf::from(args.next().unwrap_or(".".into()));
    let hub = Arc::new(Hub { state: Mutex::new(sample(&dir)), clients: Mutex::new(vec![]), dir });
    println!("mock hub on http://localhost:{port}");
    for s in TcpListener::bind(format!("127.0.0.1:{port}")).expect("free port").incoming().flatten() {
        let hub = hub.clone();
        std::thread::spawn(move || handle(&hub, s));
    }
}

fn handle(hub: &Arc<Hub>, mut s: TcpStream) {
    let mut r = BufReader::new(s.try_clone().unwrap());
    let mut line = String::new();
    let _ = r.read_line(&mut line);
    let (method, target) = (line.split(' ').next().unwrap_or("").to_string(), line.split(' ').nth(1).unwrap_or("/").to_string());
    let (mut len, mut cookie, mut range) = (0u64, false, None);
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).unwrap_or(0) < 3 {
            break;
        }
        let (k, v) = h.trim().split_once(':').unwrap_or(("", ""));
        match k.to_ascii_lowercase().as_str() {
            "content-length" => len = v.trim().parse().unwrap_or(0),
            "cookie" => cookie = v.contains("hub_session=mock"),
            "range" => range = Some(v.trim().to_string()),
            _ => {}
        }
    }
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let arg = |k: &str| query.split('&').find_map(|p| p.strip_prefix(&format!("{k}="))).map(decode).unwrap_or_default();
    let ok = |s: &mut TcpStream, v: Value| respond(s, if v["error"].is_null() { 200 } else { 400 }, "content-type: application/json\r\n", v.to_string().as_bytes());
    const COOKIE: &str = "set-cookie: hub_session=mock; Path=/; HttpOnly\r\n";
    let files = hub.dir.join("files");

    if path == "/api/files/raw" && method == "PUT" {
        // slow on purpose, to see the progress
        let Some(p) = inside(&files, &arg("path")) else { return respond(&mut s, 400, "", b"{}") };
        let _ = std::fs::create_dir_all(p.parent().unwrap());
        let mut f = std::fs::File::create(&p).unwrap();
        let (mut left, mut buf) = (len, vec![0; 256 << 10]);
        while left > 0 {
            let n = buf.len().min(left as usize);
            match r.read(&mut buf[..n]) {
                Ok(n) if n > 0 => {
                    let _ = f.write_all(&buf[..n]);
                    left -= n as u64;
                    std::thread::sleep(Duration::from_millis(10));
                }
                _ => return,
            }
        }
        ok(&mut s, json!({"ok": true, "size": len}));
        return hub.send(json!({"type": "files"}));
    }
    let mut body = String::new();
    let _ = r.take(len).read_to_string(&mut body);
    let body: Value = serde_json::from_str(&body).unwrap_or(Value::Null);

    match path {
        "/api/health" => return ok(&mut s, json!({"ok": true})),
        "/api/login" if body["password"] == "wrong" => return respond(&mut s, 401, "", b"{\"error\":\"Wrong username or password.\"}"),
        "/api/login" => return respond(&mut s, 200, COOKIE, b"{\"ok\":true}"),
        "/api/enter" => return respond(&mut s, 302, &format!("{COOKIE}location: {}\r\n", arg("next")), b""),
        _ if !cookie => return respond(&mut s, 401, "", b"{\"error\":\"Sign in first\"}"),
        _ => {}
    }
    match path {
        "/api/logout" => ok(&mut s, json!({"ok": true})),
        "/api/ticket" => ok(&mut s, json!({"ticket": "t"})),
        "/api/state" => ok(&mut s, json!({"state": *hub.state.lock().unwrap(), "apps": apps(&hub.dir)})),
        "/api/events" => {
            let (tx, rx) = channel();
            hub.clients.lock().unwrap().push(tx);
            let _ = write!(s, "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nconnection: close\r\n\r\n: ping\n\n");
            loop {
                let msg = match rx.recv_timeout(Duration::from_secs(20)) {
                    Ok(ev) => format!("data: {ev}\n\n"),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => ": ping\n\n".into(),
                    Err(_) => return,
                };
                if s.write_all(msg.as_bytes()).is_err() {
                    return;
                }
            }
        }
        "/api/files/raw" => send_file(&mut s, inside(&files, &arg("path")), range),
        "/api/preview" => send_file(&mut s, inside(&files, "projects/garden-shop/poster.png"), range),
        "/api/files" if query.contains("search=") => {
            let q = arg("search").to_lowercase();
            let all = ["poster.png", "prices.csv", "report.docx", "flyer/front.svg", "notes.md"];
            let hit: Vec<Value> = all.iter().filter(|n| n.contains(&q)).map(|n| json!({"path": format!("projects/garden-shop/{n}"), "size": 2048, "mtime": 1})).collect();
            ok(&mut s, json!({"files": hit}))
        }
        "/api/files" if query.contains("find=") => {
            let exts = arg("find");
            let mut found = vec![];
            fn walk(base: &Path, d: &Path, exts: &str, out: &mut Vec<Value>) {
                for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        walk(base, &p, exts, out);
                    } else if p.extension().is_some_and(|x| exts.split(',').any(|e| x == e)) {
                        out.push(json!({"path": p.strip_prefix(base).unwrap(), "size": 1, "mtime": 1}));
                    }
                }
            }
            walk(&files, &files, &exts, &mut found);
            ok(&mut s, json!({"files": found}))
        }
        "/api/files" if method == "DELETE" => {
            let gone = inside(&files, &arg("path")).is_some_and(|p| if p.is_dir() { std::fs::remove_dir_all(p) } else { std::fs::remove_file(p) }.is_ok());
            ok(&mut s, if gone { json!({"ok": true}) } else { json!({"error": "It no longer exists"}) });
            hub.send(json!({"type": "files"}));
        }
        "/api/files" => {
            let Some(Ok(rd)) = inside(&files, &arg("path")).map(std::fs::read_dir) else { return ok(&mut s, json!({"error": "No such folder"})) };
            let mut list: Vec<Value> = rd
                .flatten()
                .map(|e| {
                    let m = e.metadata().unwrap();
                    let t = m.modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
                    json!({"name": e.file_name().to_string_lossy(), "dir": m.is_dir(), "size": m.len(), "mtime": t})
                })
                .collect();
            list.sort_by_key(|e| (e["dir"] != true, e["name"].as_str().unwrap().to_lowercase()));
            ok(&mut s, json!({"base": "/users/ann", "entries": list}))
        }
        "/api/users" if method == "GET" => {
            let t = now();
            let u = |n: &str, role: &str, last: Value, m: u32, b: u64, f: u32| json!({"username": n, "role": role, "createdAt": t - 90 * 86_400_000i64, "lastLogin": last, "messages": m, "storage": {"bytes": b, "files": f}});
            ok(&mut s, json!({"users": [u("ann", "admin", json!(t - 20_000), 214, 734_003_200, 96), u("ben", "user", json!(t - 7_200_000), 31, 5_242_880, 12), u("chloe", "admin", json!(t - 5 * 86_400_000), 1, 900, 1), u("dana", "user", Value::Null, 0, 0, 0)]}))
        }
        "/api/users" => ok(&mut s, json!({"ok": format!("Saved {}.", body["username"].as_str().unwrap_or(""))})),
        "/api/account/password" => ok(&mut s, if body["current"] == "wrong" { json!({"error": "The current password is wrong."}) } else { json!({"ok": "Password changed. Other sessions are signed out."}) }),
        "/api/action" => {
            let a = body["action"].as_str().unwrap_or("");
            let v = match a {
                "models" => json!({"models": [{"value": "opus", "label": "Opus", "hint": "latest"}, {"value": "sonnet", "label": "Sonnet", "hint": "latest"}, {"value": "haiku", "label": "Haiku", "hint": "latest"}]}),
                "commands" => json!({"commands": [
                    {"name": "compact", "description": "Free up context by summarizing the conversation so far", "hint": "<optional instructions>", "skill": false},
                    {"name": "context", "description": "Show current context usage", "hint": "", "skill": false},
                    {"name": "code-review", "description": "Review the current diff for bugs", "hint": "[low|medium|high]", "skill": false},
                    {"name": "blender-learning", "description": "Blender scripting lessons and helpers. Use for any scene, render or animation.", "hint": "", "skill": true},
                    {"name": "caveman", "description": "Terse answers: fluff gone, every fact kept.", "hint": "", "skill": true}]}),
                "history" => json!({"chats": [{"id": "h1", "title": "Logo in three colours", "at": now() - 86_400_000, "count": 12}, {"id": "h2", "title": "What does this project need before the spring opening? Make a list…", "at": now() - 3 * 86_400_000, "count": 4}]}),
                "send" => {
                    let s = hub.state.lock().unwrap();
                    json!({"ok": true, "agentId": "claude", "queued": s["agents"]["claude"]["busy"]})
                }
                "projectStatus" => json!({"status": {"initialized": true, "branch": "main", "upstream": "origin/main", "ahead": 2, "behind": 1, "clean": false, "files": [{"path": "poster.png", "status": "M"}, {"path": "prices.csv", "status": "M"}, {"path": "flyer/a-rather-long-file-name-for-the-flyer.docx", "status": "??"}]}}),
                "projectLog" => json!({"commits": [{"hash": "1e838e5", "author": "Ann", "date": "2026-12-16T10:12:00Z", "subject": "Poster: calmer background and a larger logo"}, {"hash": "12ee5fd", "author": "Claude Code", "date": "2026-12-15T09:00:00Z", "subject": "Price list"}]}),
                "projectDiff" => json!({"cached": "", "diff": "diff --git a/prices.csv b/prices.csv\nindex 3f1..9ab 100644\n--- a/prices.csv\n+++ b/prices.csv\n@@ -12,3 +12,3 @@ item,price,stock\n Lavender,4.50,120\n-Rosemary,3.90\n+Rosemary,3.90,64\n <b>not html</b>"}),
                "claudeLogin" => json!({"error": "Not in the sample server"}),
                "claudeAccountAdd" => json!({"id": "claude-2"}),
                "projectCreate" => json!({"error": "git clone failed: repository not found"}),
                _ => json!({"ok": true}),
            };
            ok(&mut s, v);
            match a {
                "send" if body["background"] == true => hub.change(|s| {
                    let mut a = s["agents"]["claude"].clone();
                    let t = body["text"].clone();
                    (a["id"], a["task"], a["busy"], a["queue"]) = (json!("claude~1"), t.clone(), json!(true), json!([]));
                    a["activity"] = json!({"messageId": "b2", "startedAt": now(), "phase": "thinking", "label": "Thinking…", "kind": null, "stepStartedAt": now()});
                    a["messages"] = json!([{"id": "b1", "role": "user", "text": t, "at": now()}, {"id": "b2", "role": "assistant", "text": "", "at": now(), "pending": true, "steps": []}]);
                    s["agents"]["claude~1"] = a;
                }),
                "send" if hub.state.lock().unwrap()["agents"]["claude"]["busy"] == true => hub.change(|s| {
                    let q = s["agents"]["claude"]["queue"].as_array_mut().unwrap();
                    q.push(json!({"id": format!("q{}", q.len()), "text": body["text"], "files": []}));
                }),
                "send" => hub.reply(body["text"].as_str().unwrap_or("").into()),
                "chatOptions" => hub.change(|s| {
                    for k in ["model", "effort", "mode"] {
                        if body[k].is_string() {
                            s["agents"]["claude"]["options"][k] = body[k].clone();
                        }
                    }
                }),
                "stop" => hub.change(|s| {
                    s["agents"][body["id"].as_str().unwrap()]["busy"] = json!(false);
                    s["agents"][body["id"].as_str().unwrap()]["activity"] = Value::Null;
                }),
                "reset" => hub.change(|s| s["agents"]["claude"]["messages"] = json!([])),
                "projectSetActive" => hub.change(|s| s["activeProjectId"] = body["id"].clone()),
                "teamMode" => hub.change(|s| s["teamMode"] = body["on"].clone()),
                "enable" => hub.change(|s| s["agents"][body["id"].as_str().unwrap()]["enabled"] = body["enabled"].clone()),
                "order" => hub.change(|s| s["order"] = body["order"].clone()),
                "claudeAccountAdd" => hub.change(|s| {
                    let mut a = s["agents"]["claude"].clone();
                    (a["id"], a["name"], a["connected"], a["enabled"], a["account"], a["messages"]) = (json!("claude-2"), json!("Claude Code · account 2"), json!(false), json!(false), json!(true), json!([]));
                    (a["connectInfo"], a["todos"], a["procs"], a["activity"]) = (json!("Not signed in yet"), json!([]), json!([]), Value::Null);
                    s["agents"]["claude-2"] = a;
                    s["order"].as_array_mut().unwrap().push(json!("claude-2"));
                }),
                "rename" => hub.change(|s| s["agents"][body["id"].as_str().unwrap()]["name"] = body["name"].clone()),
                "claudeAccountRemove" => hub.change(|s| {
                    let id = body["id"].as_str().unwrap().to_string();
                    s["agents"].as_object_mut().unwrap().remove(&id);
                    s["order"].as_array_mut().unwrap().retain(|o| o != &json!(id));
                }),
                "answer" => hub.change(|s| s["agents"]["claude"]["messages"].as_array_mut().unwrap().last_mut().unwrap()["answered"] = json!(true)),
                _ => {}
            }
        }
        p if p.starts_with("/artcraft-icon/") => send_file(&mut s, inside(&hub.dir.join("icons"), &format!("{}.png", &p[15..])), None),
        p if p.starts_with("/artcraft/") => {
            let rel = decode(&p[10..]);
            let rel = if rel.ends_with('/') { rel + "index.html" } else { rel };
            let mut f = inside(&hub.dir.join("web"), &rel);
            if !f.as_ref().is_some_and(|f| f.exists()) {
                // like the hub: PhotoCraft's snippets live only at the top
                f = rel.split_once("/app/snippets/").and_then(|(a, b)| inside(&hub.dir.join("web"), &format!("{a}/snippets/{b}")));
            }
            send_file(&mut s, f, range)
        }
        _ => respond(&mut s, 404, "", b"{\"error\":\"Not found\"}"),
    }
}
