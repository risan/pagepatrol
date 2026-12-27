//! Error tracking: a port of the Ooops! worker (../ooops/worker/src).

use axum::Router;

use crate::app::Shared;

/// What is remembered between requests to save reads. Never the only copy of anything.
#[derive(Default)]
pub struct Memory {}

/// `/api/ingest` and `/api/health`.
pub fn public_routes() -> Router<Shared> {
    Router::new()
}

/// `/api/source-maps`: checks the upload token before it reads a body of up to `body_limit` bytes.
pub fn upload_routes(_app: Shared, _body_limit: usize) -> Router<Shared> {
    Router::new()
}

/// Below `/dashboard/api/errors`. The caller has checked the login and the origin.
pub fn admin_routes() -> Router<Shared> {
    Router::new()
}

/// Makes the project that collects the errors of a new website, or links the one that is already there.
pub fn project_for_site(_tx: &rusqlite::Transaction, _site_id: &str, _name: &str, _now: i64) -> rusqlite::Result<()> {
    Ok(())
}

pub async fn every_five_minutes(_app: &Shared) {}

pub async fn daily(_app: &Shared) {}
