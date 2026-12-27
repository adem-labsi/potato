//! The HTTP API (see crates/API.md).
use crate::artcraft;
use crate::browser;
use crate::auth::{self, INTERNAL_ACTIONS};
use crate::config::{cfg, resolve};
use crate::connectors;
use crate::connectors_list::CONNECTORS;
use crate::files;
use crate::hub::{hub, Delivery, Event, RunContext};
use crate::js::*;
use crate::login;
use crate::projects;
use crate::runners;
use crate::users::{self, PublicUser};
use axum::body::Body;
use axum::extract::{Path as UrlPath, Request};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::time::Instant;
use tokio_stream::StreamExt;

/// Largest JSON request (file uploads are streamed and have their own limit).
const JSON_LIMIT: usize = 32 << 20;

#[derive(Clone)]
struct Who {
    user: Option<PublicUser>,
    run: Option<RunContext>,
}

type Reply = Result<Response, Fail>;
struct Fail(StatusCode, String);
impl IntoResponse for Fail {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}
impl From<String> for Fail {
    fn from(e: String) -> Self {
        Fail(StatusCode::BAD_REQUEST, e)
    }
}
fn fail<T>(s: StatusCode, e: impl Into<String>) -> Result<T, Fail> {
    Err(Fail(s, e.into()))
}
fn ok(v: Value) -> Reply {
    Ok(Json(v).into_response())
}
fn io(e: std::io::Error) -> Fail {
    Fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

pub fn router() -> Router {
    Router::new()
        .route("/api/health", get(|| async { Json(json!({ "ok": true })) }))
        .route("/api/login", post(sign_in))
        .route("/api/logout", post(sign_out))
        .route("/api/ticket", post(ticket))
        .route("/api/enter", get(enter))
        .route("/api/state", get(state))
        .route("/api/events", get(events))
        .route("/api/action", post(action))
        .route("/api/apps", get(|| async { Json(json!({ "apps": artcraft::app_status() })) }))
        .route("/api/files", get(list_files).delete(delete_file))
        .route("/api/files/raw", get(read_file).put(write_file))
        .route("/api/preview", get(preview))
        .route("/api/account/password", post(own_password))
        .route("/api/users", get(list_users).post(edit_users))
        .route("/api/connectors/start", get(connector_start))
        .route("/api/connectors/callback", get(connector_callback))
        .route("/artcraft/{*rest}", get(web_app))
        .route("/artcraft-icon/{app}", get(app_icon))
        .route("/api/browser/pair", post(browser_pair))
        .route("/api/browser/connect", get(browser_connect))
        .route("/api/browser/call", post(browser_call))
        .fallback(|| async { Fail(StatusCode::NOT_FOUND, "Not found".into()) })
        .method_not_allowed_fallback(|| async { Fail(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed".into()) })
        .layer(middleware::from_fn(guard))
}

// ---------------------------------------------------------------- helpers
fn head<'a>(h: &'a HeaderMap, k: impl header::AsHeaderName) -> &'a str {
    h.get(k).and_then(|v| v.to_str().ok()).unwrap_or("")
}
fn query(uri: &Uri) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for (k, v) in url::form_urlencoded::parse(uri.query().unwrap_or("").as_bytes()) {
        m.entry(k.into_owned()).or_insert_with(|| v.into_owned());
    }
    m
}
fn arg<'a>(q: &'a HashMap<String, String>, k: &str) -> &'a str {
    q.get(k).map_or("", String::as_str)
}
/// The JSON body; anything else counts as an empty object.
async fn body_json(req: Request) -> Result<Value, Fail> {
    let b = axum::body::to_bytes(req.into_body(), JSON_LIMIT)
        .await
        .or_else(|_| fail(StatusCode::PAYLOAD_TOO_LARGE, "The request is too large"))?;
    let v = std::str::from_utf8(&b).ok().and_then(parse_json::<Value>).filter(Value::is_object);
    Ok(v.unwrap_or_else(|| json!({})))
}
/// Run slow synchronous work (password hashing, folder walks) off the async threads.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, Fail> {
    tokio::task::spawn_blocking(f).await.or_else(|e| fail(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}
fn set(r: &mut Response, k: HeaderName, v: &str) {
    if let Ok(v) = HeaderValue::from_str(v) {
        r.headers_mut().insert(k, v);
    }
}
fn with_cookie(mut r: Response, cookie: &str) -> Response {
    set(&mut r, header::SET_COOKIE, cookie);
    set(&mut r, header::CACHE_CONTROL, "no-store");
    r
}
/// The signed-in user (the guard lets nobody else through, except agents on /api/action).
fn me(who: Who) -> Result<PublicUser, Fail> {
    who.user.map_or_else(|| fail(StatusCode::UNAUTHORIZED, "Sign in first"), Ok)
}
fn admin(who: Who) -> Result<PublicUser, Fail> {
    let u = me(who)?;
    if u.admin() { Ok(u) } else { fail(StatusCode::FORBIDDEN, "Admins only") }
}

// ---------------------------------------------------------------- every request
fn cookie_user(h: &HeaderMap) -> Option<PublicUser> {
    h.get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().split_once('='))
        .filter(|(k, _)| *k == auth::COOKIE)
        .find_map(|(_, v)| auth::session_user(v))
}

/// A page on another site (or another port) must not act with the user's cookie.
fn foreign(h: &HeaderMap) -> bool {
    let Some(o) = h.get(header::ORIGIN) else { return false };
    let o = o.to_str().unwrap_or("null");
    let host = o.split_once("://").map_or("", |x| x.1);
    !(Some(o) == cfg().origin.as_deref() || (!host.is_empty() && host.eq_ignore_ascii_case(head(h, header::HOST))))
}

async fn guard(mut req: Request, next: Next) -> Response {
    let mut res = match check(&req) {
        Ok(who) => {
            req.extensions_mut().insert(who);
            next.run(req).await
        }
        Err(f) => f.into_response(),
    };
    set(&mut res, header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    set(&mut res, header::REFERRER_POLICY, "same-origin");
    // the hub may frame its own ArtCraft apps, nobody else may frame the hub
    if !res.headers().contains_key(header::CONTENT_SECURITY_POLICY) {
        set(&mut res, header::CONTENT_SECURITY_POLICY, "frame-ancestors 'self'");
    }
    res
}

fn check(req: &Request) -> Result<Who, Fail> {
    let path = req.uri().path();
    let safe = matches!(*req.method(), Method::GET | Method::HEAD);
    // pairing sends a password, not the cookie: the extension's own origin may do it
    if !safe && path != "/api/browser/pair" && foreign(req.headers()) {
        return fail(StatusCode::FORBIDDEN, "Cross-site requests are forbidden");
    }
    let user = cookie_user(req.headers());
    // a running agent calling back with its per-run token (agent-to-agent messaging only)
    let run = Some(head(req.headers(), "x-agent-hub-token")).filter(|t| !t.is_empty()).and_then(|t| hub().run_context(t));
    // the browser routes check the extension's key themselves
    let public = ["/api/health", "/api/login", "/api/logout", "/api/enter", "/api/browser/pair", "/api/browser/connect"].contains(&path);
    let agent = run.is_some() && ["/api/action", "/api/browser/call"].contains(&path);
    if user.is_none() && !public && !agent {
        return fail(StatusCode::UNAUTHORIZED, "Sign in first");
    }
    // apps only open inside a selected project
    if let Some(u) = user.as_ref().filter(|_| path.starts_with("/artcraft/")) {
        if projects::active_id(&u.username).is_none() {
            return fail(StatusCode::FORBIDDEN, "Select a project first");
        }
    }
    Ok(Who { user, run })
}

// ---------------------------------------------------------------- session
async fn sign_in(req: Request) -> Reply {
    let b = body_json(req).await?;
    let (name, pw) = (js_str(&b["username"]), js_str(&b["password"]));
    let Some(u) = blocking(move || users::authenticate(&name, &pw)).await? else {
        tokio::time::sleep(Duration::from_millis(800)).await;
        return fail(StatusCode::UNAUTHORIZED, "Wrong username or password.");
    };
    users::mark_login(&u.username);
    // every session starts by choosing a project
    hub().set_active_project(&u.username, None)?;
    let me = json!({ "username": u.username, "role": u.role });
    Ok(with_cookie(Json(json!({ "ok": true, "me": me })).into_response(), &auth::set_cookie(&u.username)))
}
async fn sign_out() -> Response {
    with_cookie(Json(json!({ "ok": true })).into_response(), &auth::clear_cookie())
}
async fn ticket(Extension(who): Extension<Who>) -> Reply {
    ok(json!({ "ticket": auth::new_ticket(&me(who)?.username) }))
}
/// A path on this server, never another site.
fn local_path(p: &str) -> &str {
    let bad = !p.starts_with('/') || p[1..].starts_with(['/', '\\']) || p.chars().any(|c| c.is_control() || c == '\\');
    if bad { "/" } else { p }
}
async fn enter(uri: Uri) -> Reply {
    let q = query(&uri);
    let Some(user) = auth::use_ticket(arg(&q, "ticket")) else {
        return fail(StatusCode::UNAUTHORIZED, "This link expired. Open it again from the app.");
    };
    let to = match url::Url::parse("http://x").and_then(|b| b.join(local_path(arg(&q, "next")))) {
        Ok(u) if u.host_str() == Some("x") => u[url::Position::BeforePath..].to_string(),
        _ => "/".into(),
    };
    let mut r = StatusCode::FOUND.into_response();
    set(&mut r, header::LOCATION, &to);
    Ok(with_cookie(r, &auth::set_cookie(&user)))
}
async fn own_password(Extension(who): Extension<Who>, req: Request) -> Reply {
    let me = me(who)?.username;
    let b = body_json(req).await?;
    let (current, next, confirm) = (js_str(&b["current"]), js_str(&b["next"]), js_str(&b["confirm"]));
    let user = me.clone();
    blocking(move || {
        if users::authenticate(&user, &current).is_none() {
            return Err("Current password is wrong.".to_string());
        }
        if next != confirm {
            return Err("The new passwords don’t match.".into());
        }
        users::set_password(&user, &next)
    })
    .await??;
    // other sessions end; keep this one signed in
    let r = Json(json!({ "ok": "Password changed. Your other sessions were signed out." })).into_response();
    Ok(with_cookie(r, &auth::set_cookie(&me)))
}

// ---------------------------------------------------------------- the user's own browsers (crate::browser)
/// The extension signs in once with the user's password and keeps the key it gets.
async fn browser_pair(req: Request) -> Reply {
    let b = body_json(req).await?;
    let (name, pw) = (js_str(&b["username"]), js_str(&b["password"]));
    let Some(u) = blocking(move || users::authenticate(&name, &pw)).await? else {
        tokio::time::sleep(Duration::from_millis(800)).await;
        return fail(StatusCode::UNAUTHORIZED, "Wrong username or password.");
    };
    ok(json!({ "ok": true, "user": u.username, "key": auth::browser_token(&u.username) }))
}
async fn browser_connect(ws: axum::extract::ws::WebSocketUpgrade, uri: Uri, h: HeaderMap) -> Reply {
    let q = query(&uri);
    let Some(user) = auth::browser_user(arg(&q, "key")) else {
        return fail(StatusCode::UNAUTHORIZED, "Pair the browser again: its key is no longer valid.");
    };
    let (name, agent) = (arg(&q, "name").to_string(), head(&h, header::USER_AGENT).to_string());
    Ok(ws.max_message_size(64 << 20).on_upgrade(move |s| browser::serve(s, user, name, agent)))
}
/// `{browser?, method, params?, timeoutSec?}` from an agent (its run token) or the signed-in user.
async fn browser_call(Extension(who): Extension<Who>, req: Request) -> Reply {
    let user = match (&who.run, &who.user) {
        (Some(r), _) => r.user().to_string(),
        (None, Some(u)) => u.username.clone(),
        _ => return fail(StatusCode::UNAUTHORIZED, "Sign in first"),
    };
    let b = body_json(req).await?;
    let method = js_str(&b["method"]);
    if method.is_empty() {
        return fail(StatusCode::BAD_REQUEST, "method is missing");
    }
    let params = b.get("params").cloned().filter(Value::is_object).unwrap_or_else(|| json!({}));
    match browser::call(&user, &js_str(&b["browser"]), &method, params, b["timeoutSec"].as_u64()).await {
        Ok(v) => ok(v),
        Err(e) => fail(StatusCode::BAD_GATEWAY, e),
    }
}

// ---------------------------------------------------------------- state and live updates
async fn state(Extension(who): Extension<Who>) -> Reply {
    let user = me(who)?.username;
    ok(blocking(move || json!({ "state": hub().snapshot(&user), "apps": artcraft::app_status() })).await?)
}

/// Live updates for the signed-in user: their own chats plus global agent status.
async fn events(Extension(who): Extension<Who>) -> Reply {
    use tokio::sync::broadcast::error::RecvError;
    let user = me(who)?.username;
    let (tx, out) = tokio::sync::mpsc::channel::<Result<String, std::convert::Infallible>>(256);
    let full = |s: Value| format!("data: {}\n\n", json!({ "type": "state", "state": s }));
    tokio::spawn(async move {
        let (first, mut rx) = hub().open(&user);
        if tx.send(Ok(full(first))).await.is_err() {
            return;
        }
        let mut ping = tokio::time::interval(Duration::from_secs(20));
        ping.tick().await;
        // bursts of "changed" become one snapshot
        let mut due: Option<Instant> = None;
        let far = Instant::now() + Duration::from_secs(86_400 * 365);
        loop {
            let msg = tokio::select! {
                e = rx.recv() => match e {
                    Ok(e) if !e.is_for(&user) => continue,
                    Ok(e) => match e.ev {
                        Event::Changed => {
                            due.get_or_insert(Instant::now() + Duration::from_millis(60));
                            continue;
                        }
                        Event::Live(s) => format!("data: {s}\n\n"),
                    },
                    // too slow to follow: start over from the current state
                    Err(RecvError::Lagged(_)) => { due = Some(Instant::now()); continue }
                    Err(RecvError::Closed) => return,
                },
                _ = tokio::time::sleep_until(due.unwrap_or(far)), if due.is_some() => {
                    due = None;
                    if users::get(&user).is_none() {
                        return; // the account was deleted
                    }
                    let (queued, state) = hub().catch_up(&user, &mut rx);
                    let mut s: String = queued
                        .into_iter()
                        .filter(|e| e.is_for(&user))
                        .filter_map(|e| match e.ev { Event::Live(s) => Some(format!("data: {s}\n\n")), _ => None })
                        .collect();
                    s += &full(state);
                    s
                }
                _ = ping.tick() => ": ping\n\n".into(),
                _ = tx.closed() => return,
            };
            if tx.send(Ok(msg)).await.is_err() {
                return;
            }
        }
    });
    let body = Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(out));
    let h = [(header::CONTENT_TYPE, "text/event-stream"), (header::CACHE_CONTROL, "no-cache")];
    Ok((h, body).into_response())
}

// ---------------------------------------------------------------- actions
/// Agent setup and accounts on external services are shared by everyone: admins only.
const ADMIN_ACTIONS: &[&str] = &[
    "connect", "claudeLogin", "claudeLoginCode", "freebuffLogin", "apps", "connectors", "disconnect", "enable", "model",
    "order", "clearLimit", "secrets", "teamMode", "claudeAccountAdd", "claudeAccountRemove", "rename",
];

async fn action(Extension(who): Extension<Who>, req: Request) -> Reply {
    let b = body_json(req).await?;
    let action = js_str(&b["action"]);
    let s = |k: &str| js_str(&b[k]);

    // a running agent: only agent-to-agent messaging, scoped to the user it works for
    let Some(u) = who.user else {
        let Some(run) = who.run.filter(|_| INTERNAL_ACTIONS.contains(&action.as_str())) else {
            return fail(StatusCode::UNAUTHORIZED, "Sign in first");
        };
        return ok(match action.as_str() {
            "agents" => json!({ "agents": hub().list_for_agents(&run) }),
            "relay" => json!({ "job": hub().relay(&run, &s("to"), &s("text"))? }),
            "ask" => {
                hub().ask(&run, &b)?;
                json!({ "ok": true })
            }
            _ => hub().relay_result(&run, &s("job"))?,
        });
    };
    if ADMIN_ACTIONS.contains(&action.as_str()) && !u.admin() {
        return fail(StatusCode::FORBIDDEN, "Only an admin can change agent setup.");
    }
    let user = u.username.as_str();
    let (h, id) = (hub(), s("id"));
    let checked = |(ok, info): (bool, String)| json!({ "ok": ok, "info": info });
    match action.as_str() {
        "connect" => return ok(checked(h.connect(&id).await?)),
        "claudeLogin" => {
            let id = if id.is_empty() { "claude".to_string() } else { id };
            return ok(json!({ "url": login::start_claude(&id, b["mode"] == "console").await? }));
        }
        "claudeAccountAdd" => return ok(json!({ "id": h.add_claude_account()? })),
        "claudeAccountRemove" => h.remove_claude_account(&id)?,
        "rename" => h.rename_agent(&id, &s("name"))?,
        "claudeLoginCode" => return ok(checked(login::submit_claude_code(&s("code")).await?)),
        "freebuffLogin" => return ok(json!({ "url": login::start_freebuff(h.env()).await? })),
        "models" => return ok(json!({ "models": runners::list_models(&h.kind(&id)?, &h.env_for(&id)).await })),
        "apps" => h.set_apps(&b["apps"])?,
        "connectors" => h.set_connectors(&b["ids"])?,
        "disconnect" => {
            connectors::disconnect(&id)?;
            h.changed();
        }
        "enable" => h.set_enabled(&id, truthy(&b["enabled"]))?,
        "model" => h.set_model(&id, &s("model"))?,
        "teamMode" => h.set_team_mode(truthy(&b["on"]))?,
        "order" => h.set_order(&b["order"])?,
        "clearLimit" => h.clear_limit(&id)?,
        "secrets" => h.save_secrets(&b)?,
        "stop" => h.stop(user, &id)?,
        "stopAll" => h.stop_all(user, &id)?,
        "stopStep" => h.stop_step(user, &id, &s("step"))?,
        "reset" => h.reset_chat(user, &id)?,
        "answer" => h.answer(user, &id, &s("messageId"), &b["answers"])?,
        "send" => {
            let text = s("text").trim().to_string();
            // the chat belongs to the project the user has selected
            let Some(project) = projects::active(user) else {
                return fail(StatusCode::CONFLICT, "Select a project first");
            };
            if truthy(&b["projectId"]) && s("projectId") != project.id {
                return fail(StatusCode::CONFLICT, "The selected project changed. Check the project at the top and send again.");
            }
            let files = h.attachments(user, &b["files"], &project)?;
            if text.is_empty() && files.is_empty() {
                return fail(StatusCode::BAD_REQUEST, "Empty message");
            }
            let text = if text.is_empty() { "See the attached files." } else { &text };
            let how = match () {
                _ if truthy(&b["background"]) => Delivery::Background,
                _ if truthy(&b["force"]) => Delivery::Force,
                _ if truthy(&b["queue"]) => Delivery::Queue,
                _ => Delivery::Now,
            };
            let (id, queued) = h.send(user, text, files, project, &s("agentId"), how).or_else(|e| fail(StatusCode::CONFLICT, e))?;
            return ok(json!({ "ok": true, "agentId": id, "queued": queued }));
        }
        "queueSend" => h.queue_send(user, &id, &s("item"))?,
        "queueRemove" => {
            let q = h.queue_remove(user, &id, &s("item"))?;
            return ok(json!({ "ok": true, "text": q.text, "files": q.files }));
        }
        "background" => return ok(json!({ "ok": true, "agentId": h.to_background(user, &id)? })),
        "taskClose" => h.close_task(user, &id, false)?,
        "taskOpen" => h.close_task(user, &id, true)?,
        "chatOptions" => h.set_options(user, &id, &b)?,
        "commands" => {
            let (kind, dir, env) = h.command_place(user, &id)?;
            return ok(json!({ "commands": runners::list_commands(&kind, &dir, &env).await }));
        }
        "history" => {
            let (user, id) = (user.to_string(), id.clone());
            return ok(json!({ "chats": blocking(move || h.past_chats(&user, &id)).await?? }));
        }
        "historyOpen" => {
            let (user, id, chat) = (user.to_string(), id.clone(), s("chat"));
            blocking(move || h.open_past(&user, &id, &chat)).await??;
        }
        "historyDelete" => h.delete_past(user, &id, &s("chat"))?,
        // ------------------------------------------------------------ project sandboxes
        "projectCreate" => {
            let p = projects::create(user, &s("name"), &s("description"), &s("repoUrl"), &s("branch")).await?;
            h.set_active_project(user, Some(&p.id))?;
            return ok(json!({ "project": p, "state": h.snapshot(user) }));
        }
        "projectRename" => {
            let opt = |k: &str| (!b[k].is_null()).then(|| s(k));
            let p = projects::update(user, &id, opt("name"), opt("description"))?;
            h.refresh(user);
            return ok(json!({ "project": p }));
        }
        "projectSetActive" => {
            h.set_active_project(user, Some(&id))?;
            // the page moves on right away, without waiting for the live update
            return ok(json!({ "ok": true, "state": h.snapshot(user) }));
        }
        "projectDelete" => h.delete_project(user, &id).await?,
        "projectStatus" => return ok(json!({ "status": projects::git_status(user, &id).await? })),
        "projectLog" => return ok(json!({ "commits": projects::git_log(user, &id).await? })),
        "projectDiff" => return ok(projects::git_diff(user, &id, truthy(&b["staged"])).await?),
        "projectCommit" | "projectCheckout" | "projectPull" => {
            let r = match action.as_str() {
                "projectCommit" => projects::git_commit(user, &id, &s("message")).await?,
                "projectCheckout" => projects::git_checkout(user, &id, &s("branch"), truthy(&b["create"])).await?,
                _ => projects::git_pull(user, &id).await?,
            };
            h.refresh(user);
            return ok(r);
        }
        _ => return fail(StatusCode::BAD_REQUEST, "Unknown action"),
    }
    ok(json!({ "ok": true }))
}

// ---------------------------------------------------------------- files
/// Only the selected project's files can be opened over HTTP.
fn only_me(q: &HashMap<String, String>) -> Result<(), Fail> {
    match arg(q, "root") {
        "" | "me" => Ok(()),
        _ => fail(StatusCode::FORBIDDEN, "Only project files can be opened"),
    }
}

async fn list_files(Extension(who): Extension<Who>, uri: Uri) -> Reply {
    let u = me(who)?;
    let q = query(&uri);
    only_me(&q)?;
    let v = blocking(move || -> Res<Value> {
        let who = projects::viewer(&u, None)?;
        let exts: Vec<String> = arg(&q, "find").split(',').filter(|e| !e.is_empty()).map(Into::into).collect();
        if !exts.is_empty() {
            return Ok(json!({ "root": "me", "files": files::find("me", &exts, &who)? }));
        }
        if let Some(text) = q.get("search") {
            return Ok(json!({ "root": "me", "files": files::search("me", text, &who)? }));
        }
        let path = arg(&q, "path");
        Ok(json!({ "root": "me", "path": path, "base": format!("/users/{}", u.username), "entries": files::list("me", path, &who)? }))
    });
    ok(v.await??)
}

/// Delete a file or a whole folder of the project.
async fn delete_file(Extension(who): Extension<Who>, uri: Uri) -> Reply {
    let u = me(who)?;
    let q = query(&uri);
    only_me(&q)?;
    let v = blocking(move || -> Res<()> {
        let who = projects::viewer(&u, q.get("project").map(String::as_str))?;
        files::remove("me", arg(&q, "path"), &who)
    });
    v.await??;
    ok(json!({ "ok": true }))
}

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}
fn raw_type(p: &Path) -> Option<&'static str> {
    Some(match ext(p).as_str() {
        // html and scripts are shown as text, never as active content
        "txt" | "md" | "log" | "csv" | "html" | "js" | "ts" | "py" => "text/plain; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "pdf" => "application/pdf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => return None,
    })
}

/// One byte range of a file of `size` bytes. None: send everything; Err: not satisfiable.
fn parse_range(h: &str, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some((a, b)) = h.strip_prefix("bytes=").filter(|r| !r.contains(',')).and_then(|r| r.trim().split_once('-')) else {
        return Ok(None);
    };
    let num = |s: &str| if s.is_empty() { Some(None) } else { s.parse::<u64>().ok().map(Some) };
    let (from, to) = match (num(a), num(b)) {
        (Some(Some(a)), Some(Some(b))) if b < a => return Ok(None),
        (Some(Some(a)), Some(b)) => (a, b.unwrap_or(u64::MAX).min(size.saturating_sub(1))),
        (Some(None), Some(Some(n))) => (if n == 0 { size } else { size.saturating_sub(n) }, size.saturating_sub(1)),
        _ => return Ok(None),
    };
    if from >= size { Err(()) } else { Ok(Some((from, to))) }
}

/// The picture of what one of the user's agents is rendering or encoding right now (monitor.rs).
async fn preview(Extension(who): Extension<Who>, uri: Uri) -> Reply {
    let u = me(who)?;
    let pid = arg(&query(&uri), "pid").parse::<u32>().unwrap_or(0);
    let Some(file) = crate::monitor::preview_file(pid, &u.username) else { return fail(StatusCode::NOT_FOUND, "Not found") };
    let Ok(bytes) = tokio::fs::read(&file).await else { return fail(StatusCode::NOT_FOUND, "Not found") };
    let mut r = (StatusCode::OK, bytes).into_response();
    set(&mut r, header::CONTENT_TYPE, raw_type(&file).unwrap_or("image/jpeg"));
    set(&mut r, header::CACHE_CONTROL, "no-store");
    Ok(r)
}

async fn read_file(Extension(who): Extension<Who>, uri: Uri, headers: HeaderMap) -> Reply {
    let u = me(who)?;
    let q = query(&uri);
    only_me(&q)?;
    let full = files::safe_path("me", arg(&q, "path"), &projects::viewer(&u, None)?)?;
    let size = match tokio::fs::metadata(&full).await {
        Ok(m) if m.is_file() => m.len(),
        _ => return fail(StatusCode::NOT_FOUND, "Not found"),
    };
    let kind = raw_type(&full);
    let name = full.file_name().map(|n| encode_component(&n.to_string_lossy())).unwrap_or_default();
    let how = if q.contains_key("download") || kind.is_none() { "attachment" } else { "inline" };
    // no validators are sent, so a conditional range can't be honoured
    let range = if headers.contains_key(header::IF_RANGE) { "" } else { head(&headers, header::RANGE) };
    let Ok(range) = parse_range(range, size) else {
        let mut r = Fail(StatusCode::RANGE_NOT_SATISFIABLE, "Range not satisfiable".into()).into_response();
        set(&mut r, header::CONTENT_RANGE, &format!("bytes */{size}"));
        return Ok(r);
    };
    let mut f = tokio::fs::File::open(&full).await.map_err(io)?;
    let (status, from, len) = match range {
        Some((a, b)) => (StatusCode::PARTIAL_CONTENT, a, b - a + 1),
        None => (StatusCode::OK, 0, size),
    };
    if from > 0 {
        f.seek(std::io::SeekFrom::Start(from)).await.map_err(io)?;
    }
    let body = Body::from_stream(tokio_util::io::ReaderStream::with_capacity(f.take(len), 64 * 1024));
    let mut r = (status, body).into_response();
    set(&mut r, header::CONTENT_TYPE, kind.unwrap_or("application/octet-stream"));
    set(&mut r, header::CONTENT_LENGTH, &len.to_string());
    set(&mut r, header::ACCEPT_RANGES, "bytes");
    if range.is_some() {
        set(&mut r, header::CONTENT_RANGE, &format!("bytes {from}-{}/{size}", from + len - 1));
    }
    // svg/html are never rendered as active content from here
    set(&mut r, header::CONTENT_SECURITY_POLICY, "default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; sandbox");
    set(&mut r, header::CONTENT_DISPOSITION, &format!("{how}; filename*=UTF-8''{name}"));
    Ok(r)
}

/// Removes an unfinished upload, also when the client goes away.
struct Partial(Option<PathBuf>);
impl Drop for Partial {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Write a file into the project (app saves, uploads, chat attachments).
async fn write_file(Extension(who): Extension<Who>, uri: Uri, req: Request) -> Reply {
    let u = me(who)?;
    let q = query(&uri);
    if !matches!(arg(&q, "root"), "" | "me") {
        return fail(StatusCode::FORBIDDEN, "Only project files can be written");
    }
    // uploads name their project, so they finish even if the user switches meanwhile
    let who = projects::viewer(&u, q.get("project").map(String::as_str))?;
    let full = files::safe_path("me", arg(&q, "path"), &who)?;
    let (Some(name), Some(dir), false) = (full.file_name(), full.parent(), full.is_dir()) else {
        return fail(StatusCode::BAD_REQUEST, "Missing file");
    };
    let limit = cfg().body_limit;
    let too_big = || fail(StatusCode::PAYLOAD_TOO_LARGE, format!("The file is larger than the {} MB limit", limit >> 20));
    if head(req.headers(), header::CONTENT_LENGTH).parse::<u64>().is_ok_and(|n| n > limit) {
        return too_big();
    }
    tokio::fs::create_dir_all(dir).await.map_err(io)?;
    let mut part = name.to_owned();
    part.push(format!(".part-{}", now_ms()));
    let tmp = dir.join(part);
    let mut f = tokio::fs::File::create(&tmp).await.map_err(io)?;
    let mut guard = Partial(Some(tmp.clone()));
    let mut size = 0u64;
    let mut body = req.into_body().into_data_stream();
    while let Some(chunk) = body.next().await {
        let chunk = chunk.or_else(|e| fail(StatusCode::BAD_REQUEST, format!("Upload interrupted: {e}")))?;
        size += chunk.len() as u64;
        if size > limit {
            return too_big();
        }
        f.write_all(&chunk).await.map_err(io)?;
    }
    f.flush().await.map_err(io)?;
    drop(f);
    tokio::fs::rename(&tmp, &full).await.map_err(io)?;
    guard.0 = None;
    ok(json!({ "ok": true, "size": size }))
}

// ---------------------------------------------------------------- users
async fn list_users(Extension(who): Extension<Who>) -> Reply {
    admin(who)?;
    let list = blocking(|| {
        users::list()
            .into_iter()
            .map(|u| {
                let (bytes, files) = files::folder_size(&u.username);
                let mut v = json!(u);
                v["messages"] = hub().chat_stats(&u.username).into();
                v["storage"] = json!({ "bytes": bytes, "files": files });
                v
            })
            .collect::<Value>()
    });
    ok(json!({ "users": list.await? }))
}
async fn edit_users(Extension(who): Extension<Who>, req: Request) -> Reply {
    let me = admin(who)?.username;
    let b = body_json(req).await?;
    let (name, pw) = (js_str(&b["username"]), js_str(&b["password"]));
    let role = if b["role"] == "admin" { "admin" } else { "user" };
    let op = js_str(&b["op"]);
    let msg = blocking(move || -> Res<String> {
        match op.as_str() {
            "create" => {
                users::create(&name, &pw, role)?;
                Ok(format!("Created {}.", name.trim().to_lowercase()))
            }
            "password" => {
                users::set_password(&name, &pw)?;
                Ok(format!("Password changed for {name}; their other sessions were signed out."))
            }
            "role" if name == me => Err("You can’t change your own role.".into()),
            "role" => {
                users::set_role(&name, role)?;
                Ok(format!("{name} is now {role}."))
            }
            "delete" if name == me => Err("You can’t delete your own account.".into()),
            "delete" => {
                users::delete(&name)?;
                hub().forget_user(&name);
                hub().refresh(&name); // ends their live streams
                Ok(format!("Deleted {name}. Their files stay in /users/{name} (visible to admins)."))
            }
            _ => Err("Unknown operation".into()),
        }
    });
    ok(json!({ "ok": msg.await?? }))
}

// ---------------------------------------------------------------- online services (pages in the user's browser)
fn page(status: StatusCode, title: &str, body: &str) -> Response {
    let esc = |s: &str| s.chars().map(|c| if "&<>\"'".contains(c) { format!("&#{};", c as u32) } else { c.to_string() }).collect::<String>();
    let good = status.is_success();
    let color = if good { "#8fb3ff" } else { "#ff8a8a" };
    let close = if good { "setTimeout(()=>window.close(),1200)" } else { "" };
    let (title, body) = (esc(title), esc(body));
    let html = format!(
        r#"<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title}</title>
<style>body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#1b1b1b;color:#ededed;font:14px/1.5 Inter,system-ui,sans-serif}}
main{{background:#2a2a2a;border:1px solid #3a3a3a;border-radius:6px;padding:24px 28px;max-width:420px}}
h1{{font-size:16px;margin:0 0 8px;color:{color}}}p{{margin:0;color:#b5b5b5}}</style>
<main><h1>{title}</h1><p>{body}</p></main>
<script>try{{window.opener&&window.opener.postMessage({{type:'agent-hub:connector',ok:{good}}},location.origin);{close}}}catch(e){{}}</script>"#
    );
    (status, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], html).into_response()
}
const ADMIN_ONLY: &str = "Only an admin can connect online services.";

/// Opens the provider's sign-in page (OAuth with PKCE; the hub registers itself as the client).
async fn connector_start(Extension(who): Extension<Who>, uri: Uri, headers: HeaderMap) -> Response {
    if !who.user.is_some_and(|u| u.admin()) {
        return (StatusCode::FORBIDDEN, ADMIN_ONLY).into_response();
    }
    let origin = cfg().origin.clone().unwrap_or_else(|| format!("http://{}", head(&headers, header::HOST)));
    match connectors::start_login(arg(&query(&uri), "id"), &origin).await {
        Err(e) => page(StatusCode::BAD_GATEWAY, "Could not connect", &e),
        Ok(url) => {
            let mut r = StatusCode::FOUND.into_response();
            set(&mut r, header::LOCATION, &url);
            set(&mut r, header::CACHE_CONTROL, "no-store");
            r
        }
    }
}
async fn connector_callback(Extension(who): Extension<Who>, uri: Uri) -> Response {
    if !who.user.is_some_and(|u| u.admin()) {
        return (StatusCode::FORBIDDEN, ADMIN_ONLY).into_response();
    }
    let q = query(&uri);
    let err = arg(&q, "error");
    if !err.is_empty() {
        let d = arg(&q, "error_description");
        return page(StatusCode::BAD_REQUEST, "Sign-in cancelled", if d.is_empty() { err } else { d });
    }
    match connectors::finish_login(arg(&q, "state"), arg(&q, "code")).await {
        Err(e) => page(StatusCode::BAD_REQUEST, "Could not connect", &e),
        Ok(id) => {
            hub().changed();
            let name = CONNECTORS.iter().find(|c| c.id == id).map_or(id.as_str(), |c| c.name);
            page(StatusCode::OK, &format!("Connected to {name}"), "Agents you allow can now use it. This tab closes by itself.")
        }
    }
}

// ---------------------------------------------------------------- ArtCraft apps
fn web_type(p: &Path) -> &'static str {
    match ext(p).as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "wasm" => "application/wasm",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "jpg" => "image/jpeg",
        "webp" => "image/webp",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff2" => "font/woff2",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

async fn web_app(UrlPath(rest): UrlPath<String>, uri: Uri, headers: HeaderMap) -> Reply {
    static SNIPPET: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[^/]+/(snippets/.+)$").unwrap());
    let (id, path) = rest.split_once('/').unwrap_or((&rest, ""));
    let Some(app) = artcraft::by_id(id).filter(|a| a.web) else {
        return fail(StatusCode::NOT_FOUND, "No web build for this app");
    };
    // relative asset URLs inside each app need /artcraft/<app>/ to keep its slash
    if !rest.contains('/') {
        let mut r = StatusCode::PERMANENT_REDIRECT.into_response();
        let q = uri.query().map(|q| format!("?{q}")).unwrap_or_default();
        set(&mut r, header::LOCATION, &format!("/artcraft/{}/{q}", app.id));
        return Ok(r);
    }
    let base = artcraft::web_dir(app.id);
    let at = |p: &str| {
        let f = resolve(&base, format!("./{p}"));
        if f.starts_with(&base) && f != base && !p.contains('\0') { Ok(f) } else { fail(StatusCode::BAD_REQUEST, "Bad path") }
    };
    let size = |f: PathBuf| async move { tokio::fs::metadata(f).await.ok().filter(|m| m.is_file()).map(|m| m.len()) };
    let mut full = at(if path.is_empty() { "index.html" } else { path })?;
    // PhotoCraft's split build loads app/photocraft-web.js, which imports ./snippets/… relative to
    // app/, but the release ships snippets/ only at the top level: serve those from there.
    if let (false, Some(m)) = (full.exists(), SNIPPET.captures(path)) {
        full = at(&m[1])?;
    }
    let Some(mut len) = size(full.clone()).await else { return fail(StatusCode::NOT_FOUND, "Not found") };
    let accept = head(&headers, header::ACCEPT_ENCODING);
    let (mut file, mut encoding) = (full.clone(), None);
    for (enc, suffix) in [("br", ".br"), ("gzip", ".gz")] {
        let mut packed = full.clone().into_os_string();
        packed.push(suffix);
        if let (true, Some(n)) = (accept.contains(enc), size(packed.clone().into()).await) {
            (file, encoding, len) = (packed.into(), Some(enc), n);
            break;
        }
    }
    let f = tokio::fs::File::open(&file).await.map_err(io)?;
    let mut r = Body::from_stream(tokio_util::io::ReaderStream::with_capacity(f, 64 * 1024)).into_response();
    set(&mut r, header::CONTENT_TYPE, web_type(&full));
    set(&mut r, header::CONTENT_LENGTH, &len.to_string());
    let cache = if ext(&full) == "html" { "no-cache" } else { "public, max-age=31536000, immutable" };
    set(&mut r, header::CACHE_CONTROL, cache);
    set(&mut r, HeaderName::from_static("cross-origin-opener-policy"), "same-origin");
    set(&mut r, header::VARY, "accept-encoding");
    if let Some(e) = encoding {
        set(&mut r, header::CONTENT_ENCODING, e);
    }
    Ok(r)
}

/// The app's 128px icon from its Linux release (works for apps without a web build too).
async fn app_icon(UrlPath(id): UrlPath<String>) -> Reply {
    let Some(app) = artcraft::by_id(&id) else { return fail(StatusCode::NOT_FOUND, "Unknown app") };
    let Ok(png) = tokio::fs::read(artcraft::icon_path(app.id)).await else { return fail(StatusCode::NOT_FOUND, "No icon") };
    Ok(([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "public, max-age=86400")], png).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("", 10), Ok(None));
        assert_eq!(parse_range("bytes=2-4", 10), Ok(Some((2, 4))));
        assert_eq!(parse_range("bytes=2-", 10), Ok(Some((2, 9))));
        assert_eq!(parse_range("bytes=0-99", 10), Ok(Some((0, 9))));
        assert_eq!(parse_range("bytes=-3", 10), Ok(Some((7, 9))));
        assert_eq!(parse_range("bytes=-30", 10), Ok(Some((0, 9))));
        assert_eq!(parse_range("bytes=10-", 10), Err(()));
        assert_eq!(parse_range("bytes=-0", 10), Err(()));
        assert_eq!(parse_range("bytes=0-", 0), Err(()));
        assert_eq!(parse_range("bytes=1-2,4-5", 10), Ok(None));
        assert_eq!(parse_range("bytes=5-2", 10), Ok(None));
        assert_eq!(parse_range("bytes=x-2", 10), Ok(None));
    }

    #[test]
    fn only_local_redirects() {
        assert_eq!(local_path("/artcraft/wordcraft/?a=b"), "/artcraft/wordcraft/?a=b");
        for bad in ["", "https://evil.example", "//evil.example", "/\\evil.example", "/a\nb", "/\t/evil.example", "javascript:1"] {
            assert_eq!(local_path(bad), "/", "{bad:?}");
        }
    }
}
