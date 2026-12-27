//! Project sandboxes: git repositories under each user's folder, and which one the user has selected.
use crate::config::cfg;
use crate::files::{self, user_dir, Viewer};
use crate::js::*;
use crate::proc::{self, args, ProcOut, Spec};
use crate::skills;
use crate::types::Project;
use crate::users::PublicUser;
use indexmap::IndexMap;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;

#[derive(Serialize, Deserialize, Default, Clone)]
struct UserProjects {
    #[serde(default)]
    projects: Vec<Project>,
    #[serde(default)]
    active: Option<String>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}
type Store = IndexMap<String, UserProjects>;

fn store_file() -> PathBuf {
    cfg().data.join("projects.json")
}
static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| {
    let f = store_file();
    let Ok(s) = fs::read_to_string(&f) else { return Default::default() };
    Mutex::new(parse_json(&s).unwrap_or_else(|| {
        let bad = f.with_extension("json.bad");
        eprintln!("projects.json is unreadable; kept as {}", bad.display());
        let _ = fs::copy(&f, bad);
        Store::new()
    }))
});
fn save(s: &Store) -> Res<()> {
    write_atomic(&store_file(), &pretty(s), 0o644).map_err(|e| format!("Could not save projects: {e}"))
}

pub const PERSONAL_ID: &str = "personal";
/// The user's own folder and the chats from before projects, kept as an entry they can select.
fn personal() -> Project {
    Project {
        id: PERSONAL_ID.into(),
        name: "Personal (earlier work)".into(),
        description: "Your chats and files from before projects.".into(),
        personal: true,
        ..Default::default()
    }
}

/// Who has chats outside projects; kept up to date by the hub, which owns the chats.
static PERSONAL_CHATS: LazyLock<Mutex<HashMap<String, bool>>> = LazyLock::new(Default::default);
pub fn set_personal_chats(user: &str, has: bool) {
    lock(&PERSONAL_CHATS).insert(user.into(), has);
}
fn personal_chats(user: &str) -> bool {
    if let Some(x) = lock(&PERSONAL_CHATS).get(user) {
        return *x;
    }
    let file = cfg().data.join("chats").join(format!("{user}.json"));
    let has = fs::read_to_string(file)
        .ok()
        .and_then(|s| parse_json::<Map<String, Value>>(&s))
        .is_some_and(|m| m.iter().any(|(k, c)| !k.contains('/') && c["messages"].as_array().is_some_and(|a| !a.is_empty())));
    *lock(&PERSONAL_CHATS).entry(user.into()).or_insert(has)
}

/// Only people who already have chats or files outside projects get the personal entry.
fn has_personal(user: &str) -> bool {
    fs::read_dir(cfg().users.join(user)).into_iter().flatten().flatten().any(|e| {
        let n = e.file_name();
        let n = n.to_string_lossy();
        !n.starts_with('.') && n != "projects"
    }) || personal_chats(user)
}

pub fn list(user: &str) -> Vec<Project> {
    let mut own = lock(&STORE).get(user).map(|u| u.projects.clone()).unwrap_or_default();
    own.sort_by_key(|p| std::cmp::Reverse(p.updated_at));
    if has_personal(user) {
        own.push(personal());
    }
    own
}

pub fn get(user: &str, id: &str) -> Res<Project> {
    list(user).into_iter().find(|p| p.id == id).ok_or_else(|| "Project not found".into())
}

pub fn active(user: &str) -> Option<Project> {
    let p = {
        let s = lock(&STORE);
        let u = s.get(user)?;
        let id = u.active.as_deref().filter(|a| !a.is_empty())?;
        (id != PERSONAL_ID).then(|| u.projects.iter().find(|p| p.id == id).cloned())
    };
    match p {
        None => has_personal(user).then(personal),
        Some(p) => p.filter(|p| dir(user, p).exists()),
    }
}
pub fn active_id(user: &str) -> Option<String> {
    active(user).map(|p| p.id)
}

/// The project's folder relative to the user's folder ("" for the personal entry).
pub fn scope(p: &Project) -> String {
    if p.personal { String::new() } else { format!("projects/{}", p.slug) }
}
pub fn dir(user: &str, p: &Project) -> PathBuf {
    files::join(&user_dir(user), &scope(p))
}

/// What a signed-in user may reach right now: the selected project's files (or those of `id`, if it's theirs).
pub fn viewer(u: &PublicUser, id: Option<&str>) -> Res<Viewer> {
    let p = match id.filter(|i| !i.is_empty()) {
        Some(i) => Some(get(&u.username, i)?),
        None => active(&u.username),
    };
    Ok(Viewer { username: u.username.clone(), admin: u.admin(), scope: p.as_ref().map(scope) })
}

pub fn set_active(user: &str, id: Option<&str>) -> Res<()> {
    let id = id.filter(|i| !i.is_empty());
    if let Some(i) = id {
        get(user, i)?;
    }
    let mut s = lock(&STORE);
    s.entry(user.into()).or_default().active = id.map(Into::into);
    save(&s)
}

/// Folder of a project with a git repository.
fn repo_dir(user: &str, id: &str) -> Res<PathBuf> {
    let p = get(user, id)?;
    if p.personal {
        return Err("Your personal files have no git repository".into());
    }
    Ok(dir(user, &p))
}

/// Pick a clean folder name from a project name.
fn slug_base(name: &str) -> String {
    static BAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-z0-9]+").unwrap());
    let n: String = name.to_lowercase().nfkd().collect();
    let s = BAD.replace_all(&n, "-");
    let s: String = s.trim_matches('-').chars().take(40).collect();
    if s.is_empty() { format!("project-{}", hex(&random::<3>())) } else { s }
}

/// Run git in a project folder; never prompts.
async fn git_t(cwd: &Path, a: &[String], secs: u64) -> ProcOut {
    let env = [("GIT_TERMINAL_PROMPT", "0"), ("GIT_ASKPASS", "true"), ("LC_ALL", "C")];
    let env = env.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    let timeout = Duration::from_secs(secs);
    proc::run(Spec { cmd: "git", args: a, cwd, env: &env, timeout, cancel: None, on_line: None, on_err: None, max: 2_000_000, stdin: None, pid: None }).await
}
async fn git(cwd: &Path, a: &[&str]) -> ProcOut {
    git_t(cwd, &args(a), 120).await
}
fn ok(r: &ProcOut) -> bool {
    r.code == Some(0)
}
/// stderr, else stdout, else `fallback`
fn why(r: &ProcOut, fallback: &str) -> String {
    let s = if r.stderr.is_empty() { &r.stdout } else { &r.stderr };
    if s.trim().is_empty() { fallback.into() } else { s.trim().into() }
}

/// Never committed: the hub's own files, and the project folders that can be made again (`work/`) or only hold
/// copies (`backups/`) - project-workflow, "Folders".
const EXCLUDES: &[&str] = &[
    ".agent-hub/", ".agents/skills/", ".agents/mcp.json", ".claude/skills/", ".opencode/skills/", ".codex/skills/", "/work/", "/backups/",
];
/// The folders every project has (project-workflow, "Folders"): sources the user edits with their media,
/// deliverables, code and what can be made again.
const FOLDERS: &[&str] = &["sources/media", "out", "scripts", "work"];

fn add_excludes(dir: &Path) -> std::io::Result<()> {
    if !dir.join(".git").exists() {
        return Ok(());
    }
    let info = dir.join(".git/info");
    fs::create_dir_all(&info)?;
    let file = info.join("exclude");
    let mut have = fs::read_to_string(&file).unwrap_or_default();
    let missing: Vec<&str> = EXCLUDES.iter().copied().filter(|e| !have.lines().any(|l| l.trim() == *e)).collect();
    if missing.is_empty() {
        return Ok(());
    }
    if !have.is_empty() && !have.ends_with('\n') {
        have.push('\n');
    }
    fs::write(file, format!("{have}{}\n", missing.join("\n")))
}

async fn ensure_identity(user: &str, dir: &Path) {
    if dir.join(".git").exists() {
        git(dir, &["config", "user.name", user]).await;
        git(dir, &["config", "user.email", &format!("{user}@agent-hub.local")]).await;
    }
}

/// Give a project sandbox the hub connection every sandbox has: shared skills linked in,
/// `.agent-hub/connection.json` and git excludes for the generated files.
pub fn prepare_sandbox(dir: &Path, project: Option<&Project>) {
    let go = || -> std::io::Result<()> {
        fs::create_dir_all(dir)?;
        skills::link_into(dir);
        let hub = dir.join(".agent-hub");
        fs::create_dir_all(&hub)?;
        let mut body = pretty(&json!({
            "hub": cfg().public_url(),
            "agentCli": "agent-hub",
            "project": project.map(|p| json!({ "id": p.id, "name": p.name })),
            "relay": "agent-hub list | agent-hub send [--no-wait] <agent-id> \"<message>\" | agent-hub wait <job-id>",
            "env": ["AGENT_HUB_URL", "AGENT_HUB_TOKEN", "AGENT_HUB_SELF", "AGENT_HUB_USER", "AGENT_HUB_PROJECT", "AGENT_HUB_PROJECT_DIR"],
            "note": "The CLI and token are injected into every agent run in this sandbox; shared MCP servers and skills are available here too.",
            "updatedAt": now_ms(),
        }));
        body.push(b'\n');
        fs::write(hub.join("connection.json"), body)?;
        let _ = add_excludes(dir);
        Ok(())
    };
    if let Err(e) = go() {
        eprintln!("sandbox prepare failed: {}: {e}", dir.display());
    }
}

pub async fn create(user: &str, name: &str, description: &str, repo_url: &str, branch: &str) -> Res<Project> {
    let name = head16(name.trim(), 100).to_string();
    let (description, repo_url, branch) = (description.trim(), repo_url.trim(), branch.trim());
    if name.is_empty() {
        return Err("Project name is required".into());
    }
    if repo_url.starts_with('-') {
        return Err("Invalid repository URL".into());
    }
    let parent = user_dir(user).join("projects");
    fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    // creating the folder reserves the name
    let base = slug_base(&name);
    let used: Vec<String> = lock(&STORE).get(user).map(|u| u.projects.iter().map(|p| p.slug.clone()).collect()).unwrap_or_default();
    let mut slug = base.clone();
    let mut n = 2;
    while used.contains(&slug) || fs::create_dir(parent.join(&slug)).is_err() {
        slug = format!("{base}-{n}");
        n += 1;
        if n > 10_000 {
            return Err("Could not create the project folder".into());
        }
    }
    let dir = parent.join(&slug);
    if let Err(e) = fill(user, &dir, &parent, &name, description, repo_url, branch).await {
        let _ = tokio::fs::remove_dir_all(&dir).await;
        return Err(e);
    }
    // record the branch actually checked out
    let head = git(&dir, &["symbolic-ref", "--short", "HEAD"]).await;
    let on = head.stdout.trim();
    let branch = if ok(&head) && !on.is_empty() { on } else { branch };
    let now = now_ms();
    let project = Project {
        id: hex(&random::<8>()),
        name,
        slug,
        description: head16(description, 2000).into(),
        repo_url: repo_url.into(),
        branch: (!branch.is_empty()).then(|| branch.into()),
        created_at: now,
        updated_at: now,
        ..Default::default()
    };
    {
        let mut s = lock(&STORE);
        s.entry(user.into()).or_default().projects.push(project.clone());
        save(&s)?;
    }
    prepare_sandbox(&dir, Some(&project));
    Ok(project)
}

async fn fill(user: &str, dir: &Path, parent: &Path, name: &str, description: &str, repo_url: &str, branch: &str) -> Res<()> {
    if !repo_url.is_empty() {
        let mut a = args(&["clone"]);
        if !branch.is_empty() {
            a.extend(args(&["--branch", branch]));
        }
        a.extend(["--".into(), repo_url.into(), dir.to_string_lossy().into_owned()]);
        let r = git_t(parent, &a, 600).await;
        if !ok(&r) {
            return Err(format!("git clone failed: {}", head16(&why(&r, &format!("exit {}", r.code.unwrap_or(-1))), 1500)));
        }
        ensure_identity(user, dir).await;
        return Ok(());
    }
    let init = git(dir, &["init"]).await;
    if !ok(&init) {
        return Err(format!("git init failed: {}", why(&init, "")));
    }
    git(dir, &["symbolic-ref", "HEAD", "refs/heads/main"]).await;
    ensure_identity(user, dir).await;
    fs::write(dir.join("README.md"), format!("# {name}\n\n{description}\n")).map_err(|e| e.to_string())?;
    let mut add = vec!["add", "README.md"];
    add.extend(seed_notes(dir, name, description));
    git(dir, &add).await;
    git(dir, &["commit", "-m", "Initial commit"]).await;
    Ok(())
}

/// A new project starts with the notes every agent reads first: AGENTS.md from the project-workflow skill's
/// template (rules, state, lessons) and a CLAUDE.md that includes it. Returns the files written.
fn seed_notes(dir: &Path, name: &str, description: &str) -> Vec<&'static str> {
    let Ok(t) = fs::read_to_string(cfg().skills.join("project-workflow/templates/AGENTS.md")) else { return vec![] };
    let description = if description.is_empty() { "What the project is, for whom, the deliverables and the deadline: fill this in from the brief." } else { description };
    let agents = t.replace("{{name}}", name).replace("{{description}}", description);
    if fs::write(dir.join("AGENTS.md"), agents).is_err() || fs::write(dir.join("CLAUDE.md"), "@AGENTS.md\n").is_err() {
        return vec![];
    }
    for f in FOLDERS {
        let _ = fs::create_dir_all(dir.join(f));
    }
    vec!["AGENTS.md", "CLAUDE.md"]
}

fn edit(user: &str, id: &str, f: impl FnOnce(&mut Project)) -> Res<Project> {
    let mut s = lock(&STORE);
    let p = s.get_mut(user).and_then(|u| u.projects.iter_mut().find(|p| p.id == id)).ok_or("Project not found")?;
    f(p);
    p.updated_at = now_ms();
    let p = p.clone();
    save(&s)?;
    Ok(p)
}

pub fn update(user: &str, id: &str, name: Option<String>, description: Option<String>) -> Res<Project> {
    let name = name.map(|n| head16(n.trim(), 100).to_string());
    if name.as_deref() == Some("") {
        return Err("Project name is required".into());
    }
    edit(user, id, |p| {
        if let Some(n) = name {
            p.name = n;
        }
        if let Some(d) = description {
            p.description = head16(d.trim(), 2000).into();
        }
    })
}

pub async fn delete(user: &str, id: &str) -> Res<()> {
    let p = get(user, id)?;
    if p.personal || p.slug.is_empty() {
        return Err("Project not found".into());
    }
    let d = dir(user, &p);
    if d.exists() {
        tokio::fs::remove_dir_all(&d).await.map_err(|e| format!("Could not delete {}: {e}", d.display()))?;
    }
    let _ = tokio::fs::remove_dir_all(cfg().scratchpad.join(user).join(scope(&p))).await;
    let mut s = lock(&STORE);
    if let Some(u) = s.get_mut(user) {
        u.projects.retain(|x| x.id != id);
        if u.active.as_deref() == Some(id) {
            u.active = None;
        }
    }
    save(&s)
}

#[derive(Serialize, Default, Debug, PartialEq)]
pub struct Change {
    path: String,
    status: String,
}
#[derive(Serialize, Default, Debug)]
pub struct GitStatus {
    initialized: bool,
    branch: Option<String>,
    upstream: Option<String>,
    ahead: u32,
    behind: u32,
    clean: bool,
    files: Vec<Change>,
}

fn parse_status(out: &str) -> GitStatus {
    static TRACK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]+)\]$").unwrap());
    static AHEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"ahead (\d+)").unwrap());
    static BEHIND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"behind (\d+)").unwrap());
    let mut s = GitStatus { initialized: true, ..Default::default() };
    for (i, line) in out.lines().filter(|l| !l.is_empty()).enumerate() {
        if let (0, Some(h)) = (i, line.strip_prefix("## ")) {
            let mut head = h.trim();
            if let Some(m) = TRACK.captures(head) {
                let n = |re: &Regex| re.captures(&m[1]).and_then(|c| c[1].parse().ok()).unwrap_or(0);
                (s.ahead, s.behind) = (n(&AHEAD), n(&BEHIND));
                head = head[..m.get(0).unwrap().start()].trim();
            }
            let unborn = head.strip_prefix("No commits yet on ").or_else(|| head.strip_prefix("Initial commit on "));
            if let Some(b) = unborn {
                s.branch = Some(b.trim().into());
            } else if head.starts_with("HEAD (no branch)") {
                s.branch = Some("HEAD".into());
            } else {
                let mut p = head.splitn(2, "...");
                s.branch = p.next().map(|b| b.trim().into());
                s.upstream = p.next().map(|u| u.trim().to_string()).filter(|u| !u.is_empty());
            }
            continue;
        }
        let xy = line.get(..2).unwrap_or("").replace(' ', "");
        let path = line.get(3..).unwrap_or("").trim();
        let path = path.rsplit(" -> ").next().unwrap_or(path).trim();
        s.files.push(Change { path: path.into(), status: if xy.is_empty() { "?".into() } else { xy } });
    }
    s.clean = s.files.is_empty();
    s
}

pub async fn git_status(user: &str, id: &str) -> Res<GitStatus> {
    let d = repo_dir(user, id)?;
    if !d.join(".git").exists() {
        return Ok(GitStatus { clean: true, ..Default::default() });
    }
    let r = git(&d, &["status", "--porcelain=v1", "-b", "--untracked-files=all"]).await;
    if !ok(&r) {
        return Err(why(&r, "git status failed"));
    }
    Ok(parse_status(&r.stdout))
}

pub async fn git_log(user: &str, id: &str) -> Res<Vec<Value>> {
    let d = repo_dir(user, id)?;
    let r = git(&d, &["log", "-n", "80", "--date=iso-strict", "--pretty=format:%h%x1f%an%x1f%aI%x1f%s"]).await;
    if !ok(&r) {
        return Ok(vec![]);
    }
    Ok(r.stdout
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut p = l.split('\x1f');
            let mut n = || p.next().unwrap_or("").to_string();
            json!({ "hash": n(), "author": n(), "date": n(), "subject": n() })
        })
        .collect())
}

pub async fn git_diff(user: &str, id: &str, staged: bool) -> Res<Value> {
    let d = repo_dir(user, id)?;
    let (a, b) = tokio::join!(git(&d, &["diff"]), git(&d, &["diff", "--cached"]));
    let limit = |s: &str| if len16(s) > 300_000 { format!("{}\n… (truncated)", head16(s, 300_000)) } else { s.into() };
    let cached = limit(&b.stdout);
    Ok(json!({ "diff": if staged { cached.clone() } else { limit(&a.stdout) }, "cached": cached }))
}

pub async fn git_commit(user: &str, id: &str, message: &str) -> Res<Value> {
    let d = repo_dir(user, id)?;
    let msg = message.trim();
    if msg.is_empty() {
        return Err("Commit message is required".into());
    }
    let add = git(&d, &["add", "-A"]).await;
    if !ok(&add) {
        return Err(why(&add, "git add failed"));
    }
    if ok(&git(&d, &["diff", "--cached", "--quiet"]).await) {
        return Err("Nothing to commit: the working tree is clean.".into());
    }
    let c = git(&d, &["commit", "-m", msg]).await;
    if !ok(&c) {
        return Err(why(&c, "git commit failed"));
    }
    let _ = edit(user, id, |_| {});
    Ok(json!({ "output": format!("{}{}", c.stdout, c.stderr).trim() }))
}

pub async fn git_checkout(user: &str, id: &str, branch: &str, create: bool) -> Res<Value> {
    static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9._/-]+$").unwrap());
    let d = repo_dir(user, id)?;
    let name = branch.trim();
    let valid = NAME.is_match(name) && !name.starts_with('-') && !name.contains("..");
    if !valid || !ok(&git(&d, &["check-ref-format", "--branch", name]).await) {
        return Err("Invalid branch name".into());
    }
    let r = if create { git(&d, &["checkout", "-b", name]).await } else { git(&d, &["checkout", name]).await };
    if !ok(&r) {
        return Err(why(&r, "git checkout failed"));
    }
    let _ = edit(user, id, |p| p.branch = Some(name.into()));
    Ok(json!({ "output": format!("{}{}", r.stdout, r.stderr).trim(), "branch": name }))
}

pub async fn git_pull(user: &str, id: &str) -> Res<Value> {
    let d = repo_dir(user, id)?;
    let r = git_t(&d, &args(&["pull", "--ff-only"]), 600).await;
    if !ok(&r) {
        return Err(why(&r, "git pull failed"));
    }
    let head = git(&d, &["symbolic-ref", "--short", "HEAD"]).await;
    let on = head.stdout.trim();
    if ok(&head) && !on.is_empty() {
        let _ = edit(user, id, |p| p.branch = Some(on.into()));
    }
    Ok(json!({ "output": format!("{}{}", r.stdout, r.stderr).trim() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_parsing() {
        let s = parse_status("## main...origin/main [ahead 2, behind 1]\n M a.txt\n?? b c.txt\nR  old.txt -> new.txt\n");
        assert_eq!((s.branch.as_deref(), s.upstream.as_deref(), s.ahead, s.behind, s.clean), (Some("main"), Some("origin/main"), 2, 1, false));
        let f: Vec<_> = s.files.iter().map(|f| (f.status.as_str(), f.path.as_str())).collect();
        assert_eq!(f, [("M", "a.txt"), ("??", "b c.txt"), ("R", "new.txt")]);
        let s = parse_status("## No commits yet on dev\n");
        assert_eq!((s.branch.as_deref(), s.clean), (Some("dev"), true));
        assert_eq!(parse_status("## HEAD (no branch)\n").branch.as_deref(), Some("HEAD"));
        assert_eq!(parse_status("## feature\n").upstream, None);
    }

    #[test]
    fn slugs() {
        assert_eq!(slug_base("  Café & Co! "), "cafe-co");
        assert!(slug_base("日本").starts_with("project-"));
    }
}
