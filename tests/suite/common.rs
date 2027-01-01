//! A whole app on a temporary database, with a clock the test moves and a mailer that sends nothing.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, LazyLock};

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use mcp_starter::work::Work;
use pagepatrol::app::{App, Shared};
use pagepatrol::auth::{Auth, open_store};
use pagepatrol::config::Config;
use pagepatrol::db::Db;
use pagepatrol::mail::{Email, Mailer};
use serde_json::Value;
use tokio_util::task::TaskTracker;
use tower::ServiceExt;

pub const PASSWORD: &str = "correct horse battery";
/// 2026-06-10 12:00:00 UTC, a Wednesday.
pub const START: i64 = 1_781_092_800_000;
const HOST: &str = "stats.example.com";
/// The real cost takes a fifth of a second for each hash and each login, which was nearly all the time of the tests.
static PASSWORD_HASH: LazyLock<String> = LazyLock::new(|| bcrypt::hash(PASSWORD, 4).unwrap());

pub struct TestApp {
    pub app: Shared,
    router: Router,
    pub clock: Arc<AtomicI64>,
    session: Option<String>,
    _dir: tempfile::TempDir,
}

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub bytes: Vec<u8>,
}

impl Reply {
    #[track_caller]
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.bytes)
            .unwrap_or_else(|_| panic!("not JSON ({}): {}", self.status, String::from_utf8_lossy(&self.bytes)))
    }

    pub fn text(&self) -> String {
        String::from_utf8(self.bytes.clone()).unwrap()
    }
}

/// With a password and a session, so `get`, `post` and so on act as the owner.
pub async fn owner() -> TestApp {
    let mut test = TestApp::new().await;

    test.log_in(PASSWORD).await;

    test
}

impl TestApp {
    /// With a password but no session.
    pub async fn new() -> TestApp {
        TestApp::with(|_| {}).await
    }

    pub async fn with(change: impl FnOnce(&mut Config)) -> TestApp {
        // In memory where there is such a folder: waiting for the disk took most of the time of the tests.
        let folder = Some(PathBuf::from("/dev/shm")).filter(|path| path.is_dir()).unwrap_or_else(std::env::temp_dir);
        // The login store refuses a folder that others may write to.
        let private = std::fs::Permissions::from_mode(0o700);
        let dir = tempfile::Builder::new().permissions(private).tempdir_in(folder).unwrap();
        let mut config = Config::load(&|name| match name {
            "PAGEPATROL_PUBLIC_URL" => format!("https://{HOST}"),
            _ => String::new(),
        })
        .unwrap();

        config.data_dir = dir.path().to_path_buf();
        // No test leaves this machine.
        config.online_addresses = Vec::new();
        change(&mut config);

        let clock = Arc::new(AtomicI64::new(START));
        let store = open_store(dir.path()).unwrap();

        store
            .update(|state| {
                state.owner.password_hash = PASSWORD_HASH.clone();

                mcp_starter::store::Change::Write(())
            })
            .await
            .unwrap();

        let app = Arc::new(App {
            db: Db::open(dir.path()).unwrap(),
            auth: Auth::new(store),
            limits: Default::default(),
            mailer: Mailer::fake(),
            clock: {
                let clock = clock.clone();

                Arc::new(move || clock.load(Ordering::SeqCst))
            },
            config,
        });

        TestApp {
            router: pagepatrol::server::router(app.clone(), &Work::new(TaskTracker::new())),
            app,
            clock,
            session: None,
            _dir: dir,
        }
    }

    pub fn advance(&self, ms: i64) {
        self.clock.fetch_add(ms, Ordering::SeqCst);
    }

    pub fn set_now(&self, ms: i64) {
        self.clock.store(ms, Ordering::SeqCst);
    }

    /// The emails since the last call.
    pub fn emails(&self) -> Vec<Email> {
        match &self.app.mailer {
            Mailer::Fake { sent, .. } => std::mem::take(&mut sent.lock().unwrap()),
            _ => unreachable!("the test mailer is a fake"),
        }
    }

    pub async fn log_in(&mut self, password: &str) -> Reply {
        let reply = self.post("/dashboard/api/login", serde_json::json!({ "password": password })).await;

        if let Some(cookie) = reply.headers.get("set-cookie") {
            self.session = cookie.to_str().unwrap().split(';').next().map(String::from);
        }

        reply
    }

    /// The request exactly as built.
    pub async fn send(&self, request: Request<Body>) -> Reply {
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();

        Reply { status: parts.status, headers: parts.headers, bytes: body.collect().await.unwrap().to_bytes().to_vec() }
    }

    /// A request from a page of the dashboard, with the session if there is one.
    pub async fn call(&self, method: &str, path: &str, body: Option<Value>) -> Reply {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header("host", HOST)
            .header("origin", format!("https://{HOST}"));

        if let Some(session) = &self.session {
            request = request.header("cookie", session);
        }

        let body = match body {
            Some(value) => {
                request = request.header("content-type", "application/json");

                Body::from(value.to_string())
            }
            None => Body::empty(),
        };

        self.send(request.body(body).unwrap()).await
    }

    pub async fn get(&self, path: &str) -> Reply {
        self.call("GET", path, None).await
    }

    pub async fn post(&self, path: &str, body: Value) -> Reply {
        self.call("POST", path, Some(body)).await
    }

    pub async fn patch(&self, path: &str, body: Value) -> Reply {
        self.call("PATCH", path, Some(body)).await
    }

    pub async fn delete(&self, path: &str) -> Reply {
        self.call("DELETE", path, None).await
    }

    /// The first column of the first row, as JSON.
    pub fn sql(&self, query: &str) -> Value {
        self.app
            .db
            .write(|tx| {
                tx.query_row(query, [], |row| {
                    Ok(match row.get_ref(0)? {
                        rusqlite::types::ValueRef::Integer(number) => Value::from(number),
                        rusqlite::types::ValueRef::Real(number) => Value::from(number),
                        rusqlite::types::ValueRef::Text(text) => Value::from(String::from_utf8_lossy(text)),
                        _ => Value::Null,
                    })
                })
            })
            .unwrap()
    }
}
