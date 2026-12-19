//! HTTP to the hub: session cookie, JSON requests, live events, file transfers. Everything here blocks and
//! runs on background threads.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

pub const DEFAULT_SERVER: &str = "http://localhost:4629";
const COOKIE: &str = "hub_session";

pub struct Client {
    http: ureq::Agent,
    server: RwLock<String>,
    cookie: RwLock<Option<String>>,
}

pub type Res = ureq::http::Response<ureq::Body>;

fn state_file() -> PathBuf {
    let dir = std::env::var_os("XDG_STATE_HOME")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"));
    dir.join("agent-hub/session.json")
}

pub fn client() -> &'static Client {
    static C: OnceLock<Client> = OnceLock::new();
    C.get_or_init(|| {
        let saved: Value = std::fs::read(state_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let saved_server = saved["server"].as_str().map(str::to_string);
        let server = std::env::var("AGENT_HUB_SERVER").ok().filter(|s| !s.is_empty()).map(|s| clean_server(&s)).or_else(|| saved_server.clone()).unwrap_or(DEFAULT_SERVER.into());
        // a session only ever goes to the hub it came from
        let cookie = saved["cookie"].as_str().filter(|_| saved_server.as_deref() == Some(&server)).map(str::to_string);
        let http = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_connect(Some(Duration::from_secs(10)))
            .user_agent("agent-hub-app")
            .build()
            .new_agent();
        Client { http, server: RwLock::new(server), cookie: RwLock::new(cookie) }
    })
}

pub fn clean_server(s: &str) -> String {
    let s = s.trim().trim_end_matches('/');
    if s.contains("://") || s.is_empty() {
        s.to_string()
    } else if s.starts_with("localhost") || s.starts_with("127.") {
        format!("http://{s}")
    } else {
        format!("https://{s}")
    }
}

impl Client {
    pub fn server(&self) -> String {
        self.server.read().unwrap().clone()
    }
    pub fn signed_in(&self) -> bool {
        self.cookie.read().unwrap().is_some()
    }
    pub fn set_server(&self, s: &str) {
        let s = clean_server(s);
        if s != self.server() {
            *self.server.write().unwrap() = s;
            *self.cookie.write().unwrap() = None;
        }
    }
    pub fn forget(&self) {
        *self.cookie.write().unwrap() = None;
        self.save();
    }
    fn save(&self) {
        let f = state_file();
        let _ = std::fs::create_dir_all(f.parent().unwrap());
        let tmp = f.with_extension("tmp");
        let _ = std::fs::remove_file(&tmp);
        let body = json!({"server": self.server(), "cookie": *self.cookie.read().unwrap()}).to_string();
        let ok = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp).and_then(|mut o| std::io::Write::write_all(&mut o, body.as_bytes()));
        if ok.is_ok() {
            let _ = std::fs::rename(&tmp, &f);
        }
    }

    fn headers<B>(&self, mut b: ureq::RequestBuilder<B>) -> ureq::RequestBuilder<B> {
        if let Some(c) = &*self.cookie.read().unwrap() {
            b = b.header("cookie", format!("{COOKIE}={c}"));
        }
        b.header("origin", self.server())
    }

    fn keep_cookie(&self, r: &Res) {
        for h in r.headers().get_all("set-cookie") {
            let Some(v) = h.to_str().ok().and_then(|s| s.strip_prefix("hub_session=")) else { continue };
            let v = v.split(';').next().unwrap_or("").to_string();
            *self.cookie.write().unwrap() = (!v.is_empty()).then_some(v);
            self.save();
        }
    }

    pub fn get(&self, path: &str, range: Option<&str>) -> Result<Res, ureq::Error> {
        let mut b = self.headers(self.http.get(format!("{}{path}", self.server())));
        if let Some(r) = range {
            b = b.header("range", r);
        }
        b.call()
    }

    /// Status and JSON body; network problems come back as status 0.
    pub fn json(&self, method: &str, path: &str, body: &str) -> (u16, Value) {
        let url = format!("{}{path}", self.server());
        let r = match method {
            "POST" => self.headers(self.http.post(url)).header("content-type", "application/json").send(body),
            "DELETE" => self.headers(self.http.delete(url)).call(),
            _ => self.headers(self.http.get(url)).call(),
        };
        match r {
            Ok(r) => {
                self.keep_cookie(&r);
                read_json(r)
            }
            Err(e) => (0, json!({"error": format!("The hub is unreachable: {e}")})),
        }
    }

    pub fn put(&self, path: &str, body: impl Read + Send + Sync + 'static, size: u64) -> Result<(u16, Value), String> {
        let r = self
            .headers(self.http.put(format!("{}{path}", self.server())))
            .header("content-type", "application/octet-stream")
            .header("content-length", size.to_string())
            .send(ureq::SendBody::from_owned_reader(body))
            .map_err(|e| e.to_string())?;
        Ok(read_json(r))
    }

    pub fn healthy(&self) -> bool {
        self.http.get(format!("{}/api/health", self.server())).config().timeout_global(Some(Duration::from_secs(3))).build().call().is_ok_and(|r| r.status() == 200)
    }

    /// Reads live events until the connection ends; `on` returns false to stop.
    pub fn events(&self, mut on: impl FnMut(Option<Value>) -> bool) -> u16 {
        let Ok(r) = self.get("/api/events", None) else { return 0 };
        let status = r.status().as_u16();
        if status != 200 {
            return status;
        }
        let mut lines = BufReader::new(r.into_body().into_reader());
        let mut line = String::new();
        let mut data = String::new();
        loop {
            line.clear();
            match lines.read_line(&mut line) {
                Ok(0) | Err(_) => return 200,
                Ok(_) => {}
            }
            let l = line.trim_end_matches(['\r', '\n']);
            let ev = if let Some(d) = l.strip_prefix("data:") {
                data.push_str(d.trim_start());
                continue;
            } else if l.is_empty() && !data.is_empty() {
                serde_json::from_str(&std::mem::take(&mut data)).ok()
            } else {
                None // a ping: still alive
            };
            if !on(ev) {
                return 200;
            }
        }
    }
}

fn read_json(r: Res) -> (u16, Value) {
    let status = r.status().as_u16();
    let mut text = String::new();
    let _ = r.into_body().into_reader().read_to_string(&mut text);
    let mut v: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
    if !(200..300).contains(&status) && v["error"].is_null() {
        let m = v["message"].as_str().map(str::to_string).unwrap_or(format!("Request failed ({status})"));
        v = json!({"error": m});
    }
    (status, v)
}
