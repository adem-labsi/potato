//! Settings from the environment (same names as before); an empty variable counts as unset.
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

pub struct Config {
    pub data: PathBuf,
    pub shared: PathBuf,
    pub users: PathBuf,
    pub scratchpad: PathBuf,
    pub workspace: PathBuf,
    pub artcraft: PathBuf,
    pub skills: PathBuf,
    pub blender_mcp: Option<PathBuf>,
    /// the user's own browsers through the Agent Hub extension (crate::browser)
    pub browser_mcp: Option<PathBuf>,
    pub host: String,
    pub port: u16,
    pub origin: Option<String>,
    pub agent_timeout: Duration,
    pub cooldown_ms: i64,
    pub session_ms: i64,
    pub body_limit: u64,
}

pub fn var(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}
fn num(k: &str, d: f64) -> f64 {
    var(k).and_then(|v| v.trim().parse().ok()).unwrap_or(d)
}

/// `path.resolve`: absolute and without `.`/`..`, without touching the disk.
pub fn resolve(base: &Path, p: impl AsRef<Path>) -> PathBuf {
    let mut out = PathBuf::new();
    for c in base.join(p).components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

fn size(s: &str) -> Option<u64> {
    let s = s.trim();
    let (n, mul) = match s.chars().last()?.to_ascii_uppercase() {
        'K' => (&s[..s.len() - 1], 1 << 10),
        'M' => (&s[..s.len() - 1], 1 << 20),
        'G' => (&s[..s.len() - 1], 1 << 30),
        _ => (s, 1),
    };
    n.parse::<u64>().ok().map(|n| n * mul)
}

/// A program that ships with the hub: `$<env>`, then next to hubd, then on PATH.
fn find_bin(name: &str, env: &str) -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join(name)));
    var(env)
        .map(PathBuf::from)
        .into_iter()
        .chain(beside)
        .chain(std::env::split_paths(&var("PATH").unwrap_or_default()).map(|d| d.join(name)))
        .find(|p| p.is_file())
}

pub fn cfg() -> &'static Config {
    static C: OnceLock<Config> = OnceLock::new();
    C.get_or_init(|| {
        let cwd = std::env::current_dir().unwrap_or_else(|_| "/".into());
        let path = |k: &str, d: PathBuf| resolve(&cwd, var(k).map(PathBuf::from).unwrap_or(d));
        let data = path("DATA_DIR", cwd.join(".data"));
        let skills: Vec<PathBuf> = var("SKILLS_DIR")
            .map(PathBuf::from)
            .into_iter()
            .chain([PathBuf::from("/opt/agent-hub/skills"), cwd.join("skills")])
            .collect();
        let skills = skills.iter().find(|d| d.join("tenex-collage-edit/SKILL.md").exists()).unwrap_or(&skills[0]);
        let c = Config {
            shared: path("SHARED_DIR", data.join("shared")),
            users: path("USERS_DIR", data.join("users")),
            scratchpad: path("SCRATCH_DIR", data.join("scratchpad")),
            workspace: path("WORKSPACE_DIR", cwd.clone()),
            artcraft: path("ARTCRAFT_DIR", "/opt/artcraft".into()),
            skills: resolve(&cwd, skills),
            blender_mcp: find_bin("blender-mcp", "BLENDER_MCP_BIN"),
            browser_mcp: find_bin("browser-mcp", "BROWSER_MCP_BIN"),
            host: var("HOST").unwrap_or_else(|| "0.0.0.0".into()),
            port: num("PORT", 3000.0) as u16,
            origin: var("ORIGIN").map(|o| o.trim_end_matches('/').to_string()),
            agent_timeout: Duration::from_secs_f64(num("AGENT_TIMEOUT_MIN", 60.0).max(1.0) * 60.0),
            cooldown_ms: (num("LIMIT_COOLDOWN_MIN", 60.0) * 60_000.0) as i64,
            session_ms: (num("SESSION_DAYS", 30.0) * 86_400_000.0) as i64,
            body_limit: var("BODY_SIZE_LIMIT").and_then(|s| size(&s)).unwrap_or(4 << 30),
            data,
        };
        for d in [&c.data, &c.shared, &c.users, &c.scratchpad] {
            if let Err(e) = std::fs::create_dir_all(d) {
                eprintln!("[agent-hub] cannot create {}: {e}", d.display());
            }
        }
        c
    })
}

impl Config {
    pub fn public_url(&self) -> String {
        self.origin.clone().unwrap_or_else(|| format!("http://127.0.0.1:{}", self.port))
    }
    pub fn secure(&self) -> bool {
        self.origin.as_deref().is_some_and(|o| o.starts_with("https:"))
    }
}

/// Point the process at a fresh temporary data folder (unit tests share one).
#[cfg(test)]
pub fn test_env() -> &'static Config {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let d = std::env::temp_dir().join("hubd-unit");
        let _ = std::fs::remove_dir_all(&d); // left by the previous run
        std::env::set_var("DATA_DIR", &d);
        for k in ["SHARED_DIR", "USERS_DIR", "SCRATCH_DIR", "HUB_SECRET", "ORIGIN", "ADMIN_PASSWORD"] {
            std::env::remove_var(k);
        }
        cfg();
    });
    cfg()
}
