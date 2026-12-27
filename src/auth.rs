//! The owner's login. One password, set with `pagepatrol set-password`, opens the dashboard and approves AI assistants.
//! Its bcrypt hash is in `state.json`, which the OAuth server of mcp-starter owns.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use hmac::{Hmac, KeyInit, Mac};
use mcp_starter::store::{Section, Store, StoreOptions};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::Sha256;
use tokio::sync::Semaphore;

use crate::app::Shared;
use crate::http::{Answer, client_ip, error, header as header_text, json, json_object, ok, read_body, same_origin};

const COOKIE: &str = "pagepatrol_session";
const SESSION_MS: i64 = 30 * 86_400_000;
const BODY_LIMIT: usize = 1024;
const TRIES_PER_ADDRESS: u32 = 5;
const TRIES_IN_ALL: u32 = 30;

/// `state.json` holds only the password and the OAuth tokens, nothing of our own.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoState {}

impl Section for NoState {
    const KEY: &'static str = "pagepatrol";
}

pub type StateStore = Store<NoState>;

pub fn open_store(data_dir: &std::path::Path) -> Result<StateStore, String> {
    Store::open(data_dir, StoreOptions::default()).map_err(|error| error.to_string())
}

struct Known {
    changed: SystemTime,
    hash: String,
}

pub struct Auth {
    store: StateStore,
    path: PathBuf,
    /// The password hash, read again when the file changes, so a new password ends every session at once.
    known: Mutex<Option<Known>>,
    /// bcrypt is slow on purpose. One check at a time keeps a flood of guesses from taking the whole processor.
    checks: Arc<Semaphore>,
}

impl Auth {
    pub fn new(store: StateStore) -> Auth {
        Auth { path: store.path().to_path_buf(), store, known: Mutex::new(None), checks: Arc::new(Semaphore::new(1)) }
    }

    pub fn store(&self) -> &StateStore {
        &self.store
    }

    /// None until the owner has set a password.
    async fn password_hash(&self) -> Option<String> {
        let changed = std::fs::metadata(&self.path).and_then(|file| file.modified()).ok()?;

        if let Some(known) = &*self.known.lock().unwrap()
            && known.changed == changed
        {
            return Some(known.hash.clone()).filter(|hash| !hash.is_empty());
        }

        let hash = self.store.read(|state| state.owner.password_hash.clone()).await.ok()?;

        *self.known.lock().unwrap() = Some(Known { changed, hash: hash.clone() });

        Some(hash).filter(|hash| !hash.is_empty())
    }

    async fn has_session(&self, headers: &HeaderMap, now: i64) -> bool {
        let Some((expires, mac)) = session_cookie(headers) else {
            return false;
        };

        if expires <= now {
            return false;
        }

        let Some(hash) = self.password_hash().await else {
            return false;
        };

        session_mac(&hash, expires).verify_slice(&mac).is_ok()
    }
}

fn session_mac(password_hash: &str, expires: i64) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(password_hash.as_bytes()).expect("any key length works");

    mac.update(format!("session-v1|{expires}").as_bytes());

    mac
}

fn session_cookie(headers: &HeaderMap) -> Option<(i64, [u8; 32])> {
    let value = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|line| line.to_str().ok())
        .flat_map(|line| line.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))?;
    let (expires, mac) = value.split_once('.')?;

    if mac.len() != 64 || !mac.is_ascii() {
        return None;
    }

    let mut bytes = [0; 32];

    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&mac[index * 2..index * 2 + 2], 16).ok()?;
    }

    Some((expires.parse().ok()?, bytes))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn random_hex(length: usize) -> String {
    let mut bytes = vec![0; length];

    getrandom::fill(&mut bytes).expect("the system has random numbers");

    hex(&bytes)
}

fn set_cookie(response: &mut Response, headers: &HeaderMap, value: &str, max_age: i64) {
    // cloudflared and other proxies say how the browser came. Without TLS, on a home network, a Secure cookie
    // would be refused and nobody could log in.
    let secure = if header_text(headers, "x-forwarded-proto") == "https" { "; Secure" } else { "" };
    let cookie = format!("{COOKIE}={value}; Path=/dashboard/api; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}");

    response.headers_mut().insert(header::SET_COOKIE, HeaderValue::from_str(&cookie).expect("plain ASCII"));
}

pub async fn login(State(app): State<Shared>, request: Request<Body>) -> Answer {
    let headers = request.headers().clone();
    let now = app.now();

    if !same_origin(&headers) {
        return Ok(error(StatusCode::FORBIDDEN, "Origin not allowed"));
    }

    if !app.limits.allow("login", client_ip(&headers), TRIES_PER_ADDRESS, now)
        || !app.limits.allow("login-all", "", TRIES_IN_ALL, now)
    {
        return Ok(error(StatusCode::TOO_MANY_REQUESTS, "Too many tries. Wait a minute."));
    }

    let body = read_body(request, BODY_LIMIT).await.ok().and_then(|bytes| json_object(&bytes));
    let password = body.and_then(|body| body.get("password")?.as_str().map(String::from)).unwrap_or_default();
    let Some(hash) = app.auth.password_hash().await else {
        return Ok(error(
            StatusCode::SERVICE_UNAVAILABLE,
            "No password is set. Run `pagepatrol set-password` on the server.",
        ));
    };
    let turn = app.auth.checks.clone().acquire_owned().await?;
    let checked = hash.clone();
    let matches = tokio::task::spawn_blocking(move || {
        // Held by the check itself, which goes on when the request is gone.
        let _turn = turn;

        bcrypt::verify(password, &checked).unwrap_or(false)
    })
    .await?;

    if !matches {
        return Ok(error(StatusCode::UNAUTHORIZED, "Wrong password"));
    }

    let expires = now + SESSION_MS;
    let mac = hex(&session_mac(&hash, expires).finalize().into_bytes());
    let mut response = json(StatusCode::OK, &json!({ "ok": true }));

    set_cookie(&mut response, &headers, &format!("{expires}.{mac}"), SESSION_MS / 1000);

    Ok(response)
}

pub async fn logout(request: Request<Body>) -> Answer {
    if !same_origin(request.headers()) {
        return Ok(error(StatusCode::FORBIDDEN, "Origin not allowed"));
    }

    let mut response = json(StatusCode::OK, &json!({ "ok": true }));

    set_cookie(&mut response, request.headers(), "", 0);

    Ok(response)
}

pub async fn me(State(app): State<Shared>) -> Answer {
    ok(&json!({ "public_url": app.config.public_url, "time_zone": app.config.time_zone_name }))
}

/// In front of every route of the dashboard API: a session, and for changes also a page of this server.
pub async fn require_owner(State(app): State<Shared>, request: Request, next: Next) -> Response {
    if !app.auth.has_session(request.headers(), app.now()).await {
        return error(StatusCode::UNAUTHORIZED, "Log in first");
    }

    if !request.method().is_safe() && !same_origin(request.headers()) {
        return error(StatusCode::FORBIDDEN, "Origin not allowed");
    }

    next.run(request).await
}
