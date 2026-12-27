//! Uploads of source maps, by a build with an upload token or by the owner.

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use mcp_starter::server::buffer_body;
use rusqlite::{OptionalExtension, Transaction};
use serde_json::json;

use super::json::{Fields, NotFields, integer_from, text_of, units};
use super::projects::{exists, hash_token, is_token};
use super::source_map::{SourceMap, is_asset};
use super::{Problem, Reply, cleanup, storage_full};
use crate::app::{App, Shared};
use crate::http::{BodyError, cut_body, header as header_text, json as answer, read_body};

const MAX_BYTES: usize = 1_500_000;
/// For the fields around a map, and for a request without one.
const MAX_FIELDS: usize = 8192;
const MAX_RELEASE: usize = 200;
const MAX_ID: i64 = 9_007_199_254_740_991;
/// Room for the newest release of ten projects, each of the largest size, and for the next ones.
pub const STORE_BYTES: i64 = 96 << 20;
pub const STORE_FILES: i64 = 4500;
/// The cleanup always keeps a project's newest release, so one release may not take the store from all projects.
const RELEASE_BYTES: i64 = 6 << 20;
const RELEASE_FILES: i64 = 300;

/// Who uploads. A token decides the project itself.
#[derive(Clone)]
enum Uploader {
    Owner,
    Token(String),
}

pub fn upload_routes(app: Shared, body_limit: usize) -> Router<Shared> {
    Router::new()
        .route("/api/source-maps", any(upload))
        .layer(from_fn_with_state(body_limit, buffer_body))
        .layer(from_fn_with_state(body_limit, cut_body))
        .layer(from_fn_with_state(app, check_token))
}

/// In front of the body: nobody without a token makes the server read a large one.
async fn check_token(State(app): State<Shared>, mut request: Request, next: Next) -> Response {
    let mut response = if request.method() != "PUT" {
        let refused = Problem::Refused(StatusCode::METHOD_NOT_ALLOWED, "method not allowed".to_string());

        ([(header::ALLOW, "PUT")], refused).into_response()
    } else {
        match find_token(&app, &request) {
            Ok(hash) => {
                request.extensions_mut().insert(Uploader::Token(hash));
                next.run(request).await
            }
            Err(problem) => problem.into_response(),
        }
    };

    response.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));

    response
}

fn unauthorized() -> Problem {
    Problem::Refused(StatusCode::UNAUTHORIZED, "unauthorized".to_string())
}

fn find_token(app: &App, request: &Request) -> Result<String, Problem> {
    let token = header_text(request.headers(), "authorization").strip_prefix("Bearer ").filter(|token| is_token(token));
    let hash = hash_token(token.ok_or_else(unauthorized)?);
    let is_known = app.db.get(|connection| {
        connection.query_row("SELECT EXISTS (SELECT 1 FROM projects WHERE upload_token_hash = ?)", [&hash], |row| {
            row.get::<_, bool>(0)
        })
    })?;

    if is_known { Ok(hash) } else { Err(unauthorized()) }
}

async fn upload(State(app): State<Shared>, request: Request) -> Reply {
    let uploader = request.extensions().get::<Uploader>().cloned().ok_or_else(unauthorized)?;

    store(&app, request, uploader).await
}

pub async fn store_handler(State(app): State<Shared>, request: Request) -> Reply {
    store(&app, request, Uploader::Owner).await
}

async fn body_of(request: Request, limit: usize) -> Result<String, Problem> {
    match read_body(request, limit).await {
        Ok(bytes) => Ok(text_of(bytes)),
        Err(BodyError::TooLarge) => {
            Err(Problem::Refused(StatusCode::PAYLOAD_TOO_LARGE, "map request too large".to_string()))
        }
        Err(BodyError::Broken) => Err(Problem::bad("could not read body")),
    }
}

/// Which script of which release a request is about.
struct Scope {
    /// 0 when a token decides the project.
    project: i64,
    release: String,
    asset: String,
}

impl Scope {
    fn of(body: &Fields, uploader: &Uploader) -> Result<Scope, Problem> {
        let project = match uploader {
            Uploader::Owner => integer_from(&body.value("project_id"), 1, MAX_ID),
            Uploader::Token(_) => Some(0),
        };
        let release = body.text("release").filter(|text| !text.is_empty() && units(text) <= MAX_RELEASE);
        let asset = body.text("asset").filter(|text| is_asset(text));

        match (project, release, asset) {
            (Some(project), Some(release), Some(asset)) => Ok(Scope { project, release, asset }),
            _ => Err(Problem::bad("invalid project, release or asset")),
        }
    }
}

fn fields(text: &str) -> Result<Fields<'_>, Problem> {
    match Fields::of(text) {
        Ok(fields) => Ok(fields),
        Err(NotFields::BadJson) => Err(Problem::bad("invalid json")),
        Err(NotFields::NotAnObject) => Ok(Fields::default()),
    }
}

/// `{map}`: the stored text of a map, or null.
pub async fn read_handler(State(app): State<Shared>, request: Request) -> Reply {
    let text = body_of(request, MAX_FIELDS).await?;
    let scope = Scope::of(&fields(&text)?, &Uploader::Owner)?;
    let map: Option<String> = app.db.get(|connection| {
        connection
            .query_row(
                "SELECT payload FROM source_maps JOIN projects ON projects.id = project_id
                 WHERE project_id = ? AND release = ? AND asset = ?",
                (scope.project, &scope.release, &scope.asset),
                |row| row.get(0),
            )
            .optional()
    })?;

    Ok(answer(StatusCode::OK, &json!({ "map": map })))
}

async fn store(app: &App, request: Request, uploader: Uploader) -> Reply {
    let text = body_of(request, MAX_BYTES + MAX_FIELDS).await?;
    let body = fields(&text)?;
    let scope = Scope::of(&body, &uploader)?;
    let payload = SourceMap::parse(body.raw("map").unwrap_or_default(), &scope.asset)
        .and_then(|map| map.check().map(|()| serde_json::to_string(&map).expect("plain data")))
        .map_err(|_| Problem::bad("invalid source map"))?;

    if payload.len() > MAX_BYTES {
        return Err(Problem::Refused(StatusCode::PAYLOAD_TOO_LARGE, "map too large".to_string()));
    }

    drop(body);
    drop(text);

    let now = app.now();

    app.db
        .write(|tx| insert(tx, &uploader, &scope, &payload, app.config.max_db_bytes, now))
        .map_err(Problem::from)??;

    Ok(answer(StatusCode::OK, &json!({ "ok": true })))
}

fn insert(
    tx: &Transaction,
    uploader: &Uploader,
    scope: &Scope,
    payload: &str,
    max_db_bytes: u64,
    now: i64,
) -> rusqlite::Result<Result<(), Problem>> {
    // Again, because the token can change while the body arrives.
    let project = match uploader {
        Uploader::Owner => exists(tx, scope.project)?.then_some(scope.project),
        Uploader::Token(hash) => {
            tx.query_row("SELECT id FROM projects WHERE upload_token_hash = ?", [hash], |row| row.get(0)).optional()?
        }
    };
    let Some(project) = project else {
        return Ok(Err(match uploader {
            Uploader::Owner => Problem::Refused(StatusCode::NOT_FOUND, "unknown project".to_string()),
            Uploader::Token(_) => unauthorized(),
        }));
    };
    let is_same: Option<bool> = tx
        .query_row(
            "SELECT payload = ? FROM source_maps WHERE project_id = ? AND release = ? AND asset = ?",
            (payload, project, &scope.release, &scope.asset),
            |row| row.get(0),
        )
        .optional()?;
    let too_many = |message: &str| Ok(Err(Problem::Refused(StatusCode::TOO_MANY_REQUESTS, message.to_string())));
    let bytes = payload.len() as i64;

    match is_same {
        Some(true) => return Ok(Ok(())),
        Some(false) => {
            return Ok(Err(Problem::Refused(
                StatusCode::CONFLICT,
                "a different map already exists for this release and asset".to_string(),
            )));
        }
        None if storage_full(tx, max_db_bytes, payload.len())? => return too_many("storage reserved for ingest"),
        None => {}
    }

    let sizes = |row: &rusqlite::Row| Ok((row.get::<_, i64>(0)? + bytes, row.get::<_, i64>(1)? + 1));
    let store = tx.query_row("SELECT COALESCE(SUM(bytes), 0), COUNT(*) FROM source_maps", [], sizes)?;
    let release = tx.query_row(
        "SELECT COALESCE(SUM(bytes), 0), COUNT(*) FROM source_maps WHERE project_id = ? AND release = ?",
        (project, &scope.release),
        sizes,
    )?;
    let is_release_full = release.0 > RELEASE_BYTES || release.1 > RELEASE_FILES;

    if is_release_full || store.0 > STORE_BYTES || store.1 > STORE_FILES {
        // Makes room soon, so that the builds of a busy day do not all wait for the daily cleanup.
        if !is_release_full {
            cleanup::request(tx)?;
        }

        return too_many("map quota reached or project removed");
    }

    tx.execute(
        "INSERT INTO source_maps (project_id, release, asset, created_at, bytes, payload) VALUES (?, ?, ?, ?, ?, ?)",
        (project, &scope.release, &scope.asset, now, bytes, payload),
    )?;

    Ok(Ok(()))
}
