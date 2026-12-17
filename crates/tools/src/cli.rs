//! `agent-hub`: lets an agent running inside Agent Hub work with the other agents and ask the user.
use std::io::{IsTerminal, Read};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

pub const USAGE: &str = "usage:
  agent-hub list                                   agents and whether they're free
  agent-hub send [--no-wait] <agent-id> \"message\"  ask and wait for the reply; --no-wait prints a job id
  agent-hub wait <job-id> [<job-id> …]             collect the replies of handed-off parts
  agent-hub ask \"question\" [--option \"choice: meaning\"]… [--multi]   show the user a question form
The message can also come from stdin.";

pub struct Hub {
    url: String,
    token: String,
    me: String,
    deadline: Duration,
}

/// What came back for one handed-off job.
struct Outcome {
    job: String,
    ok: bool,
    text: String,
}

/// `choice: meaning` → label and description.
pub fn parse_option(s: &str) -> Option<Value> {
    let (label, desc) = match s.split_once(": ") {
        Some((l, d)) => (l, Some(d.trim_start())),
        None => (s, None),
    };
    (!label.is_empty()).then(|| match desc {
        Some(d) => json!({ "label": label, "description": d }),
        None => json!({ "label": label }),
    })
}

#[derive(Debug, PartialEq)]
pub struct Ask {
    pub question: String,
    pub options: Vec<Value>,
    pub multi: bool,
}

pub fn parse_ask(args: &[String]) -> Ask {
    let mut ask = Ask { question: String::new(), options: vec![], multi: false };
    let mut words = vec![];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--multi" => ask.multi = true,
            "--option" | "-o" => ask.options.extend(it.next().and_then(|o| parse_option(o))),
            _ => words.push(a.as_str()),
        }
    }
    ask.question = words.join(" ");
    ask
}

fn or_stdin(text: String) -> Result<String> {
    let mut text = text;
    if text.is_empty() && !std::io::stdin().is_terminal() {
        std::io::stdin().read_to_string(&mut text)?;
    }
    Ok(text.trim().to_string())
}

impl Hub {
    pub fn from_env() -> Self {
        let var = |k: &str| std::env::var(k).unwrap_or_default();
        let url = var("AGENT_HUB_URL");
        let minutes = var("AGENT_TIMEOUT_MIN").parse::<u64>().unwrap_or(60);
        Self {
            url: if url.is_empty() { "http://127.0.0.1:3000".into() } else { url.trim_end_matches('/').into() },
            token: var("AGENT_HUB_TOKEN"),
            me: var("AGENT_HUB_SELF"),
            deadline: Duration::from_secs(minutes * 60 + 60),
        }
    }

    fn call(&self, body: Value) -> Result<Value> {
        let agent = crate::download::agent(Duration::from_secs(60));
        let mut res = agent
            .post(format!("{}/api/action", self.url))
            .header("content-type", "application/json")
            .header("x-agent-hub-token", &self.token)
            .send(body.to_string())
            .context("the hub is unreachable")?;
        let text = res.body_mut().with_config().limit(64 * 1024 * 1024).read_to_string()?;
        let j: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        match j["error"].as_str().filter(|e| !e.is_empty()) {
            // a finished job's error is that job's result, so `wait` still shows the other replies
            Some(_) if res.status().is_success() && j["done"] == true => Ok(j),
            Some(e) => bail!("{e}"),
            None if !res.status().is_success() => bail!("HTTP {}", res.status().as_u16()),
            None => Ok(j),
        }
    }

    fn wait_job(&self, job: &str) -> Result<Outcome> {
        let start = Instant::now();
        let out = |ok, text: &str| Ok(Outcome { job: job.into(), ok, text: text.into() });
        loop {
            let j = self.call(json!({ "action": "relayResult", "job": job }))?;
            if j["done"] == true {
                return match j["error"].as_str().filter(|e| !e.is_empty()) {
                    Some(e) => out(false, e),
                    None => out(true, j["reply"].as_str().unwrap_or("")),
                };
            }
            if start.elapsed() > self.deadline {
                return out(false, "Timed out waiting for a reply");
            }
            std::thread::sleep(Duration::from_millis(1500));
        }
    }

    /// Runs a command; the result is the exit code.
    pub fn run(&self, args: &[String]) -> Result<i32> {
        let Some((cmd, args)) = args.split_first() else {
            println!("{USAGE}");
            return Ok(0);
        };
        match cmd.as_str() {
            "list" => {
                let r = self.call(json!({ "action": "agents" }))?;
                for a in r["agents"].as_array().into_iter().flatten() {
                    let id = a["id"].as_str().unwrap_or("");
                    let state = match (a["available"] == true, a["busy"] == true) {
                        (true, true) => "busy",
                        (true, false) => "available",
                        _ => "unavailable",
                    };
                    println!("{id}\t{}\t{state}{}", a["name"].as_str().unwrap_or(""), if id == self.me { "\t(you)" } else { "" });
                }
            }
            "send" => {
                if self.me.is_empty() {
                    bail!("AGENT_HUB_SELF is not set; this command only works for agents run by Agent Hub.");
                }
                let no_wait = args.first().is_some_and(|a| a == "--no-wait");
                let Some((to, words)) = args[no_wait as usize..].split_first() else {
                    bail!("usage: agent-hub send [--no-wait] <agent-id> \"message\"");
                };
                let text = or_stdin(words.join(" "))?;
                if text.is_empty() {
                    bail!("Empty message");
                }
                let r = self.call(json!({ "action": "relay", "from": self.me, "to": to, "text": text }))?;
                let job = r["job"].as_str().context("the hub returned no job")?;
                if no_wait {
                    println!("{job}");
                    eprintln!("handed off to {to}; collect the reply with: agent-hub wait {job}");
                } else {
                    let o = self.wait_job(job)?;
                    if !o.ok {
                        bail!("{}", o.text);
                    }
                    println!("{}", o.text);
                }
            }
            "ask" => {
                let ask = parse_ask(args);
                let question = or_stdin(ask.question)?;
                if question.is_empty() {
                    bail!("usage: agent-hub ask \"question\" [--option \"choice: meaning\"]… [--multi]");
                }
                self.call(json!({ "action": "ask", "question": question, "options": ask.options, "multi": ask.multi }))?;
                println!("The question is shown in the chat. End your turn now without guessing the answer: it arrives as the next message.");
            }
            "wait" => {
                if args.is_empty() {
                    bail!("usage: agent-hub wait <job-id> [<job-id> …]");
                }
                let done: Vec<Result<Outcome>> = std::thread::scope(|s| {
                    let jobs: Vec<_> = args.iter().map(|j| s.spawn(move || self.wait_job(j))).collect();
                    jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| bail!("waiting failed"))).collect()
                });
                let done = done.into_iter().collect::<Result<Vec<_>>>()?;
                for r in &done {
                    println!("===== {} {} =====\n{}\n", r.job, if r.ok { "(done)" } else { "(FAILED)" }, r.text);
                }
                if done.iter().any(|r| !r.ok) {
                    return Ok(2);
                }
            }
            "help" | "--help" | "-h" => println!("{USAGE}"),
            _ => {
                println!("{USAGE}");
                return Ok(1);
            }
        }
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options() {
        assert_eq!(parse_option("Blue: calm: cool"), Some(json!({ "label": "Blue", "description": "calm: cool" })));
        assert_eq!(parse_option("10:30"), Some(json!({ "label": "10:30" })));
        assert_eq!(parse_option(""), None);
    }

    #[test]
    fn ask_arguments() {
        let a = parse_ask(&["Which", "--option", "A", "one?", "-o", "B: bee", "--multi"].map(String::from));
        assert_eq!(a, Ask { question: "Which one?".into(), options: vec![json!({ "label": "A" }), json!({ "label": "B", "description": "bee" })], multi: true });
        assert!(parse_ask(&["q", "--option"].map(String::from)).options.is_empty());
    }
}
