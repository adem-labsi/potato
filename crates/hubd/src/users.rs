//! Hub accounts: admin manages users; each user has private chats and files. Stored in DATA_DIR/users.json.
use crate::config::{cfg, var};
use crate::js::*;
use indexmap::IndexMap;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::{LazyLock, Mutex};

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct StoredUser {
    username: String,
    role: String,
    hash: String, // scrypt$salt$hash
    created_at: i64,
    /// bumped on password change / role change to end existing sessions
    session_version: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_login: Option<i64>,
    #[serde(flatten)]
    extra: Map<String, Value>,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PublicUser {
    pub username: String,
    pub role: String,
    pub created_at: i64,
    pub last_login: Option<i64>,
}
impl PublicUser {
    pub fn admin(&self) -> bool {
        self.role == "admin"
    }
}

type Users = IndexMap<String, StoredUser>;

/// Node's scryptSync defaults; the salt is the base64url text itself, not its decoded bytes.
fn scrypt32(pw: &str, salt: &str, len: usize) -> Vec<u8> {
    let params = scrypt::Params::new(14, 8, 1, 32).expect("valid parameters");
    let mut out = vec![0u8; len];
    let _ = scrypt::scrypt(pw.as_bytes(), salt.as_bytes(), &params, &mut out);
    out
}
fn hash_password(pw: &str) -> String {
    let salt = b64url(&random::<16>());
    format!("scrypt${salt}${}", b64url(&scrypt32(pw, &salt, 32)))
}
fn verify_password(pw: &str, stored: &str) -> bool {
    let mut p = stored.split('$').skip(1);
    let (Some(salt), Some(h)) = (p.next(), p.next()) else { return false };
    let Some(want) = un_b64url(h).filter(|w| !salt.is_empty() && w.len() >= 16) else { return false };
    ct_eq(&want, &scrypt32(pw, salt, want.len()))
}
/// constant work for unknown usernames so timing doesn't reveal which names exist
static DUMMY: LazyLock<String> = LazyLock::new(|| hash_password(&hex(&random::<8>())));

static USERS: LazyLock<Mutex<Users>> = LazyLock::new(|| Mutex::new(load()));

fn file() -> std::path::PathBuf {
    cfg().data.join("users.json")
}
fn load() -> Users {
    let mut u: Users = match std::fs::read_to_string(file()) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Users::new(),
        Err(e) => fatal(&e.to_string()),
        Ok(s) => parse_json(&s).unwrap_or_else(|| fatal("not valid JSON")),
    };
    if u.is_empty() {
        let given = var("ADMIN_PASSWORD");
        let pw = given.clone().unwrap_or_else(|| "admin".into());
        u.insert("admin".into(), new_user("admin", &pw, "admin"));
        eprintln!(
            "[agent-hub] created the first account: admin / {} — change it under Users.",
            if given.is_some() { "(ADMIN_PASSWORD)" } else { "admin" }
        );
        if let Err(e) = save(&u) {
            eprintln!("{e}");
        }
    }
    u
}
/// Starting with an empty list would replace every account by admin/admin.
fn fatal(why: &str) -> ! {
    eprintln!("[agent-hub] {} is unreadable ({why}). Fix or remove it, then start again.", file().display());
    std::process::exit(1)
}
fn save(u: &Users) -> Res<()> {
    write_atomic(&file(), &pretty(u), 0o600).map_err(|e| format!("Could not save accounts: {e}"))
}
fn new_user(name: &str, pw: &str, role: &str) -> StoredUser {
    StoredUser {
        username: name.into(),
        role: role.into(),
        hash: hash_password(pw),
        created_at: now_ms(),
        session_version: 1,
        last_login: None,
        extra: Map::new(),
    }
}
fn public(u: &StoredUser) -> PublicUser {
    PublicUser { username: u.username.clone(), role: u.role.clone(), created_at: u.created_at, last_login: u.last_login }
}

pub fn init() {
    LazyLock::force(&USERS);
    LazyLock::force(&DUMMY);
}
pub fn mark_login(name: &str) {
    let mut u = lock(&USERS);
    if let Some(x) = u.get_mut(name) {
        x.last_login = Some(now_ms());
        if let Err(e) = save(&u) {
            eprintln!("{e}");
        }
    }
}
pub fn list() -> Vec<PublicUser> {
    let mut v: Vec<_> = lock(&USERS).values().map(public).collect();
    v.sort_by(|a, b| locale_cmp(&a.username, &b.username));
    v
}
pub fn get(name: &str) -> Option<PublicUser> {
    lock(&USERS).get(name).map(public)
}
pub fn session_version(name: &str) -> i64 {
    lock(&USERS).get(name).map_or(-1, |u| u.session_version)
}

/// Slow by design (scrypt): call from a blocking thread.
pub fn authenticate(username: &str, password: &str) -> Option<PublicUser> {
    let u = lock(&USERS).get(&username.trim().to_lowercase()).cloned();
    let ok = verify_password(password, u.as_ref().map_or(DUMMY.as_str(), |u| &u.hash));
    u.filter(|_| ok).as_ref().map(public)
}

fn check_password(pw: &str) -> Res<()> {
    match len16(pw) {
        0..4 => Err("Password must be at least 4 characters.".into()),
        201.. => Err("Password is too long.".into()),
        _ => Ok(()),
    }
}

pub fn create(username: &str, password: &str, role: &str) -> Res<()> {
    static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-z0-9][a-z0-9_-]{1,31}$").unwrap());
    let name = username.trim().to_lowercase();
    if !RE.is_match(&name) {
        return Err("Username: 2–32 characters, lowercase letters, digits, - or _.".into());
    }
    let exists = || format!("User \"{name}\" already exists.");
    if get(&name).is_some() {
        return Err(exists());
    }
    check_password(password)?;
    let fresh = new_user(&name, password, role);
    let mut u = lock(&USERS);
    if u.contains_key(&name) {
        return Err(exists());
    }
    u.insert(name, fresh);
    save(&u)
}

pub fn set_password(name: &str, password: &str) -> Res<()> {
    if get(name).is_none() {
        return Err("Unknown user".into());
    }
    check_password(password)?;
    let hash = hash_password(password);
    let mut u = lock(&USERS);
    let x = u.get_mut(name).ok_or("Unknown user")?;
    x.hash = hash;
    x.session_version += 1;
    save(&u)
}

fn last_admin(u: &Users, name: &str) -> bool {
    u[name].role == "admin" && u.values().filter(|x| x.role == "admin").count() == 1
}

pub fn set_role(name: &str, role: &str) -> Res<()> {
    let mut u = lock(&USERS);
    if !u.contains_key(name) {
        return Err("Unknown user".into());
    }
    if role != "admin" && last_admin(&u, name) {
        return Err("Keep at least one admin.".into());
    }
    u[name].role = role.into();
    u[name].session_version += 1;
    save(&u)
}

pub fn delete(name: &str) -> Res<()> {
    let mut u = lock(&USERS);
    if !u.contains_key(name) {
        return Err("Unknown user".into());
    }
    if last_admin(&u, name) {
        return Err("Keep at least one admin.".into());
    }
    u.shift_remove(name);
    save(&u)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords() {
        // made by the former Node server's hashPassword('pässword-1')
        const NODE: &str = "scrypt$ZjKxVYqooeJ_7jmzvyD8Wg$I8CIYIA3bVa4MAy_kPJ59nuMv3uciYZKgqOqsYi_UME";
        assert!(verify_password("pässword-1", NODE));
        assert!(!verify_password("password-1", NODE));
        assert!(verify_password("x1y2", &hash_password("x1y2")));
        assert!(!verify_password("", "scrypt$a$"));
        assert!(!verify_password("", "nonsense"));
    }
}
