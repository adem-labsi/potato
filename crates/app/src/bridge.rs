//! The one object QML talks to. Calls return at once; the work runs on a thread and the result comes back
//! as a signal.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, server)]
        #[qproperty(QString, media)]
        type Backend = super::BackendRust;

        /// JSON request to the hub; the answer comes through `reply`.
        #[qinvokable]
        fn request(self: Pin<&mut Backend>, method: &QString, path: &QString, body: &QString) -> i32;
        /// Find (or start) the hub, then sign in with the saved session.
        #[qinvokable]
        fn start(self: Pin<&mut Backend>);
        #[qinvokable]
        fn login(self: Pin<&mut Backend>, server: &QString, user: &QString, password: &QString) -> i32;
        #[qinvokable]
        fn logout(self: Pin<&mut Backend>);
        /// Upload one local file (chat attachment).
        #[qinvokable]
        fn attach(self: Pin<&mut Backend>, url: &QString, path: &QString, project: &QString) -> i32;
        /// Queue files and folders for background upload (newline-separated URLs).
        #[qinvokable]
        fn upload(self: &Backend, urls: &QString, dir: &QString, project: &QString);
        #[qinvokable]
        #[cxx_name = "uploadAct"]
        fn upload_act(self: &Backend, op: &QString, id: i32);
        /// Fetch a hub file to Downloads (`open` false) or to a temporary folder to open it.
        #[qinvokable]
        fn fetch(self: Pin<&mut Backend>, path: &QString, name: &QString, open: bool) -> i32;
        /// Copy a whole hub folder, with everything in it, to Downloads.
        #[qinvokable]
        #[cxx_name = "fetchFolder"]
        fn fetch_folder(self: Pin<&mut Backend>, root: &QString, path: &QString) -> i32;
        #[qinvokable]
        fn copy(self: &Backend, text: &QString);
        #[qinvokable]
        #[cxx_name = "copyMessage"]
        fn copy_message(self: &Backend, agent: &QString, id: &QString);
        #[qinvokable]
        #[cxx_name = "messageText"]
        fn message_text(self: &Backend, agent: &QString, id: &QString) -> QString;
        /// a step with a sub-agent's words and steps, as JSON (null when it is gone)
        #[qinvokable]
        #[cxx_name = "stepDetail"]
        fn step_detail(self: &Backend, agent: &QString, id: &QString) -> QString;
        #[qinvokable]
        #[cxx_name = "clipboardFiles"]
        fn clipboard_files(self: &Backend) -> QString;
        #[qinvokable]
        fn icons(self: &Backend) -> QString;
        #[qinvokable]
        fn password(self: &Backend) -> QString;
        #[qinvokable]
        fn glue(self: &Backend) -> QString;
        #[qinvokable]
        #[cxx_name = "testScript"]
        fn test_script(self: &Backend) -> QString;
        #[qinvokable]
        fn grab(self: &Backend, path: &QString) -> bool;
        /// Development builds: files dragged into the window and dropped at (x, y), as a file manager does.
        #[qinvokable]
        #[cxx_name = "dropFiles"]
        fn drop_files(self: &Backend, urls: &QString, x: i32, y: i32) -> bool;

        #[qsignal]
        fn reply(self: Pin<&mut Backend>, id: i32, status: i32, payload: QString);
        /// "starting", "login", "ready" or "error"
        #[qsignal]
        fn stage(self: Pin<&mut Backend>, name: QString, detail: QString);
        #[qsignal]
        fn view(self: Pin<&mut Backend>, payload: QString);
        #[qsignal]
        fn chat(self: Pin<&mut Backend>, agent: QString, ops: QString);
        #[qsignal]
        fn files(self: Pin<&mut Backend>);
        #[qsignal]
        fn live(self: Pin<&mut Backend>, on: bool);
        #[qsignal]
        fn uploads(self: Pin<&mut Backend>, payload: QString, landed: bool);
        #[qsignal]
        fn raise(self: Pin<&mut Backend>);
    }

    impl cxx_qt::Threading for Backend {}
    impl cxx_qt::Initialize for Backend {}
}

use crate::client::{client, DEFAULT_SERVER};
use crate::view::{Update, View};
use crate::{launch, links, proxy, uploads};
use cxx_qt::{CxxQtThread, Threading};
use cxx_qt_lib::QString;
use serde_json::{json, Value};
use std::ffi::{c_char, c_int, CStr, CString};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct BackendRust {
    server: QString,
    media: QString,
}

extern "C" {
    fn hub_set_clipboard(text: *const c_char);
    fn hub_clipboard_files(dir: *const c_char) -> *mut c_char;
    fn hub_grab_window(path: *const c_char) -> bool;
    fn hub_drop_files(urls: *const c_char, x: c_int, y: c_int) -> bool;
}

static UI: Mutex<Option<CxxQtThread<qobject::Backend>>> = Mutex::new(None);
static NEXT_ID: AtomicI32 = AtomicI32::new(1);
/// the live connection in use; older ones stop when they see a newer number
static STREAM: AtomicU64 = AtomicU64::new(0);
static LAST_SEEN: Mutex<Option<Instant>> = Mutex::new(None);
static VIEW: Mutex<Option<View>> = Mutex::new(None);

fn ui(f: impl FnOnce(Pin<&mut qobject::Backend>) + Send + 'static) {
    if let Some(t) = UI.lock().unwrap().as_ref() {
        let _ = t.queue(f);
    }
}
fn q(s: &str) -> QString {
    QString::from(s)
}

/// Called by the upload threads; bursts of progress are sent at most every 150 ms.
pub fn uploads_changed(landed: bool) {
    static TICKING: AtomicBool = AtomicBool::new(false);
    let send = |landed| {
        let s = uploads::snapshot().to_string();
        ui(move |o| o.uploads(q(&s), landed));
    };
    send(landed);
    if uploads::busy() && !TICKING.swap(true, Ordering::AcqRel) {
        std::thread::spawn(move || {
            while uploads::busy() {
                std::thread::sleep(Duration::from_millis(150));
                send(false);
            }
            TICKING.store(false, Ordering::Release);
        });
    }
}

fn publish(updates: Vec<Update>) {
    for u in updates {
        match u {
            Update::View(v) => {
                let s = v.to_string();
                ui(move |o| o.view(q(&s)));
            }
            Update::Chat(a, ops) => {
                let s = ops.to_string();
                ui(move |o| o.chat(q(&a), q(&s)));
            }
            Update::Files => ui(|o| o.files()),
        }
    }
}

fn apply(f: impl FnOnce(&mut View) -> Vec<Update>) {
    // publish under the lock: updates must reach the UI in the order they were made
    let mut v = VIEW.lock().unwrap();
    publish(f(v.get_or_insert_with(View::default)));
}

fn stage(name: &'static str, detail: String) {
    ui(move |o| o.stage(q(name), q(&detail)));
}

fn signed_out() {
    STREAM.fetch_add(1, Ordering::AcqRel);
    client().forget();
    *VIEW.lock().unwrap() = None;
    stage("login", String::new());
}

/// Loads the state and keeps the live connection up until sign-out.
fn connect() {
    let (status, v) = client().json("GET", "/api/state", "");
    if status == 401 {
        return signed_out();
    }
    if status != 200 {
        return stage("error", v["error"].as_str().unwrap_or("The hub could not be reached.").into());
    }
    let mut v = v;
    let apps = v["apps"].take().to_string();
    apply(|w| {
        w.clear();
        w.set_state(v["state"].take())
    });
    stage("ready", apps);
    let me = STREAM.fetch_add(1, Ordering::AcqRel) + 1;
    stream(me);
    // a connection that went quiet without closing is replaced
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(15));
        if STREAM.load(Ordering::Acquire) != me {
            return;
        }
        let quiet = LAST_SEEN.lock().unwrap().is_some_and(|t| t.elapsed() > Duration::from_secs(65));
        if quiet {
            ui(|o| o.live(false));
            connect();
            return;
        }
    });
}

fn stream(me: u64) {
    std::thread::spawn(move || {
        let current = || STREAM.load(Ordering::Acquire) == me;
        while current() {
            let mut up = false;
            let status = client().events(|ev| {
                if !current() {
                    return false;
                }
                *LAST_SEEN.lock().unwrap() = Some(Instant::now());
                if !up {
                    up = true;
                    ui(|o| o.live(true));
                }
                let Some(ev) = ev else { return true };
                if ev["type"] == "delta" {
                    apply(|w| w.hold(ev));
                    schedule_flush();
                } else {
                    apply(|w| {
                        let mut out = w.flush();
                        out.extend(w.event(ev));
                        out
                    });
                }
                true
            });
            if !current() {
                return;
            }
            ui(|o| o.live(false));
            if status == 401 {
                return signed_out();
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Shows streamed text at most every 45 ms.
fn schedule_flush() {
    static WAITING: AtomicBool = AtomicBool::new(false);
    if !WAITING.swap(true, Ordering::AcqRel) {
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(45));
            WAITING.store(false, Ordering::Release);
            apply(View::flush);
        });
    }
}

fn local_path(url: &str) -> Option<PathBuf> {
    url.strip_prefix("file://").map(|p| PathBuf::from(links::decode(p)))
}

fn temp_dir() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let d = base.join("agent-hub-app");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn downloads_dir() -> PathBuf {
    let out = std::process::Command::new("xdg-user-dir").arg("DOWNLOAD").output().ok();
    let p = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty());
    p.map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()))
}

fn fetch_to(path: &str, name: &str, open: bool) -> Result<PathBuf, String> {
    let res = client().get(path, None).map_err(|e| e.to_string())?;
    if res.status() != 200 {
        return Err(format!("Could not read {name} ({})", res.status().as_u16()));
    }
    let name = name.replace('/', "_");
    let mut dest = if open { temp_dir().join(proxy::random_hex(4)) } else { downloads_dir() };
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    dest.push(&name);
    let (stem, ext) = name.rsplit_once('.').map_or((name.as_str(), String::new()), |(s, e)| (s, format!(".{e}")));
    let mut file = None;
    for n in 1..1000 {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&dest) {
            Ok(f) => {
                file = Some(f);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => dest.set_file_name(format!("{stem} ({n}){ext}")),
            Err(e) => return Err(e.to_string()),
        }
    }
    let mut file = file.ok_or("Too many files with that name")?;
    if let Err(e) = std::io::copy(&mut res.into_body().into_reader(), &mut file) {
        let _ = std::fs::remove_file(&dest);
        return Err(e.to_string());
    }
    Ok(dest)
}

/// Stream one hub file into a local file, complete or not at all.
fn fetch_into(path: &str, dest: &Path) -> Result<(), String> {
    let res = client().get(path, None).map_err(|e| e.to_string())?;
    if res.status() != 200 {
        return Err(format!("status {}", res.status().as_u16()));
    }
    let size = res.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    let copy = || -> std::io::Result<u64> {
        let mut file = std::fs::File::create(dest)?;
        let n = std::io::copy(&mut res.into_body().into_reader(), &mut file)?;
        file.sync_all().map(|_| n)
    };
    match copy() {
        Ok(n) if size.is_none_or(|s| s == n) => Ok(()),
        r => {
            let _ = std::fs::remove_file(dest);
            Err(r.map_or_else(|e| e.to_string(), |n| format!("only {n} bytes arrived")))
        }
    }
}

/// What a folder download saved, and what it could not (paths inside the folder).
#[derive(Default)]
struct Copied {
    files: u64,
    missed: Vec<String>,
}

/// Copy the hub folder `rel` into the (new) local folder `dest`, folder by folder. Nothing is left out
/// quietly: whatever can't be copied after a few tries is named in `done.missed`.
fn fetch_tree(root: &str, rel: &str, dest: &Path, shown: &str, depth: usize, done: &mut Copied) -> Result<(), String> {
    let list = || {
        let mut last = String::new();
        for wait in [0, 300, 1500] {
            std::thread::sleep(Duration::from_millis(wait));
            let (status, v) = client().json("GET", &format!("/api/files?root={root}&path={}", links::encode(rel)), "");
            match v["entries"].as_array() {
                Some(e) if status == 200 => return Ok(e.clone()),
                _ => last = v["error"].as_str().map_or_else(|| format!("Could not read {rel} ({status})"), Into::into),
            }
        }
        Err(last)
    };
    for e in list()? {
        let name = e["name"].as_str().unwrap_or_default();
        let inner = if shown.is_empty() { name.to_string() } else { format!("{shown}/{name}") };
        // a name is never trusted to lead out of the folder
        if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
            done.missed.push(inner);
            continue;
        }
        let (sub, to) = (format!("{rel}/{name}"), dest.join(name));
        if e["dir"].as_bool() == Some(true) {
            // links can loop: stop far below any real folder
            if depth >= 40 || std::fs::create_dir(&to).is_err() || fetch_tree(root, &sub, &to, &inner, depth + 1, done).is_err() {
                done.missed.push(format!("{inner}/"));
            }
            continue;
        }
        let url = format!("/api/files/raw?root={root}&path={}&download", links::encode(&sub));
        if [0, 300, 1500].iter().any(|&wait| {
            std::thread::sleep(Duration::from_millis(wait));
            fetch_into(&url, &to).is_ok()
        }) {
            done.files += 1;
        } else {
            done.missed.push(inner);
        }
    }
    Ok(())
}

/// A whole hub folder as a new folder in Downloads (`name`, or `name (2)` when that exists).
fn fetch_folder_to(root: &str, rel: &str) -> Result<(PathBuf, Copied), String> {
    let rel = rel.trim_matches('/');
    let name = rel.rsplit('/').next().filter(|n| !n.is_empty() && *n != "." && *n != "..").unwrap_or("files").to_string();
    let base = downloads_dir();
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    let mut dest = base.join(&name);
    let mut made = false;
    for n in 2..1000 {
        match std::fs::create_dir(&dest) {
            Ok(()) => {
                made = true;
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => dest = base.join(format!("{name} ({n})")),
            Err(e) => return Err(e.to_string()),
        }
    }
    if !made {
        return Err("Too many folders with that name".into());
    }
    let mut done = Copied::default();
    if let Err(e) = fetch_tree(root, rel, &dest, "", 0, &mut done) {
        let _ = std::fs::remove_dir(&dest); // still empty: the first listing failed
        return Err(e);
    }
    Ok((dest, done))
}

impl cxx_qt::Initialize for qobject::Backend {
    fn initialize(mut self: Pin<&mut Self>) {
        *UI.lock().unwrap() = Some(self.qt_thread());
        self.as_mut().set_server(q(&client().server()));
        self.as_mut().set_media(q(&proxy::start()));
        launch::listen(|token| {
            ui(move |o| {
                if !token.is_empty() {
                    // Qt hands this to the compositor with the next activation request
                    std::env::set_var("XDG_ACTIVATION_TOKEN", token);
                }
                o.raise();
            })
        });
    }
}

impl qobject::Backend {
    fn spawn(work: impl FnOnce() -> (u16, Value) + Send + 'static) -> i32 {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        std::thread::spawn(move || {
            let (status, v) = work();
            let s = v.to_string();
            ui(move |o| o.reply(id, status as i32, q(&s)));
        });
        id
    }

    pub fn request(self: Pin<&mut Self>, method: &QString, path: &QString, body: &QString) -> i32 {
        let (method, path, body) = (method.to_string(), path.to_string(), body.to_string());
        Self::spawn(move || {
            let (status, mut v) = client().json(&method, &path, &body);
            if status == 401 {
                signed_out();
            }
            // an action may return the new state, so the page moves on without waiting for the live update
            if v["state"].is_object() {
                let s = v["state"].take();
                apply(|w| w.set_state(s));
            }
            (status, v)
        })
    }

    pub fn start(self: Pin<&mut Self>) {
        std::thread::spawn(|| {
            stage("starting", String::new());
            match launch::ensure_hub() {
                Err(e) => stage("error", e),
                Ok(()) if client().signed_in() => connect(),
                Ok(()) => stage("login", String::new()),
            }
        });
    }

    pub fn login(mut self: Pin<&mut Self>, server: &QString, user: &QString, password: &QString) -> i32 {
        let server = server.to_string();
        client().set_server(if server.trim().is_empty() { DEFAULT_SERVER } else { &server });
        self.as_mut().set_server(q(&client().server()));
        let body = json!({"username": user.to_string(), "password": password.to_string()}).to_string();
        Self::spawn(move || {
            let (status, v) = client().json("POST", "/api/login", &body);
            if status == 200 {
                connect();
            }
            (status, v)
        })
    }

    pub fn logout(self: Pin<&mut Self>) {
        std::thread::spawn(|| {
            client().json("POST", "/api/logout", "{}");
            signed_out();
        });
    }

    pub fn attach(self: Pin<&mut Self>, url: &QString, path: &QString, project: &QString) -> i32 {
        let (url, path, project) = (url.to_string(), path.to_string(), project.to_string());
        Self::spawn(move || {
            let run = || -> Result<(u16, Value), String> {
                let f = std::fs::File::open(local_path(&url).ok_or("Not a file on this computer")?).map_err(|e| e.to_string())?;
                let m = f.metadata().map_err(|e| e.to_string())?;
                if !m.is_file() {
                    return Err("Only files can be attached; upload folders under Files.".into());
                }
                if m.len() > 2 << 30 {
                    return Err("The file is larger than 2 GB.".into());
                }
                client().put(&uploads::put_path(&path, &project), f, m.len())
            };
            run().unwrap_or_else(|e| (0, json!({"error": e})))
        })
    }

    pub fn upload(&self, urls: &QString, dir: &QString, project: &QString) {
        let files: Vec<_> = urls.to_string().lines().filter_map(local_path).collect();
        let (dir, project) = (dir.to_string(), project.to_string());
        std::thread::spawn(move || uploads::add(files, &dir, &project));
    }

    pub fn upload_act(&self, op: &QString, id: i32) {
        uploads::act(&op.to_string(), id as u64);
    }

    pub fn fetch(self: Pin<&mut Self>, path: &QString, name: &QString, open: bool) -> i32 {
        let (path, name) = (path.to_string(), name.to_string());
        Self::spawn(move || match fetch_to(&path, &name, open) {
            Ok(p) => {
                let url = format!("file://{}", p.to_string_lossy().split('/').map(links::encode).collect::<Vec<_>>().join("/"));
                (200, json!({"path": p, "url": url}))
            }
            Err(e) => (0, json!({"error": e})),
        })
    }

    pub fn fetch_folder(self: Pin<&mut Self>, root: &QString, path: &QString) -> i32 {
        let (root, path) = (root.to_string(), path.to_string());
        Self::spawn(move || match fetch_folder_to(&root, &path) {
            Ok((p, done)) => (200, json!({"path": p, "files": done.files, "missed": done.missed})),
            Err(e) => (0, json!({"error": e})),
        })
    }

    pub fn copy(&self, text: &QString) {
        if let Ok(c) = CString::new(text.to_string()) {
            unsafe { hub_set_clipboard(c.as_ptr()) };
        }
    }

    pub fn copy_message(&self, agent: &QString, id: &QString) {
        self.copy(&self.message_text(agent, id));
    }
    pub fn message_text(&self, agent: &QString, id: &QString) -> QString {
        let t = VIEW.lock().unwrap().as_ref().map(|v| v.text(&agent.to_string(), &id.to_string()));
        q(&t.unwrap_or_default())
    }

    pub fn step_detail(&self, agent: &QString, id: &QString) -> QString {
        let v = VIEW.lock().unwrap().as_ref().map(|v| v.step(&agent.to_string(), &id.to_string()));
        q(&v.unwrap_or_default().to_string())
    }

    pub fn clipboard_files(&self) -> QString {
        let dir = temp_dir().join(proxy::random_hex(4));
        let _ = std::fs::create_dir_all(&dir);
        let c = CString::new(dir.to_string_lossy().as_bytes()).unwrap_or_default();
        // SAFETY: the function returns a malloc'ed C string that we own
        let s = unsafe {
            let p = hub_clipboard_files(c.as_ptr());
            let s = CStr::from_ptr(p).to_string_lossy().to_string();
            libc::free(p.cast());
            s
        };
        let _ = std::fs::remove_dir(&dir); // stays when it holds a pasted picture
        q(&s)
    }

    pub fn icons(&self) -> QString {
        q(&crate::icons::glyphs().to_string())
    }

    /// 12 readable characters: no 0/O/1/l/I.
    pub fn password(&self) -> QString {
        const ABC: &[u8] = b"abcdefghjkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        let n = proxy::random_hex(96);
        let pw: String = (0..12).map(|i| ABC[u64::from_str_radix(&n[i * 16..i * 16 + 16], 16).unwrap() as usize % ABC.len()] as char).collect();
        q(&pw)
    }

    pub fn glue(&self) -> QString {
        q(include_str!("../qml/artcraft-glue.js"))
    }

    pub fn test_script(&self) -> QString {
        // development builds can load a QML file that walks through the screens (tests/screens.qml)
        let t = if cfg!(debug_assertions) { std::env::var("AGENT_HUB_TEST").unwrap_or_default() } else { String::new() };
        q(&t)
    }

    pub fn drop_files(&self, urls: &QString, x: i32, y: i32) -> bool {
        cfg!(debug_assertions) && CString::new(urls.to_string()).is_ok_and(|c| unsafe { hub_drop_files(c.as_ptr(), x, y) })
    }

    pub fn grab(&self, path: &QString) -> bool {
        cfg!(debug_assertions) && CString::new(path.to_string()).is_ok_and(|c| unsafe { hub_grab_window(c.as_ptr()) })
    }
}
