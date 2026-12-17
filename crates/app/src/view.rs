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
    for s in m["steps"].as_array().into_iter().flatten() {
        let at = byte_at_utf16(text, s["offset"].as_u64().unwrap_or(0) as usize);
        if at > pos {
            say(&mut out, &mut pos, at);
        }
        match out.last_mut().filter(|r| r["t"] == "steps") {
            Some(r) => r["steps"].as_array_mut().unwrap().push(s.clone()),
            None => out.push(json!({"t": "steps", "live": false, "steps": [s]})),
        }
    }
    say(&mut out, &mut pos, text.len());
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
                    a.insert("lastId".into(), last.unwrap_or(Value::Null));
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

    pub fn event(&mut self, ev: Value) -> Vec<Update> {
        match ev["type"].as_str() {
            Some("state") => {
                let mut ev = ev;
                self.set_state(ev["state"].take())
            }
            Some("files") => vec![Update::Files],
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
    }
}
