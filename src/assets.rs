//! The built web files, embedded by build.rs. None of them holds data, so they need no login.

use axum::body::{Body, Bytes};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

struct Asset {
    path: &'static str,
    content_type: &'static str,
    gzip: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/assets.rs"));

const PAGE_POLICY: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
     font-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'; object-src 'none'";
/// Vite puts a hash of the content in the names of the files in this folder.
const HASHED: &str = "dashboard/build/";
const PAGE: &str = "dashboard/index.html";

/// `cache` is the Cache-Control of a file whose name stays the same when its content changes.
fn serve(path: &str, cache: &'static str) -> Option<Response> {
    let index = ASSETS.binary_search_by(|asset| asset.path.cmp(path)).ok()?;
    let asset = &ASSETS[index];
    let cache = if path.starts_with(HASHED) { "public, max-age=31536000, immutable" } else { cache };

    // Every browser reads gzip, so there is no second, larger copy.
    Some(
        (
            [
                (header::CONTENT_TYPE, asset.content_type),
                (header::CONTENT_ENCODING, "gzip"),
                (header::CACHE_CONTROL, cache),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            Body::from(Bytes::from_static(asset.gzip)),
        )
            .into_response(),
    )
}

/// `/dashboard` and everything below it that is not the API: a file, or the page, which has its own router.
pub fn dashboard(path: &str) -> Response {
    let path = path.trim_start_matches('/');

    if path != PAGE
        && let Some(response) = serve(path, "public, max-age=86400")
    {
        return response;
    }

    if path.starts_with(HASHED) {
        return StatusCode::NOT_FOUND.into_response();
    }

    let Some(mut response) = serve(PAGE, "no-cache") else {
        return (StatusCode::NOT_FOUND, "This build has no dashboard: run scripts/build-web.sh first.\n")
            .into_response();
    };
    let headers = response.headers_mut();

    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(PAGE_POLICY));
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("same-origin"));

    response
}

/// The tracker, for other websites.
pub fn tracker() -> Response {
    // After the hour a browser still uses its copy at once, and gets the new one for the next page.
    serve("script.js", "public, max-age=3600, stale-while-revalidate=604800")
        .unwrap_or_else(|| StatusCode::NOT_FOUND.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_sorted_as_the_search_needs() {
        assert!(ASSETS.is_sorted_by_key(|asset| asset.path));
    }

    #[test]
    fn the_tracker_is_small_and_never_waits_for_a_newer_copy() {
        // Needs scripts/build-web.sh first.
        if ASSETS.is_empty() {
            return;
        }

        let response = tracker();
        let script = ASSETS.iter().find(|asset| asset.path == "script.js").unwrap();

        assert_eq!(response.headers()[header::CACHE_CONTROL], "public, max-age=3600, stale-while-revalidate=604800");
        assert_eq!(response.headers()[header::CONTENT_ENCODING], "gzip");
        assert!(script.gzip.len() < 3000, "{} bytes", script.gzip.len());
    }

    #[test]
    fn every_address_of_the_page_has_its_policy_and_is_never_kept() {
        // Needs scripts/build-web.sh first.
        if ASSETS.is_empty() {
            return;
        }

        for path in ["/dashboard", "/dashboard/", "/dashboard/index.html", "/dashboard/errors/5"] {
            let response = dashboard(path);

            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-cache", "{path}");
            assert_eq!(response.headers()[header::CONTENT_SECURITY_POLICY], PAGE_POLICY, "{path}");
            assert_eq!(response.headers()[header::X_FRAME_OPTIONS], "DENY", "{path}");
        }

        assert_eq!(dashboard("/dashboard/build/gone.js").status(), StatusCode::NOT_FOUND);
    }
}
