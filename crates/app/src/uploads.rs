//! Uploads run in the background, a few at a time, while the user chats, browses or switches project.
use crate::client::client;
use crate::links::encode;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const CONCURRENCY: usize = 3;

struct Item {
    id: u64,
    name: String,
    path: String,
    project: String,
    file: PathBuf,
    size: u64,
    loaded: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    status: &'static str,
    error: String,
}

static ITEMS: Mutex<Vec<Item>> = Mutex::new(Vec::new());
static SEQ: AtomicU64 = AtomicU64::new(1);

/// Reports progress and stops when canceled.
struct Counting {
    file: std::fs::File,
    loaded: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
}
impl Read for Counting {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("canceled"));
        }
        let n = self.file.read(buf)?;
        self.loaded.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

/// A local file or folder as (file, path relative to what was picked).
fn expand(p: &Path) -> Vec<(PathBuf, String)> {
    fn walk(p: &Path, rel: String, out: &mut Vec<(PathBuf, String)>) {
        if p.is_dir() {
            let Ok(rd) = std::fs::read_dir(p) else { return };
            for e in rd.flatten() {
                // links could lead anywhere (or in circles)
                if !e.file_type().is_ok_and(|t| t.is_symlink()) {
                    walk(&e.path(), format!("{rel}/{}", e.file_name().to_string_lossy()), out);
                }
            }
        } else if p.is_file() {
            out.push((p.to_path_buf(), rel));
        }
    }
    let mut out = vec![];
    walk(p, p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), &mut out);
    out
}

pub fn add(files: Vec<PathBuf>, dir: &str, project: &str) {
    let mut items = ITEMS.lock().unwrap();
    for (file, rel) in files.iter().flat_map(|f| expand(f)) {
        items.push(Item {
            id: SEQ.fetch_add(1, Ordering::Relaxed),
            path: if dir.is_empty() { rel.clone() } else { format!("{dir}/{rel}") },
            name: rel,
            project: project.into(),
            size: file.metadata().map_or(0, |m| m.len()),
            file,
            loaded: Default::default(),
            cancel: Default::default(),
            status: "queued",
            error: String::new(),
        });
    }
    drop(items);
    pump();
}

fn pump() {
    let mut items = ITEMS.lock().unwrap();
    let mut active = items.iter().filter(|i| i.status == "uploading").count();
    for it in items.iter_mut().filter(|i| i.status == "queued") {
        if active >= CONCURRENCY {
            break;
        }
        active += 1;
        it.status = "uploading";
        it.loaded = Default::default();
        it.cancel = Default::default();
        let (id, file, size, loaded, cancel) = (it.id, it.file.clone(), it.size, it.loaded.clone(), it.cancel.clone());
        let url = put_path(&it.path, &it.project);
        std::thread::spawn(move || {
            let r = std::fs::File::open(&file)
                .map_err(|e| e.to_string())
                .and_then(|f| client().put(&url, Counting { file: f, loaded, cancel: cancel.clone() }, size));
            let (status, error) = match r {
                _ if cancel.load(Ordering::Relaxed) => ("canceled", String::new()),
                Ok((s, _)) if (200..300).contains(&s) => ("done", String::new()),
                Ok((_, v)) => ("error", v["error"].as_str().unwrap_or("failed").to_string()),
                Err(e) => ("error", e),
            };
            if let Some(i) = ITEMS.lock().unwrap().iter_mut().find(|i| i.id == id) {
                i.status = status;
                i.error = error;
            }
            pump();
            crate::bridge::uploads_changed(status == "done");
        });
    }
    drop(items);
    crate::bridge::uploads_changed(false);
}

pub fn put_path(path: &str, project: &str) -> String {
    format!("/api/files/raw?root=me&project={}&path={}", encode(project), encode(path))
}

pub fn act(op: &str, id: u64) {
    {
        let mut items = ITEMS.lock().unwrap();
        for i in items.iter_mut().filter(|i| op == "cancelAll" || i.id == id) {
            match (op, i.status) {
                ("cancel" | "cancelAll", "uploading") => i.cancel.store(true, Ordering::Relaxed),
                ("cancel" | "cancelAll", "queued") => i.status = "canceled",
                ("retry", "error" | "canceled") => i.status = "queued",
                _ => {}
            }
        }
        if op == "clear" {
            items.retain(|i| matches!(i.status, "queued" | "uploading"));
        }
    }
    pump();
}

/// What the upload panel shows.
pub fn snapshot() -> Value {
    let items = ITEMS.lock().unwrap();
    let loaded = |i: &Item| if i.status == "done" { i.size } else { i.loaded.load(Ordering::Relaxed).min(i.size) };
    let live: Vec<_> = items.iter().filter(|i| i.status != "canceled").collect();
    let count = |s: &str| live.iter().filter(|i| i.status == s).count();
    json!({
        "count": live.len(), "done": count("done"), "failed": count("error"),
        "pending": count("queued") + count("uploading"),
        "size": live.iter().map(|i| i.size).sum::<u64>(),
        "loaded": live.iter().map(|i| loaded(i)).sum::<u64>(),
        "items": items.iter().map(|i| json!({"id": i.id, "name": i.name, "path": i.path, "size": i.size, "loaded": loaded(i), "status": i.status, "error": i.error}).to_string()).collect::<Vec<_>>(),
    })
}

pub fn busy() -> bool {
    ITEMS.lock().unwrap().iter().any(|i| matches!(i.status, "queued" | "uploading"))
}
