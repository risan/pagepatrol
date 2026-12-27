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
mod sources;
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
use crate::http::{BodyError, Failure, error, read_body};

// For the MCP server, which answers from the same functions as the dashboard.
pub use report::{Report, live, report};
pub use search::{FoundPages, search_pages};
pub use sites::{Activity, Site, activity, add_site, list_sites};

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

    crate::http::json_object(&bytes)
        .or_else(|| crate::http::json_object(&repair(&bytes)))
        .ok_or_else(|| Problem::wrong("Invalid JSON body"))
}

/// A browser can cut a text inside an emoji and send the half as `\ud83d`. The old worker read that, and also a byte
/// order mark at the start, but serde does not.
fn repair(bytes: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    let mut result = String::with_capacity(text.len());
    let mut rest = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let unit = |text: &str| -> Option<u32> {
        text.strip_prefix("\\u").and_then(|hex| u32::from_str_radix(hex.get(..4)?, 16).ok())
    };

    while let Some(start) = rest.find('\\') {
        result.push_str(&rest[..start]);
        rest = &rest[start..];

        let length = match (unit(rest), rest.get(6..).and_then(unit)) {
            (Some(0xd800..0xdc00), Some(0xdc00..0xe000)) => 12,
            (Some(0xd800..0xe000), _) => {
                result.push('\u{fffd}');
                rest = &rest[6..];

                continue;
            }
            // Also skips the second backslash of `\\`.
            _ => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
        };

        result.push_str(&rest[..length]);
        rest = &rest[length..];
    }

    result.push_str(rest);

    result.into_bytes()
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
/// a day does that too, but a day can be without views.
pub async fn daily(app: &Shared) {
    let today = time::day(app.now());

    if let Err(error) = app.db.write(|tx| tx.execute("DELETE FROM salts WHERE day < ?1", [today])) {
        eprintln!("old salts not deleted: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::repair;

    #[test]
    fn half_an_emoji_becomes_a_replacement_character() {
        for (raw, repaired) in [
            (r#"{"a":"x\ud83d"}"#, "{\"a\":\"x\u{fffd}\"}"),
            (r#"{"a":"\ud83c\udf89 \udf89\n"}"#, "{\"a\":\"\\ud83c\\udf89 \u{fffd}\\n\"}"),
            (r#"{"a":"\\ud83d"}"#, r#"{"a":"\\ud83d"}"#),
            (r"\", r"\"),
        ] {
            assert_eq!(String::from_utf8(repair(raw.as_bytes())).unwrap(), repaired);
        }

        assert_eq!(repair("\u{feff}{}".as_bytes()), b"{}");
        assert_eq!(repair(b"a\xffb"), "a\u{fffd}b".as_bytes());
    }
}
