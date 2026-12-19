//! Project files: path checks, listing, searching and change notifications.
use crate::config::{cfg, resolve};
use crate::js::*;
use crate::types::FileRef;
use indexmap::IndexMap;
use regex::Regex;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct Viewer {
    pub username: String,
    pub admin: bool,
    /// Folder of the selected project inside the user's folder (`projects/<slug>`), "" for the personal
    /// files from before projects, or None when no project is selected: then no files are reachable.
    pub scope: Option<String>,
}

/// Folder (in `me` and `scratchpad`) that holds every project; hidden from the personal files.
const PROJECTS: &str = "projects";
fn scoped(root: &str) -> bool {
    root == "me" || root == "scratchpad"
}

/// A user's private folder (created on first use).
pub fn user_dir(username: &str) -> PathBuf {
    let d = cfg().users.join(username);
    let _ = fs::create_dir_all(&d);
    d
}

/// Join that leaves no trailing slash for an empty part.
pub fn join(base: &Path, rel: &str) -> PathBuf {
    if rel.is_empty() { base.to_path_buf() } else { base.join(rel) }
}

/// An agent's temp folder for one user and project.
pub fn scratch_for(username: &str, agent: &str, scope: &str) -> PathBuf {
    let d = join(&cfg().scratchpad.join(username), scope).join(agent);
    let _ = fs::create_dir_all(&d);
    d
}

/// `me` (private), `shared` (everyone), `scratchpad` (own agent temp files), and for admins `users`.
pub fn root_dir(root: &str, who: &Viewer) -> Res<PathBuf> {
    if who.scope.is_none() {
        return Err("Select a project first".into());
    }
    match root {
        "me" => Ok(user_dir(&who.username)),
        "shared" => Ok(cfg().shared.clone()),
        "scratchpad" => {
            let d = cfg().scratchpad.join(&who.username);
            fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            Ok(d)
        }
        "users" if who.admin => Ok(cfg().users.clone()),
        "users" => Err("Only admins can browse other users’ files".into()),
        _ => Err("Unknown root".into()),
    }
}

/// The part of a root the selected project may use.
fn limit_dir(root: &str, who: &Viewer) -> Res<PathBuf> {
    let base = root_dir(root, who)?;
    match who.scope.as_deref() {
        Some(s) if scoped(root) && !s.is_empty() => {
            let d = base.join(s);
            if root == "scratchpad" {
                fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            }
            Ok(d)
        }
        _ => Ok(base),
    }
}

/// Resolve `rel` inside a root for this user, refusing anything that escapes it (symlinks included)
/// or that belongs to another project.
pub fn safe_path(root: &str, rel: &str, who: &Viewer) -> Res<PathBuf> {
    let outside = || "Path outside root".to_string();
    if rel.contains('\0') {
        return Err(outside());
    }
    let base = root_dir(root, who)?;
    let full = resolve(&base, format!("./{rel}"));
    if !full.starts_with(&base) {
        return Err(outside());
    }
    let mut probe = full.as_path();
    while !probe.exists() && probe != base {
        if probe.is_symlink() {
            return Err(outside()); // dangling: can't tell where it leads
        }
        probe = probe.parent().ok_or_else(outside)?;
    }
    let real = probe.canonicalize().map_err(|e| e.to_string())?;
    let canon = |p: &Path| p.canonicalize().map_err(|e| e.to_string());
    if !real.starts_with(canon(&base)?) {
        return Err(outside());
    }
    if scoped(root) {
        let limit = limit_dir(root, who)?;
        let others = base.join(PROJECTS);
        let ok = if who.scope.as_deref().is_some_and(|s| !s.is_empty()) {
            full.starts_with(&limit) && limit.exists() && real.starts_with(canon(&limit)?)
        } else {
            !full.starts_with(&others) && !(others.exists() && real.starts_with(canon(&others)?))
        };
        if !ok {
            return Err("That file is not in the selected project".into());
        }
    }
    Ok(full)
}

#[derive(Serialize)]
pub struct FileEntry {
    name: String,
    dir: bool,
    size: u64,
    mtime: f64,
}

pub fn mtime(m: &fs::Metadata) -> f64 {
    m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

pub fn list(root: &str, rel: &str, who: &Viewer) -> Res<Vec<FileEntry>> {
    let full = safe_path(root, rel, who)?;
    let hide = scoped(root) && who.scope.as_deref() == Some("") && full == root_dir(root, who)?;
    let mut out: Vec<FileEntry> = fs::read_dir(&full)
        .map_err(|e| format!("{e}: {}", full.display()))?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if hide && name == PROJECTS {
                return None;
            }
            let m = fs::metadata(e.path()).ok()?;
            Some(FileEntry { name, dir: m.is_dir(), size: m.len(), mtime: mtime(&m) })
        })
        .collect();
    out.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| locale_cmp(&a.name, &b.name)));
    Ok(out)
}

/// Delete a file, or a folder with everything in it. A link is removed itself, never what it leads to.
pub fn remove(root: &str, rel: &str, who: &Viewer) -> Res<()> {
    let base = root_dir(root, who)?;
    let full = resolve(&base, format!("./{rel}"));
    // checking the folder it sits in also refuses the project's own folder
    let parent = full.parent().and_then(|p| p.strip_prefix(&base).ok()).ok_or("Path outside root")?;
    let dir = safe_path(root, &parent.to_string_lossy(), who)?;
    let full = dir.join(full.file_name().ok_or("Path outside root")?);
    if scoped(root) && full == base.join(PROJECTS) {
        return Err("That file is not in the selected project".into());
    }
    let m = fs::symlink_metadata(&full).map_err(|_| "It no longer exists".to_string())?;
    if m.is_dir() { fs::remove_dir_all(&full) } else { fs::remove_file(&full) }.map_err(|e| format!("Could not delete it: {e}"))
}

/// Calls `changed` (debounced) whenever anything under the data folders changes.
pub fn watch_roots(changed: impl Fn() + Send + 'static) {
    use notify::{Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        let on = move |r: notify::Result<notify::Event>| {
            // reading a file must not count as a change
            if r.is_ok_and(|e| !matches!(e.kind, EventKind::Access(_))) {
                let _ = tx.send(());
            }
        };
        let mut w = match RecommendedWatcher::new(on, Config::default().with_follow_symlinks(false)) {
            Ok(w) => w,
            Err(e) => return eprintln!("file watch unavailable: {e}"),
        };
        for d in [&cfg().shared, &cfg().users, &cfg().scratchpad] {
            if let Err(e) = w.watch(d, RecursiveMode::Recursive) {
                eprintln!("file watch unavailable for {}: {e}", d.display());
            }
        }
        while rx.recv().is_ok() {
            while rx.recv_timeout(Duration::from_millis(400)).is_ok() {}
            changed();
        }
    });
}

fn walk(dir: &Path, max_depth: usize, limit: usize, skip: Option<&str>, visit: &mut dyn FnMut(&str, &fs::Metadata)) {
    fn go(dir: &Path, rel: &str, depth: usize, n: &mut usize, o: (usize, usize, Option<&str>), visit: &mut dyn FnMut(&str, &fs::Metadata)) {
        if depth > o.0 || *n >= o.1 {
            return;
        }
        let Ok(rd) = fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name.contains(".part-") {
                continue;
            }
            let r = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            if o.2 == Some(r.as_str()) {
                continue;
            }
            let Ok(m) = e.metadata() else { continue }; // does not follow symlinks
            if m.is_symlink() {
                continue;
            }
            if m.is_dir() {
                go(&e.path(), &r, depth + 1, n, o, visit);
            } else if *n < o.1 {
                *n += 1;
                visit(&r, &m);
            }
        }
    }
    go(dir, "", 0, &mut 0, (max_depth, limit, skip), visit)
}

#[derive(Serialize)]
pub struct Found {
    path: String,
    size: u64,
    mtime: f64,
}

/// Recursively find files under a root whose extension is in `exts` (newest first, capped).
pub fn find(root: &str, exts: &[String], who: &Viewer) -> Res<Vec<Found>> {
    let base = limit_dir(root, who)?;
    let scope = who.scope.as_deref().filter(|s| scoped(root) && !s.is_empty());
    // paths are always relative to the root, not to the project
    let prefix = scope.map(|s| format!("{s}/")).unwrap_or_default();
    let skip = (scoped(root) && scope.is_none()).then_some(PROJECTS);
    let mut out = vec![];
    walk(&base, 8, 5000, skip, &mut |r, m| {
        let ext = r.rsplit('.').next().unwrap_or("").to_lowercase();
        if exts.iter().any(|e| e.to_lowercase() == ext) {
            out.push(Found { path: format!("{prefix}{r}"), size: m.len(), mtime: mtime(m) });
        }
    });
    out.sort_by(|a, b| b.mtime.total_cmp(&a.mtime));
    out.truncate(500);
    Ok(out)
}

/// Files whose path contains `text`, best matches first. Dependency folders are left out.
pub fn search(root: &str, text: &str, who: &Viewer) -> Res<Vec<Found>> {
    const SKIP: &[&str] = &["node_modules", "__pycache__", "site-packages", "venv", "target", "dist-packages"];
    let base = limit_dir(root, who)?;
    let scope = who.scope.as_deref().filter(|s| scoped(root) && !s.is_empty());
    let prefix = scope.map(|s| format!("{s}/")).unwrap_or_default();
    let text = text.to_lowercase();
    let mut out: Vec<(u8, String, fs::Metadata)> = vec![];
    // nearest folders first, so the cap only cuts off what is deep down
    let mut dirs = std::collections::VecDeque::from([(base, String::new())]);
    let mut seen = 0;
    while let Some((dir, rel)) = dirs.pop_front() {
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(m) = e.metadata() else { continue };
            if name.starts_with('.') || name.contains(".part-") || m.is_symlink() {
                continue;
            }
            let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if m.is_dir() {
                let personal = scoped(root) && scope.is_none() && r == PROJECTS;
                if !personal && !SKIP.contains(&name.as_str()) {
                    dirs.push_back((e.path(), r));
                }
                continue;
            }
            seen += 1;
            let name = name.to_lowercase();
            let rank = if name.starts_with(&text) { 0 } else if name.contains(&text) { 1 } else if r.to_lowercase().contains(&text) { 2 } else { continue };
            out.push((rank, r, m));
        }
        if seen > 50_000 {
            break;
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| mtime(&b.2).total_cmp(&mtime(&a.2))));
    out.truncate(20);
    Ok(out.into_iter().map(|(_, r, m)| Found { path: format!("{prefix}{r}"), size: m.len(), mtime: mtime(&m) }).collect())
}

pub fn file_ref(rel: &str, m: &fs::Metadata) -> FileRef {
    FileRef {
        root: "me".into(),
        path: rel.into(),
        name: rel.rsplit('/').next().unwrap_or(rel).into(),
        size: m.len(),
        mtime: mtime(m),
    }
}

/// Files an agent turn produced: anything written since `since` in the project's folder, plus files the
/// reply mentions by path. Newest first, capped.
pub fn generated_files(username: &str, scope: &str, since: i64, text: &str) -> Vec<FileRef> {
    static RE: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"(/users/[a-z0-9_-]+)(/[^\s`'"()<>\]]+\.[A-Za-z0-9]{1,6})"#).unwrap());
    let mut out: IndexMap<String, FileRef> = IndexMap::new();
    let mine = user_dir(username);
    let dir = join(&mine, scope);
    let prefix = if scope.is_empty() { String::new() } else { format!("{scope}/") };
    walk(&dir, 8, 4000, scope.is_empty().then_some(PROJECTS), &mut |r, m| {
        if mtime(m) >= (since - 1000) as f64 {
            let rel = format!("{prefix}{r}");
            out.insert(rel.clone(), file_ref(&rel, m));
        }
    });
    // paths named in the reply (e.g. an existing file the agent edited outside the mtime window)
    for c in RE.captures_iter(text) {
        if c[1] != format!("/users/{username}") {
            continue; // never reveal another user's files
        }
        let rel = c[2][1..].trim_end_matches(['.', ',', ';', ':']);
        let full = resolve(&mine, rel);
        let projects = mine.join(PROJECTS);
        let ours = full.starts_with(&mine)
            && if scope.is_empty() { !full.starts_with(projects) } else { full.starts_with(&dir) };
        if !ours || out.contains_key(rel) {
            continue;
        }
        if let Some(m) = fs::metadata(&full).ok().filter(|m| m.is_file()) {
            out.insert(rel.into(), file_ref(rel, &m));
        }
    }
    let mut v: Vec<FileRef> = out.into_values().collect();
    v.sort_by(|a, b| b.mtime.total_cmp(&a.mtime));
    v.truncate(12);
    v
}

/// Total size of a user's private folder (bytes, files; capped walk).
pub fn folder_size(username: &str) -> (u64, u64) {
    let (mut bytes, mut files) = (0, 0);
    walk(&cfg().users.join(username), 12, 20_000, None, &mut |_, m| {
        bytes += m.len();
        files += 1;
    });
    (bytes, files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn safe_path_keeps_people_inside_their_project() {
        crate::config::test_env();
        let who = |scope: Option<&str>| Viewer { username: "sam".into(), admin: false, scope: scope.map(Into::into) };
        let home = user_dir("sam");
        fs::create_dir_all(home.join("projects/a/sub")).unwrap();
        fs::create_dir_all(home.join("projects/ab")).unwrap();
        fs::write(home.join("projects/ab/secret.txt"), "x").unwrap();
        fs::write(home.join("old.txt"), "x").unwrap();
        let a = home.join("projects/a");
        symlink("/etc", a.join("etc")).unwrap();
        symlink("../ab", a.join("sibling")).unwrap();
        symlink("/nowhere/at/all", a.join("dangling")).unwrap();
        symlink("sub", a.join("inner")).unwrap();

        let p = who(Some("projects/a"));
        assert_eq!(safe_path("me", "projects/a/new/x.txt", &p).unwrap(), a.join("new/x.txt"));
        assert!(safe_path("me", "projects/a/inner/x.txt", &p).is_ok());
        for bad in [
            "", "old.txt", "../bob/x", "../../../etc/passwd", "projects/a/../ab/secret.txt", "projects/ab/secret.txt",
            "projects/a/etc/passwd", "projects/a/sibling/secret.txt", "projects/a/dangling", "projects/a/dangling/x", "a\0b",
        ] {
            assert!(safe_path("me", bad, &p).is_err(), "{bad:?} must be refused");
        }
        let old = who(Some(""));
        assert!(safe_path("me", "old.txt", &old).is_ok());
        assert!(safe_path("me", "projects/a/x", &old).is_err());
        assert!(!list("me", "", &old).unwrap().iter().any(|e| e.name == "projects"));
        assert!(safe_path("me", "old.txt", &who(None)).is_err());
        assert!(safe_path("users", "", &old).is_err());

        for bad in ["", "projects", "projects/a", "projects/a/sub/..", "projects/ab/secret.txt", "projects/a/sibling/secret.txt", "projects/a/etc/hosts", "old.txt", "../bob", "projects/a/gone"] {
            assert!(remove("me", bad, &p).is_err(), "{bad:?} must be refused");
        }
        assert!(remove("me", "projects", &old).is_err());
        for link in ["sibling", "dangling", "inner"] {
            remove("me", &format!("projects/a/{link}"), &p).unwrap();
            assert!(!a.join(link).is_symlink());
        }
        assert!(home.join("projects/ab/secret.txt").exists() && a.join("sub").exists(), "what a link leads to stays");
        fs::write(a.join("sub/x.txt"), "x").unwrap();
        symlink("../../ab", a.join("sub/out")).unwrap();
        remove("me", "projects/a/sub", &p).unwrap();
        assert!(!a.join("sub").exists() && home.join("projects/ab/secret.txt").exists());

        let files = generated_files("sam", "projects/a", now_ms() + 60_000, "see /users/sam/projects/ab/secret.txt, /users/sam/old.txt");
        assert!(files.is_empty());
    }
}
