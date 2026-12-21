//! The hub's live state, turned into small updates for the UI: agents and projects as one JSON value, and
//! per-agent message changes, so a streaming reply only touches its own message.
use crate::links::linkify;
use crate::markdown;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

#[derive(Default)]
pub struct View {
    /// last HubState, messages included, kept current with deltas and steps
    state: Value,
    /// what the UI shows: per agent, (message, its rendered form)
    shown: HashMap<String, Vec<(Value, Value)>>,
    scope: String,
    /// streamed text not shown yet: many tiny pieces become one update
    held: Option<Value>,
}

fn byte_at_utf16(s: &str, units: usize) -> usize {
    let mut n = 0;
    for (i, c) in s.char_indices() {
        if n >= units {
            return i;
        }
        n += c.len_utf16();
    }
    s.len()
}

/// A message as rows, in the order things happened: thoughts, commands and tools between the paragraphs.
fn rows(m: &Value, me: &str) -> Vec<String> {
    let text = m["text"].as_str().unwrap_or("");
    if m["role"] == "user" {
        return vec![json!({"t": "p", "html": linkify(text, me, true).replace('\n', "<br>")}).to_string()];
    }
    let mut out: Vec<Value> = vec![];
    let mut pos = 0;
    let pending = m["pending"].as_bool().unwrap_or(false);
    let say = |out: &mut Vec<Value>, pos: &mut usize, to: usize| {
        let part = text[*pos..to].trim();
        *pos = to;
        if !part.is_empty() {
            out.extend(markdown::blocks(part, me));
        }
    };
    let mut worked = false;
    let all = m["steps"].as_array().map_or(&[][..], Vec::as_slice);
    // a sub-agent's own steps are shown in its card, not among the agent's
    let agents: Vec<&Value> = all.iter().filter(|s| s["kind"] == "agent").map(|s| &s["id"]).collect();
    let inside = |s: &Value| s["parent"].is_string() && agents.contains(&&s["parent"]);
    for s in all {
        if inside(s) {
            worked = true;
            continue;
        }
        let at = byte_at_utf16(text, s["offset"].as_u64().unwrap_or(0) as usize);
        if at > pos {
            say(&mut out, &mut pos, at);
        }
        worked |= s["kind"] != "thought";
        if let Some(mut r) = agent_reply(s, me) {
            let own: Vec<&Value> = all.iter().filter(|c| inside(c) && c["parent"] == s["id"]).collect();
            if !own.is_empty() {
                r["steps"] = json!(own);
            }
            out.push(r);
            continue;
        }
        match out.last_mut().filter(|r| r["t"] == "steps") {
            Some(r) => r["steps"].as_array_mut().unwrap().push(s.clone()),
            None => out.push(json!({"t": "steps", "live": false, "steps": [s]})),
        }
    }
    say(&mut out, &mut pos, text.len());
    let tone = if m["mode"] == "plan" { "plan" } else { "final" };
    let asks = m["questions"].as_array().is_some_and(|q| !q.is_empty());
    if !pending && !asks && m["role"] == "assistant" && m["note"].as_str().unwrap_or("").is_empty() {
        // what comes after the last step is the result; before it the agent was only commenting on its work
        let from = out.iter().rposition(|r| r["t"] == "steps" || r["t"] == "agent").map_or(0, |i| i + 1);
        let n = out.len();
        for (i, r) in out.iter_mut().enumerate().skip(from) {
            r["tone"] = json!(tone);
            r["first"] = json!(i == from);
            r["last"] = json!(i + 1 == n);
            if i == from && (worked || tone == "plan") {
                r["label"] = json!(if tone == "plan" { "Plan" } else { "Final result" });
            }
        }
    }
    if pending {
        match out.last_mut() {
            Some(r) if r["t"] == "steps" => {
                r["live"] = json!(true);
                out.push(json!({"t": "thinking"}));
            }
            None => out.push(json!({"t": "thinking"})),
            _ => {}
        }
    }
    out.iter().map(Value::to_string).collect()
}

/// A subagent's or another agent's answer, as a block of its own.
fn agent_reply(s: &Value, me: &str) -> Option<Value> {
    let relay = s["kind"] == "relay";
    let output = s["output"].as_str().unwrap_or("").trim();
    if s["kind"] != "agent" && !(relay && !output.is_empty()) {
        return None;
    }
    // Claude Code ends a subagent's answer with notes for itself
    let end = ["\nagentId:", "\n<usage>"].iter().filter_map(|x| output.find(x)).min().unwrap_or(output.len());
    // … and may frame it: a note up to "The report follows:", then the answer indented by two spaces
    let answer = match output[..end].strip_prefix("[Subagent hand-back]").and_then(|x| x.split_once("The report follows:\n")) {
        Some((_, report)) => report.lines().map(|l| l.strip_prefix("  ").unwrap_or(l)).collect::<Vec<_>>().join("\n"),
        None => output[..end].to_string(),
    };
    let title = s["detail"].as_str().filter(|_| !relay).or(s["label"].as_str()).unwrap_or("");
    Some(json!({"t": "agent", "kind": s["kind"], "id": s["id"], "title": title, "status": s["status"],
        "startedAt": s["startedAt"], "endedAt": s["endedAt"], "blocks": markdown::blocks(answer.trim(), me)}))
}

fn render(m: &Value, me: &str) -> Value {
    let mut meta = m.as_object().cloned().unwrap_or_default();
    let steps = m["steps"].as_array().map_or(0, Vec::len);
    meta.remove("text");
    meta.remove("steps");
    meta.insert("stepCount".into(), json!(steps));
    json!({"id": m["id"], "meta": Value::Object(meta).to_string(), "rows": rows(m, me)})
}

pub enum Update {
    View(Value),
    Chat(String, Value),
    Files,
}

impl View {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    fn me(&self) -> String {
        self.state["me"]["username"].as_str().unwrap_or("").to_string()
    }

    pub fn set_state(&mut self, state: Value) -> Vec<Update> {
        self.state = state;
        self.held = None; // the state already contains it
        let me = self.me();
        let scope = format!("{me}/{}", self.state["activeProjectId"]);
        if scope != self.scope {
            self.shown.clear();
            self.scope = scope;
        }
        let mut out = vec![];
        // chats first, so a new project's tiles never flash the previous messages
        for (id, a) in self.state["agents"].as_object().into_iter().flatten() {
            let empty = vec![];
            let msgs = a["messages"].as_array().unwrap_or(&empty);
            let known = self.shown.contains_key(id);
            let shown = self.shown.entry(id.clone()).or_default();
            let ops = diff(shown, msgs, &me, !known);
            if !ops.is_empty() {
                out.push(Update::Chat(id.clone(), Value::Array(ops)));
            }
        }
        out.push(Update::View(self.summary()));
        out
    }

    /// The state without messages (the last one's id is kept: only it can have open questions).
    fn summary(&self) -> Value {
        let mut s: Map<String, Value> = self.state.as_object().cloned().unwrap_or_default();
        if let Some(agents) = s.get_mut("agents").and_then(Value::as_object_mut) {
            for a in agents.values_mut() {
                if let Some(a) = a.as_object_mut() {
                    let msgs = a.remove("messages");
                    let last = msgs.as_ref().and_then(|m| m.as_array()?.last()?.get("id").cloned());
                    // model and context of the latest turn
                    let run = msgs.as_ref().and_then(|m| m.as_array()?.iter().rev().find_map(|m| m.get("run").filter(|r| r.is_object()).cloned()));
                    a.insert("run".into(), run.unwrap_or(Value::Null));
                    a.insert("lastId".into(), last.unwrap_or(Value::Null));
                    a.insert("work".into(), work(msgs.as_ref().and_then(Value::as_array).map_or(&[][..], Vec::as_slice)));
                }
            }
        }
        Value::Object(s)
    }

    /// Collects a piece of streamed text; returns what must be shown first. `flush` shows the rest.
    pub fn hold(&mut self, ev: Value) -> Vec<Update> {
        if let Some(h) = self.held.as_mut().filter(|h| h["messageId"] == ev["messageId"]) {
            h["text"] = json!(format!("{}{}", h["text"].as_str().unwrap_or(""), ev["text"].as_str().unwrap_or("")));
            return vec![];
        }
        let out = self.flush();
        self.held = Some(ev);
        out
    }

    pub fn flush(&mut self) -> Vec<Update> {
        self.held.take().map(|h| self.event(h)).unwrap_or_default()
    }

    /// A message as the agent wrote it (Markdown), for copying.
    pub fn text(&self, agent: &str, id: &str) -> String {
        let m = self.state["agents"][agent]["messages"].as_array().and_then(|ms| ms.iter().find(|m| m["id"] == id));
        m.and_then(|m| m["text"].as_str()).unwrap_or("").to_string()
    }

    /// One step with all it holds: a sub-agent's words and its own steps, in order.
    pub fn step(&self, agent: &str, id: &str) -> Value {
        let msgs = self.state["agents"][agent]["messages"].as_array().map_or(&[][..], Vec::as_slice);
        let all = || msgs.iter().flat_map(|m| m["steps"].as_array().into_iter().flatten().map(move |s| (m, s)));
        let Some((m, s)) = all().find(|(_, s)| s["id"] == id) else { return Value::Null };
        let inner: Vec<&Value> = all().filter(|(_, c)| c["parent"] == id).map(|(_, c)| c).collect();
        json!({"step": s, "messageId": m["id"], "steps": inner})
    }

    pub fn event(&mut self, ev: Value) -> Vec<Update> {
        match ev["type"].as_str() {
            Some("state") => {
                let mut ev = ev;
                self.set_state(ev["state"].take())
            }
            Some("files") => vec![Update::Files],
            // the programs an agent's work started, with how far a render got
            Some("procs") => {
                let Some(a) = self.state["agents"].get_mut(ev["agentId"].as_str().unwrap_or("")) else { return vec![] };
                a["procs"] = ev["procs"].clone();
                vec![Update::View(self.summary())]
            }
            Some(kind @ ("delta" | "step")) => {
                let (agent, mid) = (ev["agentId"].as_str().unwrap_or(""), &ev["messageId"]);
                let me = self.me();
                let mut out = vec![];
                let Some(a) = self.state["agents"].get_mut(agent) else { return out };
                let mut activity_changed = false;
                if kind == "step" {
                    a["activity"] = ev["activity"].clone();
                    activity_changed = true;
                } else if a["activity"].is_object() && a["activity"]["phase"] != "writing" && a["activity"]["kind"].is_null() {
                    a["activity"]["phase"] = json!("writing");
                    a["activity"]["label"] = json!("Writing the reply…");
                    activity_changed = true;
                }
                let found = a["messages"].as_array_mut().and_then(|ms| {
                    let i = ms.iter().rposition(|m| m["id"] == *mid)?;
                    Some((i, &mut ms[i]))
                });
                if let Some((i, m)) = found {
                    if kind == "delta" {
                        let t = format!("{}{}", m["text"].as_str().unwrap_or(""), ev["text"].as_str().unwrap_or(""));
                        m["text"] = json!(t);
                    } else {
                        if !m["steps"].is_array() {
                            m["steps"] = json!([]);
                        }
                        let steps = m["steps"].as_array_mut().unwrap();
                        match steps.iter().position(|s| s["id"] == ev["step"]["id"]) {
                            Some(k) => steps[k] = ev["step"].clone(),
                            None => steps.push(ev["step"].clone()),
                        }
                    }
                    let r = render(m, &me);
                    if let Some(slot) = self.shown.get_mut(agent).and_then(|s| s.get_mut(i)) {
                        *slot = (m.clone(), r.clone());
                        out.push(Update::Chat(agent.to_string(), json!([{"op": "set", "i": i, "m": r}])));
                    }
                }
                if activity_changed {
                    out.push(Update::View(self.summary()));
                }
                out
            }
            _ => vec![],
        }
    }
}

/// What an agent started that can go on by itself: sub-agents, background commands and renders, newest last.
fn work(msgs: &[Value]) -> Value {
    const KEEP: usize = 30;
    let mut out: Vec<Value> = vec![];
    for m in msgs {
        let steps = m["steps"].as_array().map_or(&[][..], Vec::as_slice);
        for s in steps {
            let kind = s["kind"].as_str().unwrap_or("");
            let running = s["status"] == "running";
            let sub = s["parent"].is_string();
            if !(kind == "agent" || s["background"] == true || (!sub && running && matches!(kind, "command" | "render"))) {
                continue;
            }
            let (n, last) = steps.iter().filter(|c| c["parent"] == s["id"]).fold((0, None), |(n, _), c| (n + 1, Some(c)));
            let output = s["output"].as_str().unwrap_or("");
            let tail = &output[output.char_indices().rev().nth(400).map_or(0, |(i, _)| i)..];
            let doing = last.map(|c| if c["kind"] == "said" { &c["input"] } else { &c["label"] });
            out.push(json!({"id": s["id"], "messageId": m["id"], "kind": kind, "label": s["label"], "detail": s["detail"],
                "status": s["status"], "background": s["background"] == true, "startedAt": s["startedAt"], "endedAt": s["endedAt"],
                "progress": s["progress"], "steps": n, "doing": doing, "tail": tail, "parent": s["parent"]}));
        }
    }
    // the running ones are all kept; of the finished, the latest
    let done = out.iter().filter(|w| w["status"] != "running").count();
    let mut skip = done.saturating_sub(KEEP);
    out.retain(|w| {
        let drop = w["status"] != "running" && skip > 0;
        skip -= drop as usize;
        !drop
    });
    Value::Array(out)
}

fn diff(shown: &mut Vec<(Value, Value)>, msgs: &[Value], me: &str, fresh: bool) -> Vec<Value> {
    let mut ops = vec![];
    // the server drops the oldest messages of very long chats
    let first = msgs.first().map(|m| &m["id"]);
    let skip = first.and_then(|id| shown.iter().position(|(m, _)| m["id"] == *id));
    let same = skip.is_some_and(|k| shown[k..].iter().zip(msgs).all(|((a, _), b)| a["id"] == b["id"]) && shown.len() - k <= msgs.len());
    if fresh || !same {
        if !fresh && shown.is_empty() && msgs.is_empty() {
            return ops;
        }
        *shown = msgs.iter().map(|m| (m.clone(), render(m, me))).collect();
        ops.push(json!({"op": "reset", "all": shown.iter().map(|x| &x.1).collect::<Vec<_>>()}));
        return ops;
    }
    if let Some(k) = skip.filter(|k| *k > 0) {
        shown.drain(..k);
        ops.push(json!({"op": "drop", "n": k}));
    }
    for (i, m) in msgs.iter().enumerate() {
        match shown.get_mut(i) {
            Some(s) if s.0 == *m => {}
            Some(s) => {
                let r = render(m, me);
                if r != s.1 {
                    ops.push(json!({"op": "set", "i": i, "m": r}));
                }
                *s = (m.clone(), r);
            }
            None => {
                let r = render(m, me);
                ops.push(json!({"op": "add", "m": r}));
                shown.push((m.clone(), r));
            }
        }
    }
    ops
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(msgs: Value) -> Value {
        json!({"me": {"username": "a"}, "activeProjectId": "p", "agents": {"c": {"activity": null, "messages": msgs}}})
    }
    fn chat(u: &[Update]) -> Vec<String> {
        u.iter().filter_map(|x| if let Update::Chat(_, o) = x { o.as_array() } else { None }).flatten().map(|o| o["op"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn small_updates() {
        let mut v = View::default();
        assert_eq!(chat(&v.set_state(state(json!([])))), ["reset"]);
        assert!(chat(&v.set_state(state(json!([])))).is_empty());
        let m = json!({"id": "1", "role": "assistant", "text": "", "at": 1, "pending": true});
        assert_eq!(chat(&v.set_state(state(json!([m])))), ["reset"]);
        let d = json!({"type": "delta", "agentId": "c", "messageId": "1", "text": "😀 hi"});
        assert!(v.hold(d).is_empty());
        assert_eq!(chat(&v.flush()), ["set"]);
        assert_eq!(v.text("c", "1"), "😀 hi");
        let two = json!([{"id": "1", "role": "assistant", "text": "😀 hi", "at": 1, "pending": true}, {"id": "2", "role": "user", "text": "x", "at": 2}]);
        assert_eq!(chat(&v.set_state(state(two.clone()))), ["add"]);
        assert_eq!(chat(&v.set_state(state(json!([two[1]])))), ["drop"]);
    }

    #[test]
    fn steps_sit_at_their_utf16_offset() {
        let m = json!({"id": "1", "role": "assistant", "text": "😀\n\nb", "steps": [{"id": "s", "offset": 2}, {"id": "t", "offset": 2}]});
        let r: Vec<Value> = rows(&m, "a").iter().map(|r| serde_json::from_str(r).unwrap()).collect();
        assert_eq!(r.len(), 3);
        assert_eq!(r[0]["html"], "😀");
        assert_eq!(r[1]["steps"].as_array().unwrap().len(), 2);
        assert_eq!(r[2]["html"], "b");
        assert_eq!((r[0]["tone"].is_null(), r[2]["tone"].as_str(), r[2]["label"].as_str()), (true, Some("final"), Some("Final result")));
    }

    #[test]
    fn work_and_its_steps() {
        let mut v = View::default();
        let msgs = json!([{"id": "1", "role": "assistant", "text": "", "steps": [
            {"id": "a", "kind": "agent", "label": "Agent", "detail": "Look", "status": "running", "startedAt": 1},
            {"id": "w", "kind": "said", "parent": "a", "input": "looking", "status": "done", "startedAt": 2},
            {"id": "b", "kind": "command", "parent": "a", "label": "ls", "status": "done", "startedAt": 3},
            {"id": "c", "kind": "command", "label": "sleep", "background": true, "status": "running", "startedAt": 4, "output": "tick", "progress": {"value": 0.5}},
            {"id": "d", "kind": "read", "label": "Read", "status": "done", "startedAt": 5}]}]);
        let u = v.set_state(state(msgs));
        let Some(Update::View(s)) = u.last() else { panic!() };
        let w = s["agents"]["c"]["work"].as_array().unwrap();
        assert_eq!(w.iter().map(|w| w["id"].as_str().unwrap()).collect::<Vec<_>>(), ["a", "c"]);
        assert_eq!((w[0]["steps"].as_u64(), w[0]["doing"].as_str()), (Some(2), Some("ls")));
        assert_eq!((w[1]["tail"].as_str(), w[1]["progress"]["value"].as_f64()), (Some("tick"), Some(0.5)));
        let d = v.step("c", "a");
        assert_eq!((d["step"]["detail"].as_str(), d["steps"].as_array().unwrap().len()), (Some("Look"), 2));
        assert!(v.step("c", "zz").is_null());
        let u = v.event(json!({"type": "procs", "agentId": "c", "procs": [{"pid": 9, "name": "ffmpeg"}]}));
        let Some(Update::View(s)) = u.last() else { panic!() };
        assert_eq!(s["agents"]["c"]["procs"][0]["name"], "ffmpeg");
    }

    #[test]
    fn parts_of_a_reply() {
        let get = |m: &Value| -> Vec<Value> { rows(m, "a").iter().map(|r| serde_json::from_str(r).unwrap()).collect() };
        let mut m = json!({"id": "1", "role": "assistant", "text": "one\n\ntwo", "steps": [
            {"id": "s", "kind": "agent", "detail": "Look it up", "status": "done", "offset": 3, "output": "**Found** it\nagentId: x1\n<usage>9</usage>"}]});
        let r = get(&m);
        assert_eq!((r[1]["t"].as_str(), r[1]["title"].as_str(), r[1]["blocks"].as_array().unwrap().len()), (Some("agent"), Some("Look it up"), 1));
        assert!(r[1]["blocks"][0]["html"].as_str().unwrap().ends_with("Found</span> it"));
        assert_eq!(r[2]["tone"], "final");
        m["steps"][0]["output"] = json!("[Subagent hand-back] A note. The report follows:\n  pong\n  - a\nagentId: x1");
        assert_eq!(get(&m)[1]["blocks"][0]["html"], "pong");
        // the sub-agent's own steps go in its card
        m["steps"].as_array_mut().unwrap().push(json!({"id": "c", "kind": "command", "parent": "s", "status": "running", "offset": 9}));
        let r = get(&m);
        assert_eq!((r.len(), r[1]["steps"][0]["id"].as_str()), (3, Some("c")));
        m["pending"] = json!(true);
        assert!(get(&m).iter().all(|r| r["tone"].is_null()));
        // a simple answer needs no label; a plan always has one
        assert!(get(&json!({"id": "1", "role": "assistant", "text": "hi"}))[0]["label"].is_null());
        assert_eq!(get(&json!({"id": "1", "role": "assistant", "text": "hi", "mode": "plan"}))[0]["label"], "Plan");
        assert!(get(&json!({"id": "1", "role": "error", "text": "no"}))[0]["tone"].is_null());
    }
}
