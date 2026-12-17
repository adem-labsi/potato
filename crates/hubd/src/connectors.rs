//! Remote MCP connectors (OpenArt, Magnific): the hub is the OAuth client.
//! Discovery (RFC 9728 → RFC 8414/OIDC), dynamic client registration (RFC 7591), PKCE (S256), resource
//! indicators (RFC 8707). Tokens live in DATA_DIR/connectors.json (0600) and are refreshed before a run.
use crate::config::cfg;
use crate::connectors_list::{Connector, CONNECTORS};
use crate::js::*;
use regex::Regex;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use url::Url;

#[derive(Clone)]
struct Meta {
    resource: String,
    scopes: Vec<String>,
    authorization: String,
    token: String,
    registration: Option<String>,
}
struct Pending {
    id: String,
    verifier: String,
    redirect: String,
    at: i64,
}
static PENDING: LazyLock<Mutex<HashMap<String, Pending>>> = LazyLock::new(Default::default);
static META: LazyLock<Mutex<HashMap<String, Meta>>> = LazyLock::new(Default::default);
static HTTP: LazyLock<reqwest::Client> =
    LazyLock::new(|| reqwest::Client::builder().timeout(Duration::from_secs(20)).build().expect("TLS setup"));
/// guards read-modify-write of the file
static FILE: Mutex<()> = Mutex::new(());

fn read() -> Value {
    std::fs::read_to_string(cfg().data.join("connectors.json"))
        .ok()
        .and_then(|s| parse_json::<Value>(&s))
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({ "clients": {}, "tokens": {} }))
}
fn load() -> Value {
    let _g = lock(&FILE);
    read()
}
fn edit(f: impl FnOnce(&mut Value)) -> Res<()> {
    let _g = lock(&FILE);
    let mut v = read();
    f(&mut v);
    write_atomic(&cfg().data.join("connectors.json"), &pretty(&v), 0o600).map_err(|e| format!("Could not save the connection: {e}"))
}

fn connector(id: &str) -> Res<&'static Connector> {
    CONNECTORS.iter().find(|c| c.id == id).ok_or_else(|| format!("Unknown connector {id}"))
}

async fn json_req(req: reqwest::RequestBuilder) -> Res<Value> {
    let res = req.send().await.map_err(|e| e.without_url().to_string())?;
    let (status, host) = (res.status(), res.url().host_str().unwrap_or("").to_string());
    let text = res.text().await.map_err(|e| e.to_string())?;
    let body: Value = parse_json(&text).unwrap_or(Value::Null);
    if !status.is_success() {
        let m = [&body["error_description"], &body["error"]].into_iter().find(|v| truthy(v)).map(js_str);
        return Err(format!("{host}: {} {}", status.as_u16(), m.unwrap_or_else(|| head16(&text, 200).into())));
    }
    Ok(body)
}

/// Find the authorization server for the MCP endpoint (from its 401 challenge or well-known paths).
async fn discover(id: &str) -> Res<Meta> {
    static RM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"resource_metadata="([^"]+)""#).unwrap());
    if let Some(m) = lock(&META).get(id) {
        return Ok(m.clone());
    }
    let c = connector(id)?;
    let probe = HTTP
        .post(c.url)
        .header("accept", "application/json, text/event-stream")
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }))
        .send()
        .await
        .ok();
    let hinted = probe
        .as_ref()
        .and_then(|r| r.headers().get("www-authenticate")?.to_str().ok())
        .and_then(|h| RM.captures(h).map(|m| m[1].to_string()));
    let at = |u: &Url, name: &str| {
        let path = if u.path() == "/" { "" } else { u.path() };
        format!("{}/.well-known/{name}{path}", u.origin().ascii_serialization())
    };
    let u = Url::parse(c.url).map_err(|e| e.to_string())?;
    let root = format!("{}/.well-known/oauth-protected-resource", u.origin().ascii_serialization());
    let mut prm = Value::Null;
    for url in hinted.into_iter().chain([at(&u, "oauth-protected-resource"), root]) {
        prm = json_req(HTTP.get(url)).await.unwrap_or(Value::Null);
        if prm["authorization_servers"][0].is_string() {
            break;
        }
    }
    let issuer = prm["authorization_servers"][0].as_str().ok_or_else(|| format!("{}: no OAuth metadata found", c.name))?;
    let issuer = issuer.strip_suffix('/').unwrap_or(issuer);
    let iu = Url::parse(issuer).map_err(|e| e.to_string())?;
    let mut server = Value::Null;
    for url in [at(&iu, "oauth-authorization-server"), format!("{issuer}/.well-known/openid-configuration"), at(&iu, "openid-configuration")] {
        server = json_req(HTTP.get(url)).await.unwrap_or(Value::Null);
        if server["authorization_endpoint"].is_string() && server["token_endpoint"].is_string() {
            break;
        }
    }
    let (Some(authorization), Some(token)) = (server["authorization_endpoint"].as_str(), server["token_endpoint"].as_str()) else {
        return Err(format!("{}: authorization server metadata not found", c.name));
    };
    let meta = Meta {
        resource: prm["resource"].as_str().filter(|s| !s.is_empty()).unwrap_or(c.url).into(),
        scopes: prm["scopes_supported"].as_array().into_iter().flatten().map(js_str).collect(),
        authorization: authorization.into(),
        token: token.into(),
        registration: server["registration_endpoint"].as_str().map(Into::into),
    };
    lock(&META).insert(id.into(), meta.clone());
    Ok(meta)
}

async fn client_for(id: &str, meta: &Meta, redirect: &str) -> Res<Value> {
    let key = format!("{id}|{redirect}");
    let known = load()["clients"][&key].clone();
    if known.is_object() {
        return Ok(known);
    }
    let reg = meta.registration.as_ref().ok_or_else(|| {
        format!("{} does not support dynamic client registration", CONNECTORS.iter().find(|c| c.id == id).map_or(id, |c| c.name))
    })?;
    let r = json_req(HTTP.post(reg).json(&json!({
        "client_name": "Agent Hub",
        "redirect_uris": [redirect],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
        "application_type": "web",
    })))
    .await?;
    let mut client = json!({ "client_id": r["client_id"], "redirect_uri": redirect });
    if r["client_secret"].is_string() {
        client["client_secret"] = r["client_secret"].clone();
    }
    edit(|s| s["clients"][&key] = client.clone())?;
    Ok(client)
}

/// Begin the browser login; returns the provider URL to open.
pub async fn start_login(id: &str, origin: &str) -> Res<String> {
    let redirect = format!("{origin}/api/connectors/callback");
    let meta = discover(id).await?;
    let client = client_for(id, &meta, &redirect).await?;
    let verifier = b64url(&random::<32>());
    let state = b64url(&random::<16>());
    {
        let mut p = lock(&PENDING);
        p.retain(|_, v| now_ms() - v.at <= 15 * 60_000);
        p.insert(state.clone(), Pending { id: id.into(), verifier: verifier.clone(), redirect: redirect.clone(), at: now_ms() });
    }
    let mut url = Url::parse(&meta.authorization).map_err(|e| e.to_string())?;
    url.set_query(None);
    {
        let mut q = url.query_pairs_mut();
        q.append_pair("response_type", "code")
            .append_pair("client_id", &js_str(&client["client_id"]))
            .append_pair("redirect_uri", &redirect)
            .append_pair("state", &state)
            .append_pair("code_challenge", &b64url(&Sha256::digest(verifier.as_bytes())))
            .append_pair("code_challenge_method", "S256")
            .append_pair("resource", &meta.resource);
        if !meta.scopes.is_empty() {
            q.append_pair("scope", &meta.scopes.join(" "));
        }
    }
    Ok(url.into())
}

async fn token_request(id: &str, meta: &Meta, client: &Value, params: &[(&str, &str)]) -> Res<Value> {
    let cid = js_str(&client["client_id"]);
    let secret = js_str(&client["client_secret"]);
    let mut form = vec![("client_id", cid.as_str()), ("resource", meta.resource.as_str())];
    form.extend_from_slice(params);
    if !secret.is_empty() {
        form.push(("client_secret", &secret));
    }
    let t = json_req(HTTP.post(&meta.token).header("accept", "application/json").form(&form)).await?;
    if !truthy(&t["access_token"]) {
        return Err(format!("{}: no access token returned", connector(id)?.name));
    }
    Ok(t)
}

fn expiry(t: &Value) -> Value {
    let secs = t["expires_in"].as_f64().or_else(|| t["expires_in"].as_str()?.parse().ok()).filter(|x| *x > 0.0);
    secs.map_or(Value::Null, |s| (now_ms() + (s * 1000.0) as i64).into())
}

/// Finish the login from the provider redirect.
pub async fn finish_login(state: &str, code: &str) -> Res<String> {
    let p = lock(&PENDING).remove(state).ok_or("This sign-in link expired. Start again from the hub.")?;
    let meta = discover(&p.id).await?;
    let client = client_for(&p.id, &meta, &p.redirect).await?;
    let params = [("grant_type", "authorization_code"), ("code", code), ("redirect_uri", &p.redirect), ("code_verifier", &p.verifier)];
    let t = token_request(&p.id, &meta, &client, &params).await?;
    let mut rec = json!({
        "access_token": t["access_token"],
        "expires_at": expiry(&t),
        "connected_at": now_ms(),
        "client": format!("{}|{}", p.id, p.redirect),
    });
    for k in ["refresh_token", "scope"] {
        if !t[k].is_null() {
            rec[k] = t[k].clone();
        }
    }
    edit(|s| s["tokens"][&p.id] = rec)?;
    Ok(p.id)
}

/// A valid access token, refreshed if it is about to expire; None when not connected.
async fn access_token(id: &str) -> Option<String> {
    let store = load();
    let t = &store["tokens"][id];
    let access = t["access_token"].as_str()?.to_string();
    let exp = t["expires_at"].as_f64().map_or(0, |x| x as i64);
    if exp == 0 || exp - now_ms() > 120_000 {
        return Some(access);
    }
    let fallback = (exp > now_ms()).then_some(access);
    let client = &store["clients"][js_str(&t["client"])];
    let Some(refresh) = t["refresh_token"].as_str().filter(|_| client.is_object()) else { return fallback };
    let fresh = async {
        let meta = discover(id).await?;
        token_request(id, &meta, client, &[("grant_type", "refresh_token"), ("refresh_token", refresh)]).await
    };
    match fresh.await {
        Ok(r) => {
            let saved = edit(|s| {
                // disconnected while we were refreshing: leave it that way
                if let Some(t) = s["tokens"].get_mut(id) {
                    t["access_token"] = r["access_token"].clone();
                    t["expires_at"] = expiry(&r);
                    if truthy(&r["refresh_token"]) {
                        t["refresh_token"] = r["refresh_token"].clone();
                    }
                }
            });
            if let Err(e) = saved {
                eprintln!("{e}");
            }
            Some(js_str(&r["access_token"]))
        }
        Err(e) => {
            eprintln!("refresh failed for {id}: {e}");
            fallback
        }
    }
}

pub fn disconnect(id: &str) -> Res<()> {
    edit(|s| {
        if let Some(t) = s["tokens"].as_object_mut() {
            t.shift_remove(id);
        }
    })
}

/// (connector, connected, connectedAt)
pub fn status() -> Vec<(&'static Connector, bool, Value)> {
    let store = load();
    CONNECTORS
        .iter()
        .map(|c| {
            let t = &store["tokens"][c.id];
            let exp = t["expires_at"].as_f64().unwrap_or(0.0) as i64;
            let expired = exp != 0 && exp < now_ms() && !truthy(&t["refresh_token"]);
            (c, t.is_object() && !expired, t["connected_at"].clone())
        })
        .collect()
}
pub fn status_json() -> Value {
    status()
        .into_iter()
        .map(|(c, on, at)| json!({ "id": c.id, "name": c.name, "url": c.url, "site": c.site, "purpose": c.purpose, "connected": on, "connectedAt": at }))
        .collect()
}

/// Tokens for the given connectors (connected ones only).
pub async fn tokens_for(ids: &[String]) -> Vec<crate::artcraft::Remote> {
    let mut out = vec![];
    for c in CONNECTORS.iter().filter(|c| ids.iter().any(|i| i == c.id)) {
        if let Some(token) = access_token(c.id).await {
            out.push(crate::artcraft::Remote { id: c.id, url: c.url, token });
        }
    }
    out
}
