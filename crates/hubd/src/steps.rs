//! Human-readable labels for agents' tool calls, shortened inputs/outputs, and questions to the user.
use crate::artcraft::APPS;
use crate::connectors_list::CONNECTORS;
use crate::js::*;
use crate::types::{QOption, Question};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

macro_rules! re {
    ($name:ident, $re:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($re).unwrap());
    };
}
re!(RENDER, r"(?i)render|export|bounce|encode|transcode|upscale|generate_video|video_generate|images_generate|generate_image|\bwait\b");
re!(ANSI, r"\x1b\[[0-9;?]*[A-Za-z]");

pub fn strip_ansi(s: &str) -> String {
    ANSI.replace_all(s, "").into_owned()
}

fn server_name(id: &str) -> Option<&'static str> {
    APPS.iter().map(|a| (a.id, a.name)).chain(CONNECTORS.iter().map(|c| (c.id, c.name))).find(|x| x.0 == id).map(|x| x.1)
}

fn short(v: &Value, n: usize) -> String {
    short_str(&js_str(v), n)
}
fn short_str(s: &str, n: usize) -> String {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if len16(&t) > n { format!("{}…", head16(&t, n - 1)) } else { t }
}
fn humanize(s: &str) -> String {
    re!(SEP, r"[_.]+");
    re!(CAMEL, r"([a-z])([A-Z])");
    CAMEL.replace_all(&SEP.replace_all(s, " "), "$1 $2").to_lowercase().trim().to_string()
}
fn base(p: &Value) -> String {
    let s = js_str(p);
    s.rsplit('/').next().filter(|x| !x.is_empty()).unwrap_or(&s).to_string()
}

/// Split an MCP tool name into server + tool (Claude: mcp__srv__tool, OpenCode: srv_tool).
fn mcp_parts(name: &str) -> Option<(String, String)> {
    re!(CLAUDE, r"^mcp__([^_]+(?:_[^_]+)*?)__(.+)$");
    if let Some(m) = CLAUDE.captures(name) {
        return Some((m[1].into(), m[2].into()));
    }
    APPS.iter().map(|a| a.id).chain(CONNECTORS.iter().map(|c| c.id)).find_map(|id| {
        let rest = name.strip_prefix(id)?.strip_prefix('_')?;
        Some((id.to_string(), rest.to_string()))
    })
}

/// Keep the start and the end of a long text.
pub fn clip(s: &str, head: usize, tail: usize) -> String {
    let s = strip_ansi(s);
    let t = s.trim();
    let n = len16(t);
    if n <= head + tail + 60 {
        return t.to_string();
    }
    let end = if tail > 0 { tail16(t, tail) } else { "" };
    format!("{}\n… {} characters left out …\n{end}", head16(t, head), n - head - tail).trim().to_string()
}
pub fn clip_output(s: &str) -> String {
    clip(s, 1000, 3000)
}

/// Plain text of a tool result: a string, MCP content blocks, or any JSON.
pub fn output_text(out: &Value) -> String {
    let nonempty = |v: Vec<String>| v.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n");
    match out {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Array(a) => nonempty(a.iter().map(output_text).collect()),
        Value::Object(o) => {
            if out["type"] == "text" && out["text"].is_string() {
                return js_str(&out["text"]);
            }
            if out["type"] == "image" {
                return "[image]".into();
            }
            // Freebuff wraps results as { type: 'json', value }
            if out["type"] == "json" && o.contains_key("value") {
                return output_text(&out["value"]);
            }
            if out["stdout"].is_string() || out["stderr"].is_string() {
                let code = &out["exitCode"];
                let code = if truthy(code) { format!("Exit code {}", js_str(code)) } else { String::new() };
                return nonempty(vec![js_str(&out["stdout"]), js_str(&out["stderr"]), code]);
            }
            serde_json::to_string_pretty(out).unwrap_or_default()
        }
        other => other.to_string(),
    }
}

/// The readable part of a provider error object.
pub fn error_message(err: &Value) -> String {
    [&err["message"], &err["data"]["message"], &err["error"]["message"], err]
        .into_iter()
        .find_map(|v| v.as_str().filter(|s| !s.is_empty()))
        .map_or_else(|| err.to_string(), Into::into)
}

/// The tools agents have for asking the user something (Claude Code, OpenCode, Freebuff).
pub fn is_question_tool(name: &str) -> bool {
    ["askuserquestion", "question", "ask_user"].contains(&name.to_lowercase().as_str())
}

/// Questions from a tool call or `agent-hub ask`, cleaned up; invalid ones are dropped.
pub fn parse_questions(input: &Value) -> Vec<Question> {
    let cut = |v: &Value, n| head16(js_str(v).trim(), n).to_string();
    let one = std::slice::from_ref(input);
    let list = match &input["questions"] {
        Value::Array(a) => a.as_slice(),
        _ if truthy(&input["question"]) => one,
        _ => &[],
    };
    list.iter()
        .take(8)
        .map(|q| Question {
            question: cut(&q["question"], 2000),
            header: truthy(&q["header"]).then(|| short(&q["header"], 40)),
            options: q["options"]
                .as_array()
                .into_iter()
                .flatten()
                .take(12)
                .map(|o| match o {
                    Value::String(_) => QOption { label: cut(o, 200), description: None },
                    _ => QOption {
                        label: cut(&o["label"], 200),
                        description: truthy(&o["description"]).then(|| head16(&js_str(&o["description"]), 500).to_string()),
                    },
                })
                .filter(|o| !o.label.is_empty())
                .collect(),
            multi: truthy(first(q, &["multi", "multiSelect", "multiple"])),
        })
        .filter(|q| !q.question.is_empty())
        .collect()
}

#[derive(Debug, PartialEq, Default)]
pub struct StepInfo {
    pub label: String,
    pub detail: Option<String>,
    pub kind: &'static str,
    pub input: Option<String>,
}

/// Label plus the command line or parameters, for the chat's step list.
pub fn describe_call(name: &str, input: &Value) -> StepInfo {
    let mut info = describe(name, input);
    let full = match (&input["command"], input) {
        (Value::String(s), _) => s.clone(),
        (_, Value::Object(o)) if !o.is_empty() => serde_json::to_string_pretty(input).unwrap_or_default(),
        (_, Value::Array(a)) if !a.is_empty() => serde_json::to_string_pretty(input).unwrap_or_default(),
        _ => String::new(),
    };
    if !full.is_empty() {
        info.input = Some(clip(&full, 2000, 0));
    }
    info
}

fn describe(name: &str, input: &Value) -> StepInfo {
    let mk = |label: String, detail: Option<String>, kind| StepInfo { label, detail, kind, input: None };
    let sh = |v: &Value| Some(short(v, 90));
    if is_question_tool(name) {
        let q = parse_questions(input).into_iter().next().map(|q| q.question).unwrap_or_default();
        return mk("Asking you".into(), Some(short_str(&q, 90)), "ask");
    }
    if let Some((srv, tool)) = mcp_parts(name) {
        let app = server_name(&srv).unwrap_or(&srv);
        // generic command runners carry the real action in their params
        let c0 = &input["commands"][0];
        let cmd = [&input["id"], &input["command"], &c0["id"], &c0["command"], &input["tool"]].into_iter().find(|v| !v.is_null());
        let what = cmd.and_then(Value::as_str).unwrap_or(&tool);
        let p = &input["params"];
        let detail = [&input["path"], &input["out"], &input["output"], &input["file"], &p["path"], &p["out"]]
            .into_iter()
            .find(|v| !v.is_null())
            .filter(|v| truthy(v));
        let render = RENDER.is_match(what) || RENDER.is_match(&tool);
        let n = input["commands"].as_array().map_or(0, Vec::len);
        let more = if n > 1 { format!(" (+{} more)", n - 1) } else { String::new() };
        return mk(
            format!("{app} · {}{more}{}", humanize(what), if render { " — rendering" } else { "" }),
            detail.map(|d| short(d, 90)),
            if render { "render" } else { "tool" },
        );
    }
    let file = first(input, &["file_path", "filePath", "path"]);
    match name.to_lowercase().as_str() {
        "bash" | "shell" | "run_terminal_command" => {
            re!(ASK, r"agent-hub\s+ask\b");
            re!(SEND, r"agent-hub\s+send\s+(--no-wait\s+)?([\w-]+)");
            re!(PART, r"^.*?--no-wait\s+[\w-]+\s*");
            re!(WAIT, r"agent-hub\s+wait\b");
            let c = js_str(&input["command"]);
            if ASK.is_match(&c) {
                return mk("Asking you".into(), None, "ask");
            }
            if let Some(m) = SEND.captures(&c) {
                return if m.get(1).is_some() {
                    mk(format!("Handing a part to {}", &m[2]), Some(short_str(&PART.replace(&c, ""), 80)), "relay")
                } else {
                    mk(format!("Messaging {}", &m[2]), Some("waiting for its reply".into()), "relay")
                };
            }
            if WAIT.is_match(&c) {
                return mk("Waiting for teammates".into(), Some("collecting their results".into()), "relay");
            }
            let d = &input["description"];
            let label = if truthy(d) { short(d, 70) } else { "Running a command".into() };
            mk(label, Some(short_str(&c, 90)), if RENDER.is_match(&c) { "render" } else { "command" })
        }
        "read" => {
            let b = base(file);
            mk(format!("Reading {}", if b.is_empty() { "a file" } else { &b }), truthy(file).then(|| short(file, 90)), "tool")
        }
        "read_files" => {
            let paths = input["paths"].as_array().map(|a| a.iter().map(js_str).collect::<Vec<_>>().join(", "));
            mk("Reading files".into(), Some(short_str(&paths.unwrap_or_default(), 90)), "tool")
        }
        "write" | "write_file" => mk(format!("Writing {}", base(file)), sh(file), "write"),
        "edit" | "multiedit" | "str_replace" => mk(format!("Editing {}", base(file)), sh(file), "write"),
        "glob" | "grep" | "code_search" => mk("Searching files".into(), sh(&input["pattern"]), "tool"),
        "todowrite" | "write_todos" => mk("Updating its plan".into(), None, "think"),
        "webfetch" => mk("Reading a web page".into(), sh(&input["url"]), "tool"),
        "websearch" | "web_search" => mk("Searching the web".into(), sh(&input["query"]), "tool"),
        "task" | "agent" | "subagent" | "spawn_agents" => mk("Running a sub-agent".into(), sh(&input["description"]), "agent"),
        "skill" => mk("Using a skill".into(), sh(first(input, &["skill", "name", "id"])), "think"),
        "toolsearch" => mk("Loading tools".into(), sh(&input["query"]), "think"),
        _ => mk(humanize(name), None, "tool"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn d(name: &str, input: Value) -> (String, String, &'static str) {
        let i = describe_call(name, &input);
        (i.label, i.detail.unwrap_or_default(), i.kind)
    }
    fn t(a: &str, b: &str, c: &'static str) -> (String, String, &'static str) {
        (a.into(), b.into(), c)
    }

    #[test]
    fn labels() {
        assert_eq!(d("Bash", json!({"command":"ls  -la"})), t("Running a command", "ls -la", "command"));
        assert_eq!(d("bash", json!({"command":"ffmpeg export","description":"Make it"})), t("Make it", "ffmpeg export", "render"));
        assert_eq!(d("Bash", json!({"command":"agent-hub send --no-wait deepseek \"do it\""})), t("Handing a part to deepseek", "\"do it\"", "relay"));
        assert_eq!(d("Bash", json!({"command":"agent-hub send freebuff hi"})), t("Messaging freebuff", "waiting for its reply", "relay"));
        assert_eq!(d("Bash", json!({"command":"agent-hub wait 1"})).0, "Waiting for teammates");
        assert_eq!(d("Bash", json!({"command":"agent-hub ask \"x\""})).2, "ask");
        assert_eq!(d("Read", json!({"file_path":"/a/b.txt"})), t("Reading b.txt", "/a/b.txt", "tool"));
        assert_eq!(d("read", json!({})), t("Reading a file", "", "tool"));
        assert_eq!(d("mcp__photocraft__run_command", json!({"id":"file.exportPng","path":"/x.png"})), t("PhotoCraft · file export png — rendering", "/x.png", "render"));
        assert_eq!(d("gridcraft_run", json!({"commands":[{"id":"cell.set"},{"id":"b"}]})), t("GridCraft · cell set (+1 more)", "", "tool"));
        assert_eq!(d("mcp__my_srv__doIt", json!({})), t("my_srv · do it", "", "tool"));
        assert_eq!(d("SomeNewTool", json!({})), t("some new tool", "", "tool"));
        assert_eq!(describe_call("Read", &json!({})).input, None);
        assert_eq!(describe_call("Read", &json!({"path":"x"})).input.unwrap(), "{\n  \"path\": \"x\"\n}");
    }

    #[test]
    fn clipping() {
        assert_eq!(clip("\x1b[31mred\x1b[0m ", 10, 10), "red");
        let long = "a".repeat(5000);
        let c = clip_output(&long);
        assert!(c.contains("\n… 1000 characters left out …\n"));
        assert_eq!(clip(&"b".repeat(100), 10, 0), "bbbbbbbbbb\n… 90 characters left out …");
        assert_eq!(clip(&"b".repeat(70), 10, 0).len(), 70);
    }

    #[test]
    fn questions() {
        let q = parse_questions(&json!({"questions":[
            {"question":" Which? ","header":"Pick","multiSelect":true,"options":["A ",{"label":"B","description":"bee"},{"x":1}]},
            {"question":""}, {"question":"Two"}]}));
        assert_eq!(q.len(), 2);
        assert_eq!((q[0].question.as_str(), q[0].multi, q[0].options.len()), ("Which?", true, 2));
        assert_eq!(q[0].options[1].description.as_deref(), Some("bee"));
        assert_eq!(parse_questions(&json!({"question":"One?"})).len(), 1);
        assert!(parse_questions(&json!({})).is_empty());
        assert!(parse_questions(&Value::Null).is_empty());
    }

    #[test]
    fn outputs() {
        assert_eq!(output_text(&json!([{"type":"text","text":"a"},{"type":"image"},"b"])), "a\n[image]\nb");
        assert_eq!(output_text(&json!({"type":"json","value":{"stdout":"x","stderr":"","exitCode":2}})), "x\nExit code 2");
        assert_eq!(error_message(&json!({"data":{"message":"m"}})), "m");
    }
}
