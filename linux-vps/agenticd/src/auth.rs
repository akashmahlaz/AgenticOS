//! Dashboard sign-in: username + password (Argon2id), browser sessions, and a
//! limit on failed attempts. The admin token in the state folder still works for
//! the CLI and scripts.
//!
//! Passwords are set on the server (`agenticctl user set NAME`), stored only as
//! Argon2id hashes in `users.json` (0600), and never logged or sent anywhere.

use anyhow::{Context, Result};
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

pub const SESSION_COOKIE: &str = "agenticd_session";
pub const SESSION_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
pub const MIN_PASSWORD_LEN: usize = 10;

/// Failed sign-ins allowed per client or per username in one window.
const MAX_FAILURES: u32 = 5;
const FAILURE_WINDOW: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Serialize, Deserialize)]
struct User {
    username: String,
    hash: String,
}

struct Session {
    username: String,
    expires: Instant,
}

pub struct Auth {
    path: PathBuf,
    /// Hash of a random password, checked for unknown usernames so timing is the same.
    dummy_hash: String,
    users: Mutex<BTreeMap<String, User>>,
    sessions: Mutex<HashMap<String, Session>>,
    failures: Mutex<HashMap<String, (u32, Instant)>>,
}

pub fn valid_username(u: &str) -> bool {
    !u.is_empty()
        && u.len() <= 32
        && u.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

impl Auth {
    pub fn open(state_dir: &std::path::Path) -> Result<Self> {
        let path = state_dir.join("users.json");
        let users = match std::fs::read(&path) {
            Ok(b) => {
                let list: Vec<User> = serde_json::from_slice(&b).context("users.json")?;
                list.into_iter().map(|u| (u.username.clone(), u)).collect()
            }
            Err(_) => BTreeMap::new(),
        };
        let dummy = format!("{}", uuid::Uuid::new_v4());
        let dummy_hash = Argon2::default()
            .hash_password(dummy.as_bytes())
            .map_err(|e| anyhow::anyhow!("hash failed: {e}"))?
            .to_string();
        Ok(Self {
            path,
            dummy_hash,
            users: Mutex::new(users),
            sessions: Mutex::new(HashMap::new()),
            failures: Mutex::new(HashMap::new()),
        })
    }

    pub async fn usernames(&self) -> Vec<String> {
        self.users.lock().await.keys().cloned().collect()
    }

    pub async fn set_password(&self, username: &str, password: &str) -> Result<()> {
        anyhow::ensure!(valid_username(username), "username must be 1-32 chars of a-z, A-Z, 0-9, ., - or _");
        anyhow::ensure!(
            password.chars().count() >= MIN_PASSWORD_LEN,
            "password must be at least {MIN_PASSWORD_LEN} characters"
        );
        let hash = Argon2::default()
            .hash_password(password.as_bytes())
            .map_err(|e| anyhow::anyhow!("hash failed: {e}"))?
            .to_string();
        let mut users = self.users.lock().await;
        users.insert(username.to_string(), User { username: username.to_string(), hash });
        self.save(&users)?;
        drop(users);
        // A new password signs out that user's old sessions.
        self.sessions.lock().await.retain(|_, s| s.username != username);
        Ok(())
    }

    pub async fn remove(&self, username: &str) -> Result<bool> {
        let mut users = self.users.lock().await;
        let removed = users.remove(username).is_some();
        self.save(&users)?;
        drop(users);
        self.sessions.lock().await.retain(|_, s| s.username != username);
        Ok(removed)
    }

    fn save(&self, users: &BTreeMap<String, User>) -> Result<()> {
        let list: Vec<&User> = users.values().collect();
        crate::store::write_private(&self.path, &serde_json::to_vec_pretty(&list)?)
    }

    /// True while `key` (a client or a username) is under the failure limit.
    async fn allowed(&self, key: &str) -> bool {
        let mut f = self.failures.lock().await;
        match f.get(key) {
            Some((n, since)) if since.elapsed() < FAILURE_WINDOW => *n < MAX_FAILURES,
            Some(_) => {
                f.remove(key);
                true
            }
            None => true,
        }
    }

    async fn record_failure(&self, key: &str) {
        let mut f = self.failures.lock().await;
        let e = f.entry(key.to_string()).or_insert((0, Instant::now()));
        if e.1.elapsed() >= FAILURE_WINDOW {
            *e = (0, Instant::now());
        }
        e.0 += 1;
    }

    /// Check a username and password. On success returns a new session id.
    pub async fn sign_in(&self, client: &str, username: &str, password: &str) -> SignIn {
        let ckey = format!("client:{client}");
        let ukey = format!("user:{username}");
        if !self.allowed(&ckey).await || !self.allowed(&ukey).await {
            return SignIn::Limited;
        }
        let hash = self.users.lock().await.get(username).map(|u| u.hash.clone());
        // Verify even for an unknown user so timing doesn't reveal which names exist.
        let ok = tokio::task::spawn_blocking({
            let hash = hash.clone().unwrap_or_else(|| self.dummy_hash.clone());
            let password = password.to_string();
            move || {
                PasswordHash::new(&hash)
                    .map(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
                    .unwrap_or(false)
            }
        })
        .await
        .unwrap_or(false)
            && hash.is_some();
        if !ok {
            self.record_failure(&ckey).await;
            self.record_failure(&ukey).await;
            return SignIn::Wrong;
        }
        self.failures.lock().await.remove(&ukey);
        SignIn::Ok(self.new_session(username).await)
    }

    pub async fn new_session(&self, username: &str) -> String {
        let id = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        let mut s = self.sessions.lock().await;
        s.retain(|_, v| v.expires > Instant::now());
        s.insert(id.clone(), Session { username: username.to_string(), expires: Instant::now() + SESSION_TTL });
        id
    }

    /// The signed-in username for a session id, if it is still valid.
    pub async fn session_user(&self, id: &str) -> Option<String> {
        let s = self.sessions.lock().await;
        s.get(id).filter(|v| v.expires > Instant::now()).map(|v| v.username.clone())
    }

    pub async fn end_session(&self, id: &str) {
        self.sessions.lock().await.remove(id);
    }

    /// Admin-token attempts share the same limit as passwords.
    pub async fn token_attempt(&self, client: &str, ok: bool) -> bool {
        let key = format!("client:{client}");
        if !self.allowed(&key).await {
            return false;
        }
        if !ok {
            self.record_failure(&key).await;
        }
        ok
    }
}

pub enum SignIn {
    Ok(String),
    Wrong,
    Limited,
}
