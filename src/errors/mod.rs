//! Error tracking: a port of the Ooops! worker (../ooops/worker/src).

mod alerts;
mod analytics;
mod cleanup;
mod client_version;
mod context;
mod ingest;
pub mod issues;
pub mod jobs;
mod json;
mod mail;
mod maps;
mod projects;
mod source_map;
pub mod trace;
mod trouble;

use std::sync::Mutex;

use axum::Router;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, patch, post};
use rusqlite::{Connection, OptionalExtension};
use serde_json::json;

use crate::app::{App, Shared};
use crate::http;

pub use projects::{create as create_project, list as list_projects, project_for_site};

const DAY_MS: i64 = 86_400_000;
const MINUTE_MS: i64 = 60_000;
/// Between two emails of one kind, and before a failed one is tried again: 30 minutes, minus a little because the
/// checks every five minutes do not run on the millisecond.
const PAUSE_MS: i64 = 30 * MINUTE_MS - 30_000;
/// The days that daily counts and usage are kept, today included.
const RETENTION_DAYS: i64 = 30;
const SIZE_CHECK_MS: u64 = 60_000;

/// What is remembered between requests to save reads. Never the only copy of anything.
#[derive(Default)]
pub struct Memory {
    /// The size of the database, and when it was read.
    size: Mutex<Option<(i64, u64)>>,
}

/// Why a request is not answered: refused, with a text for the caller, or failed inside.
#[derive(Debug)]
pub enum Problem {
    Refused(StatusCode, String),
    Failed(rusqlite::Error),
}

impl Problem {
    fn bad(message: impl Into<String>) -> Problem {
        Problem::Refused(StatusCode::BAD_REQUEST, message.into())
    }

    fn not_found() -> Problem {
        Problem::Refused(StatusCode::NOT_FOUND, "not found".to_string())
    }
}

impl From<rusqlite::Error> for Problem {
    fn from(error: rusqlite::Error) -> Problem {
        Problem::Failed(error)
    }
}

impl IntoResponse for Problem {
    fn into_response(self) -> Response {
        match self {
            Problem::Refused(status, message) => http::error(status, &message),
            Problem::Failed(error) => {
                eprintln!("errors: request failed: {error}");

                http::error(StatusCode::INTERNAL_SERVER_ERROR, "internal error")
            }
        }
    }
}

type Reply = Result<Response, Problem>;

/// `/api/ingest` and `/api/health`.
pub fn public_routes() -> Router<Shared> {
    Router::new()
        .route("/api/health", any(|| async { http::json(StatusCode::OK, &json!({ "ok": true })) }))
        .route("/api/ingest", any(ingest::ingest))
}

/// `/api/source-maps`: checks the upload token before it reads a body of up to `body_limit` bytes.
pub fn upload_routes(app: Shared, body_limit: usize) -> Router<Shared> {
    maps::upload_routes(app, body_limit)
}

/// Below `/dashboard/api/errors`. The caller has checked the login and the origin.
pub fn admin_routes() -> Router<Shared> {
    Router::new()
        .route("/analytics", get(analytics::analytics))
        .route("/usage", get(projects::usage))
        .route("/projects", get(projects::list_handler).post(projects::create_handler))
        .route("/projects/{id}", patch(projects::update_handler).delete(projects::delete_handler))
        .route("/jobs", get(jobs::list_handler).delete(jobs::delete_handler))
        .route("/issues", get(issues::list_handler).patch(issues::update_many_handler))
        .route("/issues/{id}", get(issues::get_handler).patch(issues::update_handler).delete(issues::delete_handler))
        .route("/source-maps", post(maps::read_handler).put(maps::store_handler))
        .route("/{*path}", any(|| async { Problem::not_found() }))
        .method_not_allowed_fallback(|| async { Problem::not_found() })
}

/// Everything the old cron did: the emails, and the cleanup when it is due.
pub async fn every_five_minutes(app: &Shared) {
    log("the email about issues", alerts::run(app).await);
    log("the email about late jobs", jobs::run_alerts(app).await);
    log("the email about limits", trouble::run(app).await);
    log("the cleanup", cleanup::run(app).await);
}

fn log(what: &str, result: rusqlite::Result<()>) {
    if let Err(error) = result {
        eprintln!("errors: {what} failed: {error}");
    }
}

fn day_of(ms: i64) -> i64 {
    ms.div_euclid(DAY_MS)
}

/// Whether the database is over its limit. Events are only counted then: no new issues, no details.
fn storage_full(app: &App) -> rusqlite::Result<bool> {
    let now = app.now();
    let mut size = app.errors.size.lock().unwrap();
    let known = size.filter(|(at, _)| now.abs_diff(*at) < SIZE_CHECK_MS);
    let bytes = match known {
        Some((_, bytes)) => bytes,
        None => {
            let bytes = app.db.used_bytes()?;

            *size = Some((now, bytes));

            bytes
        }
    };

    Ok(bytes > app.config.max_db_bytes)
}

fn state(connection: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    connection.query_row("SELECT value FROM state WHERE key = ?", [key], |row| row.get(0)).optional()
}

fn set_state(connection: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    connection.execute("INSERT OR REPLACE INTO state (key, value) VALUES (?, ?)", [key, value])?;

    Ok(())
}

/// A time kept in `state`, or 0.
fn time_state(connection: &Connection, key: &str) -> rusqlite::Result<i64> {
    Ok(state(connection, key)?.and_then(|text| text.parse().ok()).unwrap_or(0))
}

/// 1482 as "1,482".
fn grouped(number: i64) -> String {
    let digits = number.unsigned_abs().to_string();
    let mut text = if number < 0 { "-".to_string() } else { String::new() };

    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }

        text.push(digit);
    }

    text
}
