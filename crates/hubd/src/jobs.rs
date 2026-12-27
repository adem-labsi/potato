//! Jobs the agents start with `job start` run detached: they go on after the agent's turn, and nothing tells
//! the agent when they end. The hub watches them here and tells the agent that started one, in its chat, once
//! it has ended and the agent has not looked at it since (`job wait`, `job list`, `job log`, `job stop`).
//!
//! In `<project>/.agent-hub/jobs`, next to NAME.log, NAME.pid and NAME.exit, `job` keeps:
//!   NAME.by    who started it: user, project id and agent id, one per line
//!   NAME.seen  the agent saw that it ended
//! and the hub adds NAME.told once it has told the agent.
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A job that ended without its agent knowing.
pub struct Ended {
    pub name: String,
    pub agent: String,
    /// None: it ended without an exit code (killed)
    pub exit: Option<i32>,
    pub log: PathBuf,
    /// the end of its log
    pub tail: String,
    /// how long it ran, in seconds
    pub ran: Option<u64>,
    /// when it ended
    pub at: SystemTime,
    told: PathBuf,
}

impl Ended {
    /// The agent was told (or never will be): don't report it again.
    pub fn done(&self) {
        let _ = fs::write(&self.told, "");
    }
    /// What the agent is told.
    pub fn note(&self, user: &str) -> String {
        let how = match self.exit {
            Some(0) => "it finished (exit code 0)".to_string(),
            Some(c) => format!("it failed (exit code {c})"),
            None => "it ended without an exit code (killed, or the hub restarted)".to_string(),
        };
        let ran = self.ran.map(|s| format!(" after {}", span(s))).unwrap_or_default();
        let tail = if self.tail.trim().is_empty() { "(nothing)".to_string() } else { self.tail.trim_end().to_string() };
        format!(
            "(Automatic note from Agent Hub, not written by {user}.) Your job `{}` has ended: {how}{ran}.\n\nThe end of its log, {}:\n\n```\n{tail}\n```\n\nCheck what it made, then carry on with whatever was waiting for it. If nothing was, tell {user} briefly how it went.",
            self.name,
            self.log.display()
        )
    }
}

fn span(s: u64) -> String {
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min {} s", s / 60, s % 60),
        _ => format!("{} h {} min", s / 3600, s / 60 % 60),
    }
}

fn alive(pid: &str) -> bool {
    pid.trim().parse::<u32>().is_ok_and(|p| p > 1 && Path::new(&format!("/proc/{p}")).exists())
}

/// The jobs in `dir` (a project's .agent-hub/jobs) that `user` 's agents started in the project `project`, that
/// have ended, and that their agent neither saw end nor was told about.
pub fn ended(dir: &Path, user: &str, project: &str) -> Vec<Ended> {
    let mut out = vec![];
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let by = e.path();
        let Some(name) = by.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".by")).map(String::from) else { continue };
        let at = |ext: &str| dir.join(format!("{name}.{ext}"));
        if at("told").exists() || at("seen").exists() {
            continue;
        }
        let who = fs::read_to_string(&by).unwrap_or_default();
        let mut who = who.lines().map(str::trim);
        let (u, p, agent) = (who.next().unwrap_or(""), who.next().unwrap_or(""), who.next().unwrap_or(""));
        // a job says who started it; it can't speak for another user or project
        if u != user || p != project || agent.is_empty() {
            continue;
        }
        let log = at("log");
        let changed = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
        let exit = fs::read_to_string(at("exit")).ok();
        let ended_at = match &exit {
            Some(_) => changed(&at("exit")),
            None => {
                // no exit code: over only when its process is gone, and has been for a moment
                let pid = fs::read_to_string(at("pid")).unwrap_or_default();
                let quiet = changed(&log).is_some_and(|t| t.elapsed().is_ok_and(|d| d > Duration::from_secs(5)));
                if pid.trim().is_empty() || alive(&pid) || !quiet {
                    continue;
                }
                changed(&log)
            }
        };
        let started = changed(&at("pid"));
        let at_time = ended_at.unwrap_or_else(SystemTime::now);
        out.push(Ended {
            agent: agent.into(),
            exit: exit.and_then(|c| c.trim().parse().ok()),
            tail: crate::monitor::tail(&log, 2500).map(|t| last_lines(&t, 25)).unwrap_or_default(),
            ran: started.and_then(|s| at_time.duration_since(s).ok()).map(|d| d.as_secs()),
            at: at_time,
            told: at("told"),
            log,
            name,
        });
    }
    out
}

fn last_lines(t: &str, n: usize) -> String {
    let lines: Vec<&str> = t.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_jobs_that_ended_unseen() {
        let d = std::env::temp_dir().join(format!("hub-jobs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let put = |n: &str, t: &str| fs::write(d.join(n), t).unwrap();
        // ended, unseen
        put("render.by", "ann\np1\nclaude\n");
        put("render.log", "one\ntwo\n== exit 3\n");
        put("render.pid", "999999999");
        put("render.exit", "3\n");
        // ended and seen; still running (this test's own process); someone else's; started by hand
        for (n, by, pid, exit) in [("seen", "ann\np1\nclaude", "1", Some("0")), ("going", "ann\np1\nclaude", &std::process::id().to_string(), None), ("other", "bob\np1\nclaude", "1", Some("0"))] {
            put(&format!("{n}.by"), by);
            put(&format!("{n}.log"), "x");
            put(&format!("{n}.pid"), pid);
            if let Some(c) = exit {
                put(&format!("{n}.exit"), c);
            }
        }
        put("seen.seen", "");
        put("manual.log", "x");
        put("manual.exit", "0");
        let found = ended(&d, "ann", "p1");
        assert_eq!(found.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["render"]);
        let e = &found[0];
        assert_eq!((e.agent.as_str(), e.exit), ("claude", Some(3)));
        assert!(e.note("ann").contains("failed (exit code 3)") && e.note("ann").contains("== exit 3"));
        e.done();
        assert!(ended(&d, "ann", "p1").is_empty());
        let _ = fs::remove_dir_all(&d);
    }
}
