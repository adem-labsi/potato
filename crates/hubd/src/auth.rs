//! Session cookies (`user.expiry.signature`, the signature also covers the user's session version) and
//! one-time tickets that carry a session into a web view or browser.
use crate::config::{cfg, var};
use crate::js::*;
use crate::users::{self, PublicUser};
use hmac::{Hmac, Mac};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

pub const COOKIE: &str = "hub_session";
/// Actions a running agent may call with its per-run token (agent-to-agent messaging).
pub const INTERNAL_ACTIONS: &[&str] = &["agents", "relay", "relayResult", "ask"];

static KEY: LazyLock<String> = LazyLock::new(|| {
    if let Some(s) = var("HUB_SECRET") {
        return s;
    }
    let f = cfg().data.join("session-secret");
    if let Some(s) = std::fs::read_to_string(&f).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        return s;
    }
    let s = hex(&random::<32>());
    if let Err(e) = write_atomic(&f, s.as_bytes(), 0o600) {
        eprintln!("[agent-hub] session secret not saved (everyone signs in again after a restart): {e}");
    }
    s
});

fn sign_with(key: &str, v: &str) -> String {
    let mut m = Hmac::<sha2::Sha256>::new_from_slice(key.as_bytes()).expect("any key length");
    m.update(v.as_bytes());
    b64url(&m.finalize().into_bytes())
}

pub fn new_session(username: &str) -> String {
    let body = format!("{username}.{}", now_ms() + cfg().session_ms);
    let sig = sign_with(&KEY, &format!("{body}.{}", users::session_version(username)));
    format!("{body}.{sig}")
}

pub fn session_user(v: &str) -> Option<PublicUser> {
    let p: Vec<&str> = v.split('.').collect();
    let [user, exp, mac] = p[..] else { return None };
    if exp.parse::<i64>().ok()? <= now_ms() {
        return None;
    }
    let want = sign_with(&KEY, &format!("{user}.{exp}.{}", users::session_version(user)));
    ct_eq(mac.as_bytes(), want.as_bytes()).then(|| users::get(user)).flatten()
}

pub fn set_cookie(username: &str) -> String {
    format!(
        "{COOKIE}={}; Max-Age={}; Path=/; HttpOnly; SameSite=Lax{}",
        new_session(username),
        cfg().session_ms / 1000,
        if cfg().secure() { "; Secure" } else { "" }
    )
}
pub fn clear_cookie() -> String {
    format!("{COOKIE}=; Max-Age=0; Path=/; HttpOnly; SameSite=Lax{}", if cfg().secure() { "; Secure" } else { "" })
}

/// A paired browser's key: `user.signature`. It has no expiry; changing the password ends it, like sessions.
pub fn browser_token(username: &str) -> String {
    format!("{username}.{}", sign_with(&KEY, &format!("browser.{username}.{}", users::session_version(username))))
}
pub fn browser_user(t: &str) -> Option<String> {
    let (user, mac) = t.rsplit_once('.')?;
    let want = sign_with(&KEY, &format!("browser.{user}.{}", users::session_version(user)));
    (ct_eq(mac.as_bytes(), want.as_bytes()) && users::get(user).is_some()).then(|| user.to_string())
}

const TICKET_MS: i64 = 60_000;
/// ticket → (user, their session version, created)
static TICKETS: LazyLock<Mutex<HashMap<String, (String, i64, i64)>>> = LazyLock::new(Default::default);

pub fn new_ticket(username: &str) -> String {
    let t = b64url(&random::<32>());
    let now = now_ms();
    let mut m = lock(&TICKETS);
    m.retain(|_, v| now - v.2 < TICKET_MS);
    m.insert(t.clone(), (username.into(), users::session_version(username), now));
    t
}
pub fn use_ticket(t: &str) -> Option<String> {
    let (user, version, at) = lock(&TICKETS).remove(t)?;
    (now_ms() - at < TICKET_MS && users::session_version(&user) == version).then_some(user)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies() {
        // made by the former Node server's sign() with this secret
        assert_eq!(sign_with("0123456789abcdef", "admin.1790000000000.3"), "jzNJb-erUreRp-DXQJ0MlqW2-eaiLakn9f-F_JHD8Zo");

        crate::config::test_env();
        let c = new_session("admin");
        assert_eq!(session_user(&c).unwrap().username, "admin");
        assert!(session_user(&c.replacen("admin", "other", 1)).is_none());
        assert!(session_user(&format!("{c}x")).is_none());
        assert!(session_user("admin.1.abc").is_none());
    }

    #[test]
    fn tickets_work_once() {
        crate::config::test_env();
        let t = new_ticket("admin");
        assert_eq!(use_ticket(&t).as_deref(), Some("admin"));
        assert_eq!(use_ticket(&t), None);
    }
}
