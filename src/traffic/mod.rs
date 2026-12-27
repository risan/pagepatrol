//! Web analytics: a port of the PagePulse worker (../pagepulse/src).

mod agent;
mod sources;
mod text;
mod time;

use axum::Router;

use crate::app::Shared;

/// `/api/v1/*`, the older `/api/*` aliases, and `/public/<site>`.
pub fn public_routes() -> Router<Shared> {
    Router::new()
}

/// Below `/dashboard/api`. The caller has checked the login and the origin.
pub fn admin_routes() -> Router<Shared> {
    Router::new()
}

pub async fn hourly(_app: &Shared) {}

pub async fn daily(_app: &Shared) {}
