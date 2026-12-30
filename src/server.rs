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
use crate::db::{set_state, state};
use crate::http::cut_body;
use crate::{assets, auth, backup, errors, http, mcp, traffic, uptime};

/// Hard caps on what is read into memory. The rest of a larger body is not read. Every handler has a lower limit of its
/// own, so it refuses the first part of such a body too, in the form that its clients expect.
const PUBLIC_BODY: usize = 128 << 10;
const MAP_BODY: usize = 2 << 20;

/// Below `/dashboard/api`, without the login check.
fn owner_api() -> Router<Shared> {
    Router::new()
        .route("/me", get(auth::me))
        .merge(traffic::admin_routes())
        .merge(uptime::admin_routes())
        .nest("/errors", errors::admin_routes())
        // A route and not a fallback: the page's own `/dashboard/{*path}` would win from a fallback.
        .route("/{*path}", any(|| async { http::error(StatusCode::NOT_FOUND, "Not found") }))
}

pub fn router(app: Shared, work: &Arc<Work>) -> Router {
    let api = owner_api()
        // Inside the login check, so nobody without a session makes the server read a large body.
        .layer(from_fn_with_state(MAP_BODY, buffer_body))
        .layer(from_fn_with_state(MAP_BODY, cut_body))
        .layer(from_fn_with_state(app.clone(), auth::require_owner));
    let public = Router::new()
        .route("/dashboard/api/login", post(auth::login))
        .route("/dashboard/api/logout", post(auth::logout))
        .merge(traffic::public_routes())
        .merge(errors::public_routes())
        .layer(from_fn_with_state(PUBLIC_BODY, buffer_body))
        .layer(from_fn_with_state(PUBLIC_BODY, cut_body));

    let routes = Router::new()
        .route("/", get(|| async { Redirect::temporary("/dashboard") }))
        .merge(public)
        // Checks its upload token before it reads the body.
        .merge(errors::upload_routes(app.clone(), MAP_BODY))
        .nest("/dashboard/api", api)
        .route("/dashboard", get(|| async { assets::dashboard("/dashboard") }))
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

    let mut last_hour = 0;

    loop {
        let wait = STEP_MS - app.now().rem_euclid(STEP_MS);

        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(wait as u64)) => {}
            _ = shutdown.cancelled() => return,
        }

        run_due(&app, &mut last_hour).await;
    }
}

/// One step of the scheduled work. It looks at what is not done yet and not at the exact time, so a late step or a
/// restart skips nothing. `last_hour` is the last hour with a step, or 0 after a start.
pub async fn run_due(app: &Shared, last_hour: &mut i64) {
    const HOUR_MS: i64 = 3_600_000;
    const DONE: &str = "daily_done";

    let hour = app.now().div_euclid(HOUR_MS);

    errors::every_five_minutes(app).await;

    if hour == *last_hour {
        return;
    }

    *last_hour = hour;
    traffic::hourly(app).await;

    // From 03:00 UTC, when little happens. What failed is tried again an hour later.
    let day = (hour - 3).div_euclid(24).to_string();
    let done = app.db.get(|connection| state(connection, DONE)).unwrap_or_else(|error| {
        eprintln!("daily work: {error}");

        None
    });

    if done.as_ref() == Some(&day) {
        return;
    }

    let uptime_is_done = uptime::daily(app);
    let salts_are_gone = traffic::daily(app);

    if backup::daily(app).await
        && salts_are_gone
        && uptime_is_done
        && let Err(error) = app.db.write(|tx| set_state(tx, DONE, &day))
    {
        eprintln!("daily work: {error}");
    }
}
