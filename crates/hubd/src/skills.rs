//! Shared skills: one bundle linked into every agent's skill directories and into every project sandbox.
use crate::config::{cfg, var};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

pub fn names() -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(&cfg().skills)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && e.path().join("SKILL.md").exists())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

/// Name and description of every shared skill.
pub fn described() -> Vec<(String, String)> {
    let text = |n: &String| fs::read_to_string(cfg().skills.join(n).join("SKILL.md")).unwrap_or_default();
    names().into_iter().map(|n| { let d = description(&text(&n)); (n, d) }).collect()
}
/// `description:` in the front matter, also when it is folded over several lines.
fn description(md: &str) -> String {
    let mut lines = md.lines().skip(1).take_while(|l| l.trim() != "---").skip_while(|l| !l.starts_with("description:"));
    let first = lines.next().map_or("", |l| l["description:".len()..].trim());
    let mut v = vec![if [">", ">-", "|", "|-"].contains(&first) { "" } else { first }];
    v.extend(lines.take_while(|l| l.starts_with([' ', '\t'])).map(str::trim));
    let s = v.join(" ");
    crate::js::head16(s.trim().trim_matches(['"', '\'']), 300).to_string()
}

/// Link one skill, replacing a symlink that points elsewhere (never touches real folders).
fn link(target: &Path, at: &Path) {
    if let Ok(m) = at.symlink_metadata() {
        if !m.is_symlink() || fs::read_link(at).is_ok_and(|t| t == target) {
            return;
        }
        let _ = fs::remove_file(at);
    }
    if let Err(e) = symlink(target, at) {
        if e.kind() != std::io::ErrorKind::AlreadyExists {
            eprintln!("skill link failed: {}: {e}", at.display());
        }
    }
}

pub fn link_all(dir: &Path, names: &[String]) {
    if let Err(e) = fs::create_dir_all(dir) {
        return eprintln!("skill sync failed for {}: {e}", dir.display());
    }
    for n in names {
        link(&cfg().skills.join(n), &dir.join(n));
    }
}

/// Make every shared skill visible to every agent CLI. Safe to call repeatedly.
pub fn sync_global() {
    let names = names();
    if names.is_empty() {
        return;
    }
    let home = PathBuf::from(var("HOME").unwrap_or_else(|| "/".into()));
    let claude = var("CLAUDE_CONFIG_DIR").map_or_else(|| home.join(".claude"), PathBuf::from);
    let xdg = var("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);
    for d in [claude.join("skills"), xdg.join("opencode/skills"), home.join(".agents/skills"), home.join(".codex/skills")] {
        link_all(&d, &names);
    }
}

/// Wire the shared skills into a project folder for project-local discovery.
pub fn link_into(cwd: &Path) {
    let names = names();
    if names.is_empty() {
        return;
    }
    for rel in [".claude/skills", ".opencode/skills", ".agents/skills", ".codex/skills"] {
        link_all(&cwd.join(rel), &names);
    }
}

pub fn preamble() -> Vec<String> {
    let names = names();
    if names.is_empty() {
        return vec![];
    }
    let mut v = vec![String::new(), "Shared skills available to every agent (load a skill when its description matches the task):".into()];
    v.extend(names.iter().map(|n| format!("- {n}")));
    v
}

#[cfg(test)]
mod tests {
    use super::description;

    #[test]
    fn descriptions() {
        assert_eq!(description("---\nname: a\ndescription: \"Makes it\"\n---\nx"), "Makes it");
        assert_eq!(description("---\ndescription: >-\n  One\n  two\nname: a\n---\n"), "One two");
        assert_eq!(description("no front matter"), "");
    }
}
