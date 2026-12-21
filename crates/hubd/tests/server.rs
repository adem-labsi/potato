//! Starts the real server on a temporary data folder, with fake agent CLIs on PATH, and uses it over HTTP.
use reqwest::{Client, Method, Response};
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const CLAUDE: &str = r##"#!/bin/sh
if [ "$2" = login ]; then
  echo "Open https://claude.example/oauth?x=1 and paste the code"; read code; echo "$code" > "$HOME/code"; exit 0
fi
if [ "$1" = auth ]; then echo '{"loggedIn":true,"authMethod":"test"}'; exit 0; fi
case "$*" in *--replay-user-messages*) ;; *--input-format*)
  read -r ask
  echo '{"type":"control_response","response":{"request_id":"commands","response":{"commands":[{"name":"compact","description":"Free up context","argumentHint":"<instructions>","builtin":true},{"name":"color","description":"x","builtin":true},{"name":"mine","description":"My skill"}]}}}'
  sleep 60;;
esac
# A session: messages arrive on stdin. One that comes while a turn runs waits until the turn's next step
# (take), as Claude Code does; "send now" cuts a wait short; an interrupt ends the turn.
S="$AGENT_HUB_SCRATCHPAD"; F="$S/fake-$$"; mkdir -p "$F/pending"
printf '%s\n' "$@" > "$S/args"
echo "$AGENT_HUB_TOKEN" > "$S/token"
echo "${HUB_SECRET:-none}" > "$S/secret"
say() { echo "{\"type\":\"assistant\",\"session_id\":\"s1\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"$1\"}]}}"; }
field() { printf '%s' "$1" | sed -n "s/.*\"$2\":\"\([^\"]*\)\".*/\1/p"; }
replay() { echo "{\"type\":\"user\",\"session_id\":\"s1\",\"uuid\":\"$1\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"x\"}]}}"; }
hold() { while [ ! -e "$S/release" ] && [ ! -e "$F/hurry" ]; do sleep 0.1; done; rm -f "$F/hurry"; }
take() {
  for f in "$F"/pending/*; do
    [ -e "$f" ] || continue
    u=${f##*/}; u=${u#*_}; rm -f "$f"; replay "$u"; say "ok"
  done
}
turn() {
last="$1"
case "$last" in
slow*)
  say "working on it"
  sh -c 'trap "" TERM; echo $$ > "$AGENT_HUB_SCRATCHPAD/stubborn"; while :; do sleep 0.2; done' &
  wait; sleep 60;;
hold*)
  say "holding"
  hold; take
  echo '{"type":"result","result":"ok"}';;
stream*)
  echo '{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":4102444800}}'
  d() { echo "{\"type\":\"stream_event\",\"event\":{\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"$1\"}}}"; }
  d "One "; d "two"; say "One two"; d "Three"; say "Three four"
  echo '{"type":"assistant","session_id":"s1","message":{"model":"m-1","usage":{"input_tokens":10,"cache_read_input_tokens":80,"output_tokens":10},"content":[]}}'
  echo '{"type":"result","result":"x","usage":{"output_tokens":12},"modelUsage":{"m-1":{"contextWindow":1000}}}';;
fails*)
  echo '{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":4102444800}}'
  echo '{"type":"result","is_error":true,"result":"Something broke"}'; exit 1;;
limit*) echo '{"type":"result","is_error":true,"result":"Claude AI usage limit reached|4102444800"}'; exit 1;;
auto*)
  if [ ! -e "$AGENT_HUB_SCRATCHPAD/autoed" ]; then
    touch "$AGENT_HUB_SCRATCHPAD/autoed"
    echo partial > partial.txt
    t=$(($(date +%s) + 2))
    echo "{\"type\":\"result\",\"is_error\":true,\"result\":\"Claude AI usage limit reached|$t\"}"
    exit 1
  fi
  echo second >> partial.txt
  say "Resumed answer"
  echo '{"type":"result","result":"Resumed answer"}';;
bgwork*)
  t() { echo "{\"type\":\"assistant\",\"parent_tool_use_id\":$1,\"message\":{\"content\":[{\"type\":\"tool_use\",\"id\":\"$2\",\"name\":\"$3\",\"input\":$4}]}}"; }
  r() { echo "{\"type\":\"user\",\"parent_tool_use_id\":$1,\"message\":{\"content\":[{\"type\":\"tool_result\",\"tool_use_id\":\"$2\",\"content\":\"$3\"}]}}"; }
  task() { echo "{\"type\":\"system\",\"subtype\":\"$1\",\"task_id\":\"task-$2\",\"tool_use_id\":\"$2\",\"is_backgrounded\":true,\"status\":\"completed\",\"output_file\":\"$3\",\"summary\":\"short\"}"; }
  t null b1 Bash '{"command":"sleep 9","run_in_background":true}'; task task_started b1; r null b1 "Command running in background with ID: x"
  t null a1 Agent '{"description":"Look around"}'; task task_started a1; r null a1 "Async agent launched successfully."
  t '"a1"' s1 Bash '{"command":"ls"}'; r '"a1"' s1 "a.txt"
  echo '{"type":"assistant","parent_tool_use_id":"a1","message":{"content":[{"type":"text","text":"sub answer"}]}}'
  say "launched"
  task task_notification a1
  printf 'line 1\nbg done\n' > "$AGENT_HUB_SCRATCHPAD/bg.out"; task task_notification b1 "$AGENT_HUB_SCRATCHPAD/bg.out"
  echo '{"type":"result","result":"launched"}';;
toolsteer*)
  say "starting"
  echo '{"type":"assistant","session_id":"s1","message":{"content":[{"type":"tool_use","id":"ts1","name":"Bash","input":{"command":"work"}}]}}'
  echo x > "$AGENT_HUB_SCRATCHPAD/tool_started"
  while [ ! -e "$AGENT_HUB_SCRATCHPAD/tool_done" ]; do sleep 0.1; done
  echo '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"ts1","content":"ok"}]}}'
  take
  sleep 2
  say "slow final"
  echo '{"type":"result","result":"slow final"}';;
*)
  echo made > out.txt
  echo '{"type":"assistant","session_id":"s1","message":{"content":[{"type":"thinking","thinking":"hmm"}]}}'
  say "Hi 😀"
  echo '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls -la"}}]}}'
  echo '{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"a.txt"}]}}'
  say "Done."
  echo '{"type":"result","result":"Done."}';;
esac
}
n=0; job=
while IFS= read -r line; do
  case "$line" in
  *'"type":"user"'*)
    u=$(field "$line" uuid)
    if [ -e "$F/busy" ]; then
      n=$((n + 1)); : > "$F/pending/$(printf %03d $n)_$u"
      case "$line" in *'"priority":"now"'*) : > "$F/hurry";; esac
    else
      t=$(printf '%s' "$line" | sed -n 's/.*"text":"\(.*\)"}\]}.*/\1/p')
      printf '%s\n' "$t" > "$S/prompt"
      echo '{"type":"system","subtype":"init","session_id":"s1","capabilities":["interrupt_send_now_v1"]}'; replay "$u"
      : > "$F/busy"; ( turn "$t"; rm -f "$F/busy" ) &
      job=$!
    fi;;
  *'"subtype":"interrupt"'*)
    case "$line" in
    *'"send_now":true'*) : > "$F/hurry";;
    *) [ -n "$job" ] && kill "$job" 2>/dev/null; job=; rm -f "$F/busy"; echo '{"type":"result","result":"","terminal_reason":"aborted_tools"}';;
    esac;;
  *cancel_async_message*) u=$(field "$line" message_uuid); rm -f "$F"/pending/*_"$u";;
  esac
done
wait
"##;
const OPENCODE: &str = r##"#!/bin/sh
case "$*" in *--help*) echo "  --standalone"; exit 0;; esac
echo '{"type":"text","sessionID":"o1","part":{"text":"opencode here"}}'
"##;
const FREEBUFF: &str = r##"#!/bin/sh
if [ "$1" = --version ]; then echo 0.0.1; exit 0; fi
echo "Enter a coding task"
head -c 12 > /dev/null
d="$MANICODE_CONFIG_DIR/projects/$(basename "$PWD")/chats/2026-01-01"; mkdir -p "$d"
echo '[{"variant":"user","content":"q"},{"variant":"ai","isComplete":true,"blocks":[{"type":"tool","toolCallId":"f1","toolName":"read_files","input":{"paths":["a"]},"output":"x"},{"type":"text","content":"freebuff here"}]}]' > "$d/chat-messages.json"
sleep 60
"##;

struct Server {
    child: Child,
    dir: PathBuf,
    url: String,
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn start() -> Server {
    let dir = std::env::temp_dir().join(format!("hubd-test-{}", uuid::Uuid::new_v4()));
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    for (name, body) in [("claude", CLAUDE), ("opencode", OPENCODE), ("freebuff", FREEBUFF), ("blender-mcp", "#!/bin/sh\n")] {
        fs::write(bin.join(name), body).unwrap();
        fs::set_permissions(bin.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
    fs::create_dir_all(dir.join("manicode")).unwrap();
    fs::write(dir.join("manicode/credentials.json"), "{}").unwrap();
    fs::create_dir_all(dir.join("skills/tenex-collage-edit")).unwrap();
    fs::write(dir.join("skills/tenex-collage-edit/SKILL.md"), "x").unwrap();
    let web = dir.join("artcraft/web/photocraft");
    fs::create_dir_all(web.join("snippets")).unwrap();
    fs::write(web.join("index.html"), "<title>p</title>").unwrap();
    fs::write(web.join("snippets/a.js"), "1").unwrap();
    let port = (4700..4800).find(|p| std::net::TcpListener::bind(("127.0.0.1", *p)).is_ok()).expect("a free port");
    let child = Command::new(env!("CARGO_BIN_EXE_hubd"))
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", dir.join("home"))
        .env("DATA_DIR", dir.join("data"))
        .env("USERS_DIR", dir.join("users"))
        .env("MANICODE_CONFIG_DIR", dir.join("manicode"))
        .env("ARTCRAFT_DIR", dir.join("artcraft"))
        .env("SKILLS_DIR", dir.join("skills"))
        .env("HUB_SECRET", "test-secret")
        .env("ADMIN_PASSWORD", "admin-pw")
        .env("HOST", "127.0.0.1")
        .env("PORT", port.to_string())
        .current_dir(&dir)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    Server { child, url: format!("http://127.0.0.1:{port}"), dir }
}

/// One signed-in (or signed-out) client.
#[derive(Clone)]
struct Session {
    http: Client,
    url: String,
    cookie: String,
}
impl Session {
    async fn req(&self, m: Method, path: &str, body: Option<Value>) -> Response {
        let r = self.http.request(m, format!("{}{path}", self.url)).header("cookie", &self.cookie);
        let r = if let Some(b) = body { r.json(&b) } else { r };
        r.send().await.unwrap()
    }
    async fn get(&self, path: &str) -> Response {
        self.req(Method::GET, path, None).await
    }
    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        let r = self.req(Method::POST, path, Some(body)).await;
        (r.status().as_u16(), r.json().await.unwrap())
    }
    async fn act(&self, body: Value) -> Value {
        let what = body.to_string();
        let (s, v) = self.post("/api/action", body).await;
        assert_eq!(s, 200, "{what} → {v}");
        v
    }
    async fn login(&self, user: &str, pw: &str) -> Session {
        let r = self.req(Method::POST, "/api/login", Some(json!({ "username": user, "password": pw }))).await;
        assert_eq!(r.status(), 200);
        Session { cookie: cookie(&r), ..self.clone() }
    }
    async fn messages(&self, agent: &str) -> Vec<Value> {
        let v: Value = self.get("/api/state").await.json().await.unwrap();
        v["state"]["agents"][agent]["messages"].as_array().unwrap().clone()
    }
    /// The agent's last message once it is finished.
    async fn answer(&self, agent: &str) -> Value {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(m) = self.messages(agent).await.last().filter(|m| m["pending"] == false && m["role"] != "user") {
                return m.clone();
            }
            assert!(Instant::now() < until, "{agent} did not answer");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}
fn cookie(r: &Response) -> String {
    let c = r.headers()["set-cookie"].to_str().unwrap();
    assert!(c.contains("HttpOnly") && c.contains("SameSite=Lax") && !c.contains("Secure"), "{c}");
    c.split(';').next().unwrap().into()
}
async fn wait_file(p: &Path) -> String {
    for _ in 0..200 {
        if let Some(s) = fs::read_to_string(p).ok().filter(|s| !s.is_empty()) {
            return s.trim().into();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{} was not written", p.display());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_whole_server() {
    let srv = start();
    let http = Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    let anon = Session { http: http.clone(), url: srv.url.clone(), cookie: String::new() };
    for i in 0.. {
        if http.get(format!("{}/api/health", srv.url)).send().await.is_ok_and(|r| r.status() == 200) {
            break;
        }
        assert!(i < 100, "the server did not start");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    // ---- signed out, wrong password, foreign origin
    for p in ["/", "/api/state", "/api/events", "/api/files", "/artcraft/photocraft/", "/nope"] {
        assert_eq!(anon.get(p).await.status(), 401, "{p}");
    }
    assert_eq!(anon.post("/api/action", json!({"action":"agents"})).await.0, 401);
    let t = Instant::now();
    assert_eq!(anon.post("/api/login", json!({"username":"admin","password":"no"})).await.0, 401);
    assert!(t.elapsed() >= Duration::from_millis(800));
    let admin = anon.login("ADMIN", "admin-pw").await;
    let r = http.post(format!("{}/api/action", srv.url)).header("cookie", &admin.cookie).header("origin", "http://evil.example").body("{}");
    assert_eq!(r.send().await.unwrap().status(), 403);

    // ---- nothing works before a project is selected
    let v: Value = admin.get("/api/state").await.json().await.unwrap();
    assert_eq!(v["state"]["activeProjectId"], Value::Null);
    assert_eq!(v["state"]["me"], json!({"username":"admin","role":"admin"}));
    assert_eq!(v["state"]["skills"], json!(["tenex-collage-edit"]));
    assert_eq!(v["apps"].as_array().unwrap().len(), 12);
    assert_eq!(admin.post("/api/action", json!({"action":"send","text":"x"})).await.0, 409);
    assert_eq!(admin.get("/api/files").await.status(), 400);
    assert_eq!(admin.get("/artcraft/photocraft/").await.status(), 403);

    let p = admin.act(json!({"action":"projectCreate","name":"My Café","description":"d"})).await;
    let pid = p["project"]["id"].as_str().unwrap().to_string();
    assert_eq!((p["project"]["slug"].as_str(), p["state"]["activeProjectId"].as_str()), (Some("my-cafe"), Some(pid.as_str())));
    let home = srv.dir.join("users/admin/projects/my-cafe");
    assert!(home.join(".git").exists() && home.join(".agent-hub/connection.json").exists());
    assert!(home.join(".claude/skills/tenex-collage-edit").is_symlink());
    let st = admin.act(json!({"action":"projectStatus","id":pid})).await;
    assert_eq!((st["status"]["branch"].as_str(), st["status"]["clean"].as_bool()), (Some("main"), Some(true)));
    assert_eq!(admin.act(json!({"action":"projectLog","id":pid})).await["commits"][0]["subject"], "Initial commit");

    // ---- agents
    assert_eq!(admin.post("/api/action", json!({"action":"send","text":"x"})).await.0, 409);
    for id in ["claude", "deepseek", "freebuff"] {
        let r = admin.act(json!({"action":"connect","id":id})).await;
        assert_eq!(r["ok"], true, "{id}: {r}");
    }
    let r = admin.act(json!({"action":"claudeLogin"})).await;
    assert_eq!(r["url"], "https://claude.example/oauth?x=1");
    let r = admin.act(json!({"action":"claudeLoginCode","code":" abc "})).await;
    assert_eq!((r["ok"].as_bool(), r["info"].as_str()), (Some(true), Some("Logged in (test)")));
    assert_eq!(fs::read_to_string(srv.dir.join("home/code")).unwrap(), "abc\n");
    assert_eq!(admin.post("/api/action", json!({"action":"claudeLoginCode","code":"x"})).await.0, 400);
    admin.act(json!({"action":"enable","id":"claude","enabled":true})).await;

    // ---- a turn, followed live
    let mut sse = admin.get("/api/events").await;
    let sent = admin.act(json!({"action":"send","text":"hello","projectId":pid})).await;
    assert_eq!(sent["agentId"], "claude");
    let m = admin.answer("claude").await;
    assert_eq!((m["role"].as_str(), m["text"].as_str()), (Some("assistant"), Some("Hi 😀\n\nDone.")));
    let s = &m["steps"];
    assert_eq!((s[0]["kind"].as_str(), s[0]["input"].as_str(), s[0]["offset"].as_u64()), (Some("thought"), Some("hmm"), Some(0)));
    // offsets count UTF-16 units: "Hi 😀" is 5
    assert_eq!((s[1]["label"].as_str(), s[1]["output"].as_str(), s[1]["offset"].as_u64()), (Some("Running a command"), Some("a.txt"), Some(5)));
    assert!(m["files"].as_array().unwrap().iter().any(|f| f["path"] == "projects/my-cafe/out.txt"));
    let (mut live, mut text, mut steps) = (String::new(), String::new(), 0);
    let mut last = Value::Null;
    while last["state"]["agents"]["claude"]["messages"][1]["pending"] != false {
        let c = tokio::time::timeout(Duration::from_secs(10), sse.chunk()).await.expect("live update").unwrap().unwrap();
        live += std::str::from_utf8(&c).unwrap();
        while let Some(i) = live.find("\n\n") {
            let ev: Value = live[..i].strip_prefix("data: ").map(|d| serde_json::from_str(d).unwrap()).unwrap_or_default();
            live.drain(..i + 2);
            match ev["type"].as_str() {
                // a state replaces everything; what comes after it is added
                Some("state") => {
                    text = ev["state"]["agents"]["claude"]["messages"][1]["text"].as_str().unwrap_or("").into();
                    last = ev;
                }
                Some("delta") => text += ev["text"].as_str().unwrap(),
                Some("step") => steps += 1,
                _ => {}
            }
        }
    }
    assert_eq!(text, "Hi 😀\n\nDone.");
    assert!(steps >= 3, "{steps} live steps");
    drop(sse);
    let scratch = srv.dir.join("data/scratchpad/admin/projects/my-cafe/claude");
    let args = fs::read_to_string(scratch.join("args")).unwrap();
    assert!(args.contains("--append-system-prompt") && args.contains("Project sandbox: \"My Café\"") && args.contains("--input-format\nstream-json"));
    // the message goes in on the session's input
    assert_eq!(fs::read_to_string(scratch.join("prompt")).unwrap(), "hello\n");
    assert_eq!(fs::read_to_string(scratch.join("secret")).unwrap().trim(), "none");
    let mcp = srv.dir.join(format!("data/mcp/admin-{pid}-claude.claude.json"));
    let blender = fs::read_to_string(&mcp).unwrap();
    let blender: Value = serde_json::from_str(&blender).unwrap();
    let blender = &blender["mcpServers"]["blender"];
    assert!(blender["command"].as_str().unwrap().ends_with("/blender-mcp") && blender["args"] == json!([]));
    assert_eq!(blender["env"]["BLENDER_MCP_ROOTS"], home.to_str().unwrap());
    assert_eq!(fs::metadata(&mcp).unwrap().permissions().mode() & 0o777, 0o600);

    // ---- stop ends the turn; the session then has nothing left to do, and what it left behind ends with it,
    // even when that ignores SIGTERM
    admin.act(json!({"action":"send","text":"slow please"})).await;
    let pid2 = wait_file(&scratch.join("stubborn")).await;
    assert_eq!(admin.post("/api/action", json!({"action":"send","text":"again"})).await.0, 409);
    admin.act(json!({"action":"stop","id":"claude"})).await;
    let m = admin.answer("claude").await;
    assert_eq!((m["text"].as_str(), m["note"].as_str()), (Some("working on it"), Some("Stopped by you.")));
    let proc_dir = PathBuf::from(format!("/proc/{pid2}"));
    for _ in 0..40 {
        let gone = fs::read_to_string(proc_dir.join("stat")).map_or(true, |s| s.contains(") Z "));
        if gone { break; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(fs::read_to_string(proc_dir.join("stat")).map_or(true, |s| s.contains(") Z ")), "the child survived Stop");
    assert!(fs::read_to_string(scratch.join("args")).unwrap().contains("--resume\ns1"));

    // ---- relay: a running agent hands work to another with its own token
    for id in ["deepseek", "freebuff"] {
        admin.act(json!({"action":"enable","id":id,"enabled":true})).await;
    }
    let _ = fs::remove_file(scratch.join("token"));
    admin.act(json!({"action":"send","text":"hold on"})).await;
    let token = wait_file(&scratch.join("token")).await;
    let call = |b: Value| {
        let r = http.post(format!("{}/api/action", srv.url)).header("x-agent-hub-token", &token).json(&b);
        async move {
            let r = r.send().await.unwrap();
            (r.status().as_u16(), r.json::<Value>().await.unwrap())
        }
    };
    let (_, l) = call(json!({"action":"agents"})).await;
    assert_eq!((l["agents"][0]["busy"].as_bool(), l["agents"][1]["available"].as_bool()), (Some(true), Some(true)), "{l}");
    assert_eq!(call(json!({"action":"send","text":"x"})).await.0, 401);
    assert_eq!(call(json!({"action":"relay","to":"claude","text":"x"})).await.0, 400);
    for (to, said) in [("deepseek", "opencode here"), ("freebuff", "freebuff here")] {
        let (c, j) = call(json!({"action":"relay","to":to,"text":"your part"})).await;
        assert_eq!(c, 200, "{j}");
        let until = Instant::now() + Duration::from_secs(20);
        let r = loop {
            let (_, r) = call(json!({"action":"relayResult","job":j["job"]})).await;
            if r["done"] == true { break r; }
            assert!(Instant::now() < until, "{to} never finished");
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        assert_eq!(r["reply"], said, "{r}");
        assert_eq!(admin.messages(to).await[0]["from"], "Claude Code");
    }
    assert_eq!(call(json!({"action":"ask","question":"Which?","options":["A","B"]})).await.0, 200);
    fs::write(scratch.join("release"), "").unwrap();
    let m = admin.answer("claude").await;
    assert_eq!(m["questions"][0]["options"][1]["label"], "B");
    assert_eq!(call(json!({"action":"agents"})).await.0, 401, "the token ends with the run");
    admin.act(json!({"action":"answer","id":"claude","messageId":m["id"],"answers":["B"]})).await;
    admin.answer("claude").await;
    let all = admin.messages("claude").await;
    assert_eq!(all[all.len() - 2]["text"], "Which?\n→ B");

    // ---- a limit hands the message to the next agent
    admin.act(json!({"action":"send","text":"limit"})).await;
    let m = admin.answer("deepseek").await;
    assert_eq!(m["text"], "opencode here");
    let m = admin.answer("claude").await;
    assert_eq!(m["role"], "system");
    assert!(m["text"].as_str().unwrap().contains("Handing off to OpenCode"), "{m}");
    admin.act(json!({"action":"clearLimit","id":"claude"})).await;

    // ---- text arrives piece by piece and is not repeated; token use is kept
    admin.act(json!({"action":"chatOptions","id":"claude","model":"sonnet","effort":"high","mode":"plan"})).await;
    admin.act(json!({"action":"send","text":"stream it"})).await;
    let m = admin.answer("claude").await;
    assert_eq!((m["text"].as_str(), m["mode"].as_str()), (Some("One two\n\nThree four"), Some("plan")));
    assert_eq!(m["run"], json!({"model":"m-1","context":100,"window":1000,"output":12}));
    let args = fs::read_to_string(scratch.join("args")).unwrap();
    assert!(args.contains("--permission-mode\nplan") && !args.contains("--dangerously") && args.contains("--model\nsonnet\n--effort\nhigh"), "{args}");
    assert_eq!(admin.post("/api/action", json!({"action":"chatOptions","id":"claude","model":"--x"})).await.0, 400);
    assert_eq!(admin.post("/api/action", json!({"action":"chatOptions","id":"claude","effort":"huge"})).await.0, 400);
    admin.act(json!({"action":"chatOptions","id":"claude","model":"","effort":"","mode":""})).await;
    // an ordinary error isn't a limit, though every run reports its limits
    admin.act(json!({"action":"send","text":"fails"})).await;
    let m = admin.answer("claude").await;
    assert_eq!((m["role"].as_str(), m["text"].as_str()), (Some("error"), Some("Something broke")));

    // ---- slash commands and file search
    let c = admin.act(json!({"action":"commands","id":"claude"})).await;
    let names: Vec<&str> = c["commands"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["compact", "mine"]);
    assert_eq!((c["commands"][0]["hint"].as_str(), c["commands"][1]["skill"].as_bool()), (Some("<instructions>"), Some(true)));
    let c = admin.act(json!({"action":"commands","id":"deepseek"})).await;
    assert_eq!(c["commands"][0]["name"], "tenex-collage-edit");
    let f: Value = admin.get("/api/files?search=OUT").await.json().await.unwrap();
    assert_eq!(f["files"][0]["path"], "projects/my-cafe/out.txt");

    // ---- queue: Claude reads waiting messages at its next step, each as its own message; "force" doesn't wait
    // for what the turn waits on
    let state = |a: &'static str| {
        let admin = admin.clone();
        async move { admin.get("/api/state").await.json::<Value>().await.unwrap()["state"]["agents"][a].clone() }
    };
    let quiet = || async {
        let until = Instant::now() + Duration::from_secs(20);
        while state("claude").await["busy"] == true {
            assert!(Instant::now() < until, "still busy: {:#}", state("claude").await);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let said = |v: &Value| -> Vec<String> {
        v["messages"].as_array().unwrap().iter().filter(|m| m["role"] == "user").map(|m| m["text"].as_str().unwrap().into()).collect()
    };
    // the session has them, not yet read
    let pending = |n: usize| {
        let scratch = scratch.clone();
        async move {
            let until = Instant::now() + Duration::from_secs(10);
            loop {
                let c: usize = fs::read_dir(&scratch).unwrap().flatten()
                    .filter(|e| e.file_name().to_string_lossy().starts_with("fake-"))
                    .map(|e| fs::read_dir(e.path().join("pending")).map(|d| d.count()).unwrap_or(0)).sum();
                if c == n { break; }
                assert!(Instant::now() < until, "{c} messages wait in the session, not {n}: {:?}", fs::read_dir(&scratch).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("fake-")).map(|e| (e.file_name(), fs::read_dir(e.path().join("pending")).unwrap().flatten().map(|f| f.file_name()).collect::<Vec<_>>())).collect::<Vec<_>>());
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    };
    fs::remove_file(scratch.join("release")).unwrap();
    admin.act(json!({"action":"send","text":"hold 1"})).await;
    for t in ["second", "third", "never"] {
        assert_eq!(admin.act(json!({"action":"send","text":t,"queue":true})).await["queued"], true);
    }
    let q = state("claude").await["queue"].clone();
    pending(3).await;
    assert_eq!(q.as_array().unwrap().len(), 3);
    assert_eq!(admin.act(json!({"action":"queueRemove","id":"claude","item":q[2]["id"]})).await["text"], "never");
    pending(2).await;
    fs::write(scratch.join("release"), "").unwrap();
    quiet().await;
    let c = state("claude").await;
    assert!(said(&c).ends_with(&["hold 1".into(), "second".into(), "third".into()]), "{:#}", c["messages"]);
    assert_eq!(c["queue"], json!([]));
    // each got its answer, after it
    let texts: Vec<String> = c["messages"].as_array().unwrap().iter().map(|m| m["text"].as_str().unwrap_or("").to_string()).collect();
    assert!(texts.ends_with(&["hold 1".into(), "holding".into(), "second".into(), "ok".into(), "third".into(), "ok".into()]), "{texts:?}");
    fs::remove_file(scratch.join("release")).unwrap();
    admin.act(json!({"action":"send","text":"hold 2"})).await;
    admin.act(json!({"action":"send","text":"later","queue":true})).await;
    admin.act(json!({"action":"send","text":"urgent","force":true})).await;
    quiet().await;
    assert!(said(&state("claude").await).ends_with(&["hold 2".into(), "later".into(), "urgent".into()]));
    // Stop keeps waiting messages waiting until the user sends them
    admin.act(json!({"action":"send","text":"hold 3"})).await;
    admin.act(json!({"action":"send","text":"after stop","queue":true})).await;
    admin.act(json!({"action":"send","text":"and this","queue":true})).await;
    admin.act(json!({"action":"stop","id":"claude"})).await;
    quiet().await;
    let q = state("claude").await["queue"].clone();
    assert_eq!(q[0]["text"], "after stop");
    admin.act(json!({"action":"queueSend","id":"claude","item":q[0]["id"]})).await;
    quiet().await;
    assert!(said(&state("claude").await).ends_with(&["hold 3".into(), "after stop\n\nand this".into()]));

    // ---- Send now with waiting messages and a draft sends both together, even when no turn is running
    fs::remove_file(scratch.join("release")).ok();
    admin.act(json!({"action":"send","text":"hold draft"})).await;
    admin.act(json!({"action":"send","text":"waiting one","queue":true})).await;
    admin.act(json!({"action":"stop","id":"claude"})).await;
    quiet().await;
    assert_eq!(state("claude").await["queue"].as_array().unwrap().len(), 1);
    admin.act(json!({"action":"send","text":"draft now","force":true})).await;
    quiet().await;
    assert!(said(&state("claude").await).ends_with(&["hold draft".into(), "waiting one\n\ndraft now".into()]), "{:?}", said(&state("claude").await));
    assert_eq!(state("claude").await["queue"], json!([]));

    // ---- queue while a tool runs: it goes in as soon as the tool ends, not after the whole turn
    admin.act(json!({"action":"send","text":"toolsteer start"})).await;
    wait_file(&scratch.join("tool_started")).await;
    admin.act(json!({"action":"send","text":"steer now","queue":true})).await;
    let steer_at = Instant::now();
    fs::write(scratch.join("tool_done"), "").unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let c = state("claude").await;
        if said(&c).last().map(String::as_str) == Some("steer now") {
            // read inside the same turn, which goes on
            assert_eq!(c["busy"], true, "{c}");
            break;
        }
        assert!(Instant::now() < until, "the queued message waited for the whole turn: {c}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(steer_at.elapsed() < Duration::from_secs(3), "queued message took too long");
    quiet().await;
    let texts: Vec<String> = state("claude").await["messages"].as_array().unwrap().iter().map(|m| m["text"].as_str().unwrap_or("").to_string()).collect();
    assert!(texts.ends_with(&["toolsteer start".into(), "starting".into(), "steer now".into(), "ok\n\nslow final".into()]), "{texts:?}");

    // ---- background commands and sub-agents stay running until their task ends; a sub-agent's steps are its own
    admin.act(json!({"action":"send","text":"bgwork go"})).await;
    let m = admin.answer("claude").await;
    let s = m["steps"].as_array().unwrap();
    let step = |id: &str| s.iter().find(|x| x["id"] == id).unwrap_or_else(|| panic!("no step {id}: {s:?}")).clone();
    let (b, a, sub) = (step("b1"), step("a1"), step("s1"));
    assert_eq!((b["status"].as_str(), b["background"].as_bool(), b["output"].as_str()), (Some("done"), Some(true), Some("line 1\nbg done")), "{b}");
    assert_eq!((a["status"].as_str(), a["output"].as_str()), (Some("done"), Some("sub answer")), "{a}");
    assert_eq!((sub["parent"].as_str(), sub["output"].as_str()), (Some("a1"), Some("a.txt")), "{sub}");

    // ---- a limit with no other free agent resumes on its own after the reset, keeping files and the same message
    for id in ["deepseek", "freebuff"] {
        admin.act(json!({"action":"enable","id":id,"enabled":false})).await;
    }
    admin.act(json!({"action":"send","text":"auto resume"})).await;
    let until = Instant::now() + Duration::from_secs(25);
    let resumed = loop {
        let msgs = admin.messages("claude").await;
        if let Some(m) = msgs.iter().rev().find(|m| m["role"] != "user" && m["text"] == "Resumed answer") {
            break m.clone();
        }
        assert!(Instant::now() < until, "the limited turn did not resume: {msgs:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let msgs = admin.messages("claude").await;
    assert_eq!(msgs.iter().filter(|m| m["role"] == "user" && m["text"] == "auto resume").count(), 1, "the same user message is reused");
    assert!(resumed["files"].as_array().unwrap().iter().any(|f| f["path"].as_str().unwrap().ends_with("partial.txt")), "{resumed}");
    let partial = fs::read_to_string(home.join("partial.txt")).unwrap();
    assert!(partial.contains("partial") && partial.contains("second"), "{partial}");
    let args = fs::read_to_string(scratch.join("args")).unwrap();
    assert!(args.contains("--resume\ns1\n"), "{args}");
    assert_eq!(fs::read_to_string(scratch.join("prompt")).unwrap(), "auto resume\n");
    for id in ["deepseek", "freebuff"] {
        admin.act(json!({"action":"enable","id":id,"enabled":true})).await;
    }

    // ---- background: a new task beside the chat; and "To background" on a running turn works as Ctrl+B in Claude
    // Code: what the turn waits on goes on in the background, and the same chat is free again
    let t = admin.act(json!({"action":"send","text":"hold in the back","background":true})).await["agentId"].as_str().unwrap().to_string();
    assert!(t.starts_with("claude~"));
    assert_eq!(state("claude").await["busy"], false);
    admin.act(json!({"action":"send","text":"hold moved"})).await;
    let prompt = || fs::read_to_string(scratch.join("prompt")).unwrap_or_default();
    while prompt() != "hold moved\n" {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let moved = admin.act(json!({"action":"background","id":"claude"})).await["agentId"].as_str().unwrap().to_string();
    assert_eq!(moved, "claude");
    quiet().await;
    // the hub's request to the agent isn't shown as the user's words
    let c = state("claude").await;
    assert_eq!(said(&c).last().map(String::as_str), Some("hold moved"), "{c}");
    let a = &admin.get("/api/state").await.json::<Value>().await.unwrap()["state"]["agents"][t.as_str()];
    assert_eq!((a["busy"].as_bool(), a["task"].as_str()), (Some(true), Some("hold in the back")), "{a}");
    assert_eq!(admin.post("/api/action", json!({"action":"taskClose","id":t})).await.0, 400);
    fs::write(scratch.join("release"), "").unwrap();
    assert_eq!(admin.answer(&t).await["text"], "holding");
    assert_eq!(admin.post("/api/action", json!({"action":"send","text":"x","agentId":"claude~none"})).await.0, 409);
    tokio::time::sleep(Duration::from_millis(100)).await;
    admin.act(json!({"action":"taskClose","id":t})).await;
    let all: Value = admin.get("/api/state").await.json().await.unwrap();
    assert_eq!(all["state"]["agents"].as_object().unwrap().len(), 3);

    // ---- past chats
    let past = admin.act(json!({"action":"history","id":"claude"})).await["chats"].clone();
    let titles: Vec<&str> = past.as_array().unwrap().iter().map(|c| c["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["hold in the back"]);
    admin.act(json!({"action":"reset","id":"claude"})).await;
    assert_eq!(state("claude").await["messages"], json!([]));
    let past = admin.act(json!({"action":"history","id":"claude"})).await["chats"].clone();
    let old = past.as_array().unwrap().iter().find(|c| c["title"] == "hello").unwrap();
    admin.act(json!({"action":"historyOpen","id":"claude","chat":old["id"]})).await;
    assert_eq!(said(&state("claude").await)[0], "hello");
    for bad in ["../../users", "", "00000000-0000-0000-0000-000000000000"] {
        assert_eq!(admin.post("/api/action", json!({"action":"historyOpen","id":"claude","chat":bad})).await.0, 400, "{bad}");
    }
    let past = admin.act(json!({"action":"history","id":"claude"})).await["chats"].clone();
    assert_eq!(past.as_array().unwrap().len(), 1);
    admin.act(json!({"action":"historyDelete","id":"claude","chat":past[0]["id"]})).await;
    assert_eq!(admin.act(json!({"action":"history","id":"claude"})).await["chats"].as_array().unwrap().len(), 0);

    // ---- files
    let raw = "/api/files/raw?path=projects/my-cafe/sub/v.mp4";
    let put = |s: &Session, path: &str, body: &'static str| {
        s.http.put(format!("{}{path}", s.url)).header("cookie", &s.cookie).body(body).send()
    };
    assert_eq!(put(&admin, raw, "0123456789").await.unwrap().json::<Value>().await.unwrap(), json!({"ok":true,"size":10}));
    assert_eq!(fs::read_dir(home.join("sub")).unwrap().count(), 1, "no .part file is left");
    let r = admin.http.get(format!("{}{raw}", srv.url)).header("cookie", &admin.cookie).header("range", "bytes=2-4").send().await.unwrap();
    assert_eq!((r.status().as_u16(), r.headers()["content-range"].to_str().unwrap()), (206, "bytes 2-4/10"));
    assert!(r.headers()["content-security-policy"].to_str().unwrap().contains("sandbox"));
    assert_eq!(r.text().await.unwrap(), "234");
    assert_eq!(admin.get(raw).await.text().await.unwrap(), "0123456789");
    let l: Value = admin.get("/api/files?path=projects/my-cafe").await.json().await.unwrap();
    assert_eq!((l["base"].as_str(), l["entries"][0]["dir"].as_bool()), (Some("/users/admin"), Some(true)));
    let f: Value = admin.get("/api/files?find=mp4").await.json().await.unwrap();
    assert_eq!(f["files"][0]["path"], "projects/my-cafe/sub/v.mp4");
    for bad in ["/api/files/raw?path=../../data/users.json", "/api/files/raw?path=projects/other/x", "/api/files/raw?path=/etc/passwd"] {
        assert_eq!(admin.get(bad).await.status(), 400, "{bad}");
        assert_eq!(put(&admin, bad, "x").await.unwrap().status(), 400, "{bad}");
    }
    assert_eq!(admin.get("/api/files?root=users").await.status(), 403);
    for bad in ["projects/my-cafe", "projects/other", "../../data/users.json", ""] {
        assert_eq!(admin.req(Method::DELETE, &format!("/api/files?path={bad}"), None).await.status(), 400, "{bad}");
    }
    assert_eq!(reqwest::Client::new().delete(format!("{}/api/files?path=projects/my-cafe/sub", srv.url)).send().await.unwrap().status(), 401);
    assert_eq!(admin.req(Method::DELETE, "/api/files?path=projects/my-cafe/sub", None).await.status(), 200);
    assert!(home.exists() && !home.join("sub").exists());

    // ---- apps
    assert_eq!(admin.get("/artcraft/photocraft").await.headers()["location"], "/artcraft/photocraft/");
    assert_eq!(admin.get("/artcraft/photocraft/").await.headers()["cache-control"], "no-cache");
    assert_eq!(admin.get("/artcraft/photocraft/app/snippets/a.js").await.text().await.unwrap(), "1");
    assert_eq!(admin.get("/artcraft/photocraft/..%2f..%2fx").await.status(), 400);

    // ---- accounts
    let (c, r) = admin.post("/api/users", json!({"op":"create","username":"Sam","password":"pass1","role":"user"})).await;
    assert_eq!((c, r["ok"].as_str()), (200, Some("Created sam.")));
    let sam = anon.login("sam", "pass1").await;
    assert_eq!(sam.post("/api/action", json!({"action":"model","id":"claude","model":"x"})).await.0, 403);
    assert_eq!(sam.get("/api/users").await.status(), 403);
    assert_eq!(sam.post("/api/action", json!({"action":"projectSetActive","id":pid})).await.0, 400, "another user's project");
    assert_eq!(put(&sam, &format!("{raw}&project={pid}"), "x").await.unwrap().status(), 400);
    let r = sam.req(Method::POST, "/api/account/password", Some(json!({"current":"pass1","next":"pass2","confirm":"pass2"}))).await;
    let sam2 = Session { cookie: cookie(&r), ..sam.clone() };
    assert_eq!((sam.get("/api/state").await.status().as_u16(), sam2.get("/api/state").await.status().as_u16()), (401, 200));
    let (_, t) = sam2.post("/api/ticket", json!({})).await;
    let link = format!("/api/enter?ticket={}&next=//evil.example", t["ticket"].as_str().unwrap());
    let r = anon.get(&link).await;
    assert_eq!((r.status().as_u16(), r.headers()["location"].to_str().unwrap()), (302, "/"));
    assert_eq!(Session { cookie: cookie(&r), ..anon.clone() }.get("/api/state").await.status(), 200);
    assert_eq!(anon.get(&link).await.status(), 401, "tickets work once");
    let u: Value = admin.get("/api/users").await.json().await.unwrap();
    assert_eq!((u["users"][0]["username"].as_str(), u["users"][1]["messages"].as_u64()), (Some("admin"), Some(0)));
    assert_eq!(admin.post("/api/users", json!({"op":"delete","username":"admin"})).await.0, 400);
    assert_eq!(admin.post("/api/users", json!({"op":"delete","username":"sam"})).await.0, 200);
    assert_eq!(sam2.get("/api/state").await.status(), 401);

    // ---- saved on disk in the known layout
    tokio::time::sleep(Duration::from_millis(600)).await;
    let data = srv.dir.join("data");
    let read = |f: &str| serde_json::from_str::<Value>(&fs::read_to_string(data.join(f)).unwrap()).unwrap();
    assert_eq!(read("state.json")["agents"]["claude"]["enabled"], true);
    assert_eq!(read("chats/admin.json")[format!("{pid}/claude")]["sessionId"], "s1");
    assert_eq!(fs::metadata(data.join("users.json")).unwrap().permissions().mode() & 0o777, 0o600);

    // ---- deleting a project takes its chats, configs and files along
    admin.act(json!({"action":"projectDelete","id":pid})).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(!home.exists() && !mcp.exists() && !scratch.exists());
    assert_eq!(read("chats/admin.json"), json!({}));
    unsafe { libc::kill(srv.child.id() as i32, libc::SIGTERM) };
    let mut srv = srv;
    for _ in 0..40 {
        if let Some(s) = srv.child.try_wait().unwrap() {
            assert!(s.success());
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the server did not stop on SIGTERM");
}
