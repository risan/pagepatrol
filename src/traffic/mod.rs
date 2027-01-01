//! Web analytics: a port of the PagePulse worker (../pagepulse/src).

mod agent;
mod collect;
mod email_content;
mod email_dates;
mod emails;
mod filters;
mod insights;
mod public_page;
mod report;
mod search;
mod sites;
pub(crate) mod sources;
pub(crate) mod speed;
mod text;
mod time;

use std::borrow::Cow;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde_json::{Map, Value};

use crate::app::Shared;
use crate::http::{BodyError, Failure, error, json_object, read_body, text_of};

/// Real payloads are well under 2 KB.
const BODY_LIMIT: usize = 8 * 1024;

/// Why there is no answer.
#[derive(Debug)]
pub enum Problem {
    /// The request is wrong, and the text says why.
    Refused(StatusCode, Cow<'static, str>),
    Failed(rusqlite::Error),
}

impl Problem {
    fn wrong(message: impl Into<Cow<'static, str>>) -> Problem {
        Problem::Refused(StatusCode::BAD_REQUEST, message.into())
    }

    fn unknown_site() -> Problem {
        Problem::Refused(StatusCode::NOT_FOUND, "Unknown site".into())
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
            Problem::Refused(status, message) => error(status, &message),
            Problem::Failed(cause) => Failure::from(cause).into_response(),
        }
    }
}

type Answer = Result<Response, Problem>;

/// The body as a JSON object, whatever its Content-Type: the tracker sends text/plain to avoid a preflight.
async fn read_object(request: Request<Body>) -> Result<Map<String, Value>, Problem> {
    let bytes = read_body(request, BODY_LIMIT).await.map_err(|error| match error {
        BodyError::TooLarge => Problem::Refused(StatusCode::PAYLOAD_TOO_LARGE, "Body too large".into()),
        BodyError::Broken => Problem::wrong("Invalid JSON body"),
    })?;

    json_object(&bytes)
        .or_else(|| json_object(text_of(bytes).as_bytes()))
        .ok_or_else(|| Problem::wrong("Invalid JSON body"))
}

/// `/api/v1/*`, the older `/api/*` aliases, and `/public/<site>`.
pub fn public_routes() -> Router<Shared> {
    collect::routes()
        .route("/public/{id}", get(public_page::show).options(collect::preflight).fallback(collect::unknown))
        .route("/public/{id}/", get(public_page::show).options(collect::preflight).fallback(collect::unknown))
}

/// Below `/dashboard/api`. The caller has checked the login and the origin.
pub fn admin_routes() -> Router<Shared> {
    async fn unknown() -> Response {
        error(StatusCode::NOT_FOUND, "Not found")
    }

    Router::new()
        .route(
            "/sites",
            get(sites::index).post(sites::create).patch(sites::change).delete(sites::remove).fallback(unknown),
        )
        .route("/sites/activity", get(sites::show_activity).fallback(unknown))
        .route("/pages", get(search::show).fallback(unknown))
        .route("/live", get(report::show_live).fallback(unknown))
        .route("/breakdown", get(report::show).fallback(unknown))
}

/// The weekly email and the emails about much more traffic than usual, when they are due.
pub async fn hourly(app: &Shared) {
    emails::send_due(app).await;
}

/// Deletes the salts of earlier days, so nobody can link their visitor hashes to a person any more. The first view of
/// a day does that too, but a day can be without views. Returns whether it worked.
pub fn daily(app: &Shared) -> bool {
    let today = time::day(app.now());
    let result = app.db.write(|tx| tx.execute("DELETE FROM salts WHERE day < ?1", [today]));

    if let Err(error) = &result {
        eprintln!("old salts not deleted: {error}");
    }

    result.is_ok()
}
