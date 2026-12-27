//! The router, and the loop of the scheduled work.

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{Next, from_fn, from_fn_with_state};
use axum::response::{Redirect, Response};
use axum::routing::{any, get, post};
use mcp_starter::server::buffer_body;
use mcp_starter::work::Work;
use tokio_util::sync::CancellationToken;

use crate::app::Shared;
use crate::{assets, auth, backup, errors, http, mcp, traffic};

/// Hard caps on what is read into memory. The handlers check their own, lower limits and answer those politely.
const PUBLIC_BODY: usize = 128 << 10;
const MAP_BODY: usize = 2 << 20;

/// Below `/dashboard/api`, without the login check.
fn owner_api() -> Router<Shared> {
    Router::new()
        .route("/me", get(auth::me))
        .merge(traffic::admin_routes())
        .nest("/errors", errors::admin_routes())
        // A route and not a fallback: the page's own `/dashboard/{*path}` would win from a fallback.
        .route("/{*path}", any(|| async { http::error(StatusCode::NOT_FOUND, "Not found") }))
}

pub fn router(app: Shared, work: &Arc<Work>) -> Router {
    let api = owner_api()
        // Inside the login check, so nobody without a session makes the server read a large body.
        .layer(from_fn_with_state(MAP_BODY, buffer_body))
        .layer(from_fn_with_state(app.clone(), auth::require_owner));
    let public = Router::new()
        .route("/dashboard/api/login", post(auth::login))
        .route("/dashboard/api/logout", post(auth::logout))
        .merge(traffic::public_routes())
        .merge(errors::public_routes())
        .layer(from_fn_with_state(PUBLIC_BODY, buffer_body));

    let routes = Router::new()
        .route("/", get(|| async { Redirect::temporary("/dashboard") }))
        .route("/script.js", get(|| async { assets::public_script("script.js") }))
        .merge(public)
        // Checks its upload token before it reads the body.
        .merge(errors::upload_routes(app.clone(), MAP_BODY))
        .nest("/dashboard/api", api)
        .route("/dashboard", get(|| async { assets::dashboard("/dashboard/index.html") }))
        .route("/dashboard/{*path}", any(|request: Request| async move { assets::dashboard(request.uri().path()) }))
        .layer(from_fn(private_api))
        .with_state(app.clone());

    // OAuth needs the public address: assistants compare it.
    if app.config.public_url.is_empty() {
        return routes;
    }

    let tools_api = owner_api().with_state(app.clone());

    routes.merge(mcp::router(app, tools_api, work.clone()))
}

/// Answers of the dashboard API hold the owner's data, so no cache may keep them.
async fn private_api(request: Request, next: Next) -> Response {
    let private = request.uri().path().starts_with("/dashboard/api");
    let mut response = next.run(request).await;

    if private {
        let headers = response.headers_mut();

        headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
        headers.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    }

    response
}

/// Runs the scheduled work every five minutes, on the clock's five minutes, until `shutdown`.
pub async fn schedule(app: Shared, shutdown: CancellationToken) {
    const STEP_MS: i64 = 5 * 60_000;

    loop {
        let now = app.now();
        let wait = STEP_MS - now.rem_euclid(STEP_MS);

        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(wait as u64)) => {}
            _ = shutdown.cancelled() => return,
        }

        let slot = (now + wait).div_euclid(STEP_MS);

        errors::every_five_minutes(&app).await;

        // 12 steps are an hour.
        if slot % 12 == 0 {
            traffic::hourly(&app).await;
        }

        // 03:00 UTC, when little happens.
        if slot % 288 == 36 {
            errors::daily(&app).await;
            traffic::daily(&app).await;
            backup::daily(&app).await;
        }
    }
}
