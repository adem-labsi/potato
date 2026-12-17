//! `blender-mcp`: a small MCP server over stdio. Tool calls run in the background, so the client still
//! gets answers (such as `ping`) while a render is going.
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use crate::blender::Blender;

pub fn tools() -> Value {
    json!([
        {
            "name": "blender_version",
            "description": "Show the installed Blender version and executable path.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "blender_run_python",
            "description": "Run Blender Python (bpy) headless in a fresh factory-startup process. Pass code, optionally a .blend file to open first. The helper library bx is importable (sys.path already includes the blender-learning lib). Relative paths resolve against the project working directory. Print results to stdout (use print(..., flush=True)).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "code": { "type": "string", "description": "Blender Python script to run" },
                    "blend": { "type": "string", "description": "Optional .blend file to open before running" },
                    "timeout_sec": { "type": "number", "description": "Timeout in seconds (default 600)" }
                },
                "required": ["code"]
            }
        },
        {
            "name": "blender_run_script",
            "description": "Run an existing Python script file with headless Blender, passing optional args after --.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Path to the .py script" },
                    "args": { "type": "array", "items": { "type": "string" }, "description": "Arguments after --" },
                    "blend": { "type": "string", "description": "Optional .blend file to open first" },
                    "timeout_sec": { "type": "number" }
                },
                "required": ["path"]
            }
        },
        {
            "name": "blender_render",
            "description": "Render a .blend (or the current empty scene with an optional setup script) to an image or video with headless Blender. Returns the output path and Blender log.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "blend": { "type": "string", "description": ".blend file to render" },
                    "output": { "type": "string", "description": "Output file path (.png/.jpg for stills, .mp4 for video). Relative paths resolve against the project folder." },
                    "frame": { "type": "number", "description": "Frame number for a still (default 1)" },
                    "engine": { "type": "string", "enum": ["CYCLES", "BLENDER_EEVEE"], "description": "Render engine" },
                    "samples": { "type": "number", "description": "Render samples (Cycles) / TAA samples (EEVEE)" },
                    "width": { "type": "number" },
                    "height": { "type": "number" },
                    "animation": { "type": "boolean", "description": "Render the full frame range as video instead of a still" },
                    "setup_code": { "type": "string", "description": "Optional Python run before rendering to build/adjust the scene" },
                    "timeout_sec": { "type": "number" }
                },
                "required": ["output"]
            }
        }
    ])
}

fn ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}
fn fail(id: Value, code: i32, message: String) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn call_tool(b: &Blender, id: Value, params: &Value) -> Value {
    let args = &params["arguments"];
    let name = params["name"].as_str().unwrap_or("");
    let result = match name {
        "blender_version" => {
            let r = b.version();
            let text = if r.stdout.trim().is_empty() { &r.stderr } else { &r.stdout };
            Ok((text.trim().to_string(), r.failed()))
        }
        "blender_run_python" => b.run_python(args).map(|r| (r.json(None), r.failed())),
        "blender_run_script" => b.run_script(args).map(|r| (r.json(None), r.failed())),
        "blender_render" => b.render(args).map(|(r, out)| (r.json(Some(&out)), r.failed())),
        _ => return fail(id, -32602, format!("Unknown tool: {name}")),
    };
    let (text, error) = result.unwrap_or_else(|e| (format!("{e:#}"), true));
    ok(id, json!({ "content": [{ "type": "text", "text": text }], "isError": error }))
}

/// Serve until the input ends, then finish the calls still running.
pub fn serve<W: Write + Send + 'static>(b: Blender, input: impl BufRead, output: W) {
    let b = Arc::new(b);
    let output = Arc::new(Mutex::new(output));
    let send = |out: &Mutex<W>, msg: Value| {
        let mut o = out.lock().unwrap();
        let _ = writeln!(o, "{msg}").and_then(|_| o.flush());
    };
    let mut calls = vec![];
    for line in input.split(b'\n').map_while(Result::ok) {
        let Ok(msg) = serde_json::from_slice::<Value>(&line) else { continue };
        // no id: a notification, which gets no answer
        let Some(id) = msg.get("id").cloned() else { continue };
        let params = msg["params"].clone();
        let reply = match msg["method"].as_str().unwrap_or("") {
            "initialize" => ok(
                id,
                json!({
                    "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2024-11-05"),
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "blender", "version": env!("CARGO_PKG_VERSION") }
                }),
            ),
            "tools/list" => ok(id, json!({ "tools": tools() })),
            "ping" => ok(id, json!({})),
            "tools/call" => {
                let (b, output) = (b.clone(), output.clone());
                calls.retain(|c: &std::thread::JoinHandle<()>| !c.is_finished());
                calls.push(std::thread::spawn(move || send(&output, call_tool(&b, id, &params))));
                continue;
            }
            m => fail(id, -32601, format!("Method not found: {m}")),
        };
        send(&output, reply);
    }
    for c in calls {
        let _ = c.join();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blender::tests::fake;
    use std::io::Cursor;

    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);
    impl Write for Shared {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().write(b)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn talk(b: Blender, lines: &[Value]) -> Vec<Value> {
        let input = lines.iter().map(|l| format!("{l}\n")).collect::<String>() + "not json\n";
        let out = Shared::default();
        serve(b, Cursor::new(input), out.clone());
        let bytes = out.0.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    #[test]
    fn ping_is_answered_during_a_call() {
        let d = tempfile::tempdir().unwrap();
        let r = talk(
            fake(d.path(), "sleep 0.5; echo Blender 5.3"),
            &[
                json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "blender_version" } }),
                json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
                json!({ "jsonrpc": "2.0", "id": "p", "method": "ping" }),
            ],
        );
        assert_eq!(r.len(), 2);
        assert_eq!(r[0]["id"], "p");
        assert_eq!(r[1]["result"]["content"][0]["text"], "Blender 5.3");
        assert_eq!(r[1]["result"]["isError"], false);
    }

    #[test]
    fn protocol_and_errors() {
        let d = tempfile::tempdir().unwrap();
        let call = |id: i32, name: &str, args: Value| json!({ "id": id, "method": "tools/call", "params": { "name": name, "arguments": args } });
        let mut r = talk(
            fake(d.path(), "exit 0"),
            &[
                json!({ "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }),
                json!({ "id": 2, "method": "tools/list" }),
                json!({ "id": 3, "method": "nope" }),
                call(4, "nope", json!({})),
                call(5, "blender_render", json!({ "output": "/etc/x.png" })),
            ],
        );
        r.sort_by_key(|m| m["id"].as_i64());
        assert_eq!(r[0]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(r[1]["result"]["tools"].as_array().unwrap().len(), 4);
        assert_eq!(r[2]["error"]["code"], -32601);
        assert_eq!(r[3]["error"]["code"], -32602);
        assert_eq!(r[4]["result"]["isError"], true);
        assert!(r[4]["result"]["content"][0]["text"].as_str().unwrap().contains("outside allowed roots"));
    }
}
