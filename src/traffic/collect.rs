//! What websites send and read: views, likes, clicks, missing pages and counters.

use std::borrow::Cow;

use axum::Router;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, Request, StatusCode, header};
use axum::middleware::map_response;
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::sites::{Site, find};
use super::sources::{Channel, classify, tagged_channel};
use super::time::{MINUTE, day, iso, sql_time};
use super::{Answer, Problem, agent, read_object, text};
use crate::app::{App, Shared};
use crate::assets;
use crate::auth::{hex, random_hex};
use crate::http::{Query, client_ip, json, no_store};

const VIEWS_PER_MINUTE: u32 = 120;
const CLICKS_PER_MINUTE: u32 = 120;
const LIKES_PER_MINUTE: u32 = 30;
const POPULAR_PER_MINUTE: u32 = 120;
const MAX_ENGAGED_MS: f64 = 30.0 * 60.0 * 1000.0;
/// A page that needs longer was asleep, such as on a closed laptop.
const MAX_SPEED_MS: f64 = 2.0 * 60.0 * 1000.0;
const MAX_CLS: f64 = 10.0;
const MAX_DAILY_LIKES: i64 = 10;
const MAX_BATCH_SLUGS: usize = 50;
const MAX_POPULAR_PAGES: usize = 100;

pub fn routes() -> Router<Shared> {
    let read = |handler: axum::routing::MethodRouter<Shared>| handler.options(preflight).fallback(unknown);

    Router::new()
        .route("/script.js", read(get(|| async { assets::tracker() })))
        .route("/api/v1/health", read(get(health)))
        .route("/api/v1/views", read(post(view)))
        // The older name. Ad blockers block it, because it looks like the /api/event of other trackers.
        .route("/api/v1/event", read(post(view)))
        .route("/api/v1/engagement", read(post(engagement)))
        .route("/api/v1/clicks", read(post(click)))
        .route("/api/v1/outbound", read(post(outbound)))
        .route("/api/v1/missing", read(post(missing)))
        .route("/api/v1/likes", read(post(like)))
        .route("/api/v1/stats", read(get(stats)))
        .route("/api/v1/stats/batch", read(get(batch_stats)))
        .route("/api/v1/popular", read(get(popular)))
        .route("/api/v1/{*path}", read(any(unknown)))
        // Older routes, for a website that does not use /script.js yet.
        .route("/api/views", read(post(old_view)))
        .route("/api/likes", read(post(old_like)))
        .route("/api/stats", read(get(old_stats)))
        .layer(map_response(public_headers))
}

async fn public_headers(mut response: Response) -> Response {
    // A cache must not keep a failure.
    if response.status().is_server_error() {
        response = no_store(response);
    }

    let headers = response.headers_mut();

    headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    headers.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, OPTIONS"));
    headers.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("Content-Type"));

    response
}

pub async fn preflight() -> Response {
    public_headers(StatusCode::NO_CONTENT.into_response()).await
}

pub async fn unknown() -> Response {
    public_headers((StatusCode::NOT_FOUND, "Not Found").into_response()).await
}

/// As the browser or the proxy in front sent it: names of cities and browsers can have letters outside of ASCII.
fn header_text<'a>(headers: &'a HeaderMap, name: &str) -> Cow<'a, str> {
    headers.get(name).map(|value| String::from_utf8_lossy(value.as_bytes())).unwrap_or_default()
}

pub fn check_limit(app: &App, headers: &HeaderMap, kind: &str, limit: u32) -> Result<(), Problem> {
    if app.limits.allow(kind, client_ip(headers), limit, app.now()) {
        return Ok(());
    }

    Err(Problem::Refused(StatusCode::TOO_MANY_REQUESTS, "Rate limit exceeded".into()))
}

/// The site of a request. The older routes may leave it out.
fn known_site(app: &App, name: &str, old: bool) -> Result<Site, Problem> {
    let name = text::short_text(name, 253);
    let name = if name.is_empty() && old { &app.config.default_site } else { &name };

    if name.is_empty() {
        return Err(Problem::wrong("Missing site"));
    }

    app.db.get(|connection| find(connection, name))?.ok_or_else(|| Problem::wrong("Unknown site"))
}

struct Ingest {
    body: Map<String, Value>,
    site: Site,
    headers: HeaderMap,
}

impl Ingest {
    /// The checks of every route that writes: the rate limit first, before any other work, then the body, the site,
    /// and an Origin that belongs to the site.
    async fn read(app: &App, request: Request<Body>, kind: &str, limit: u32, old: bool) -> Result<Ingest, Problem> {
        check_limit(app, request.headers(), kind, limit)?;

        let headers = request.headers().clone();
        let body = read_object(request).await?;
        let site = known_site(app, body.get("site").and_then(Value::as_str).unwrap_or_default(), old)?;

        if !text::origin_matches(&header_text(&headers, "origin"), &site.domain) {
            return Err(Problem::Refused(StatusCode::FORBIDDEN, "Origin not allowed".into()));
        }

        Ok(Ingest { body, site, headers })
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.body.get(name).and_then(Value::as_str)
    }

    /// NaN when it is no number. A number can come as text.
    fn number(&self, name: &str) -> f64 {
        match self.body.get(name) {
            Some(Value::Number(number)) => number.as_f64().unwrap_or(f64::NAN),
            Some(Value::String(text)) => text::trim(text).parse().unwrap_or(f64::NAN),
            _ => f64::NAN,
        }
    }

    fn agent(&self) -> String {
        header_text(&self.headers, "user-agent").to_ascii_lowercase()
    }

    fn is_bot(&self) -> bool {
        let purpose = ["purpose", "sec-purpose"]
            .into_iter()
            .map(|name| header_text(&self.headers, name))
            .find(|purpose| !purpose.is_empty())
            .unwrap_or_default();

        purpose.to_ascii_lowercase().contains("prefetch") || agent::is_bot(&self.agent())
    }

    /// The same for one person, website and UTC day. Tomorrow's salt makes another one, and today's is deleted then,
    /// so nobody can follow a person over days.
    fn visitor(&self, tx: &Transaction, now: i64) -> rusqlite::Result<String> {
        let mut hash = Sha256::new();
        let agent = header_text(&self.headers, "user-agent");

        for part in [&daily_salt(tx, now)?, "|", &self.site.id, "|", client_ip(&self.headers), "|", &agent] {
            hash.update(part.as_bytes());
        }

        Ok(hex(&hash.finalize()[..8]))
    }

    fn place(&self) -> Place {
        let country = header_text(&self.headers, "cf-ipcountry");
        // XX is an unknown country, and T1 the Tor network.
        let is_code = country == "T1"
            || (country.len() == 2 && country != "XX" && country.bytes().all(|byte| byte.is_ascii_uppercase()));
        let city = text::short_text(&header_text(&self.headers, "cf-ipcity"), 128);

        Place {
            country: is_code.then(|| country.into_owned()),
            city: Some(city).filter(|city| !city.is_empty() && !text::has_control(city)),
            agent: agent::parse(&self.agent()),
        }
    }
}

struct Place {
    country: Option<String>,
    city: Option<String>,
    agent: agent::Agent,
}

/// The salt of a UTC day. The first request of a day makes it, and deletes the older ones.
fn daily_salt(tx: &Transaction, now: i64) -> rusqlite::Result<String> {
    let today = day(now);
    let saved = tx.query_row("SELECT salt FROM salts WHERE day = ?1", [&today], |row| row.get(0)).optional()?;

    if let Some(salt) = saved {
        return Ok(salt);
    }

    let salt = random_hex(16);

    tx.execute("DELETE FROM salts WHERE day < ?1", [&today])?;
    tx.execute("INSERT INTO salts (day, salt) VALUES (?1, ?2)", [&today, &salt])?;

    Ok(salt)
}

#[derive(Default, Serialize)]
struct Counts {
    views: i64,
    likes: i64,
}

impl Counts {
    fn read(row: &rusqlite::Row) -> rusqlite::Result<Counts> {
        Ok(Counts { views: row.get(0)?, likes: row.get(1)? })
    }

    fn of_page(connection: &Connection, site: &str, slug: &str) -> rusqlite::Result<Counts> {
        let sql = "SELECT views, likes FROM page_stats WHERE site = ?1 AND slug = ?2";

        Ok(connection.query_row(sql, [site, slug], Counts::read).optional()?.unwrap_or_default())
    }
}

async fn health(State(app): State<Shared>) -> Answer {
    Ok(json(StatusCode::OK, &json!({ "status": "ok", "time": iso(app.now()) })))
}

async fn view(State(app): State<Shared>, request: Request<Body>) -> Answer {
    record_view(&app, request, false).await
}

async fn old_view(State(app): State<Shared>, request: Request<Body>) -> Answer {
    record_view(&app, request, true).await
}

/// Stores every view, but the public counter gets only the visitor's first one of the day.
async fn record_view(app: &App, request: Request<Body>, old: bool) -> Answer {
    let ingest = Ingest::read(app, request, "views", VIEWS_PER_MINUTE, old).await?;
    let own_slug = text::slug(ingest.text("slug").unwrap_or_default());
    let path = match ingest.text("path").and_then(text::path) {
        Some(path) => path,
        None if old && !own_slug.is_empty() => format!("/{own_slug}/"),
        None => return Err(Problem::wrong("Invalid or missing path")),
    };
    let slug = if own_slug.is_empty() { text::slug_from_path(&path) } else { own_slug };
    let site = &ingest.site.id;

    if slug.is_empty() {
        return Err(Problem::wrong("Invalid slug"));
    }

    if ingest.is_bot() {
        let Counts { views, likes } = app.db.get(|connection| Counts::of_page(connection, site, &slug))?;

        return Ok(json(
            StatusCode::OK,
            &json!({ "ok": true, "id": null, "views": views, "likes": likes, "ignored": "bot" }),
        ));
    }

    let tag = |name| ingest.text(name).and_then(text::utm);
    let utm_source = tag("utm_source").or_else(|| tag("ref"));
    let mut source = classify(ingest.text("referrer"), &ingest.site.domain);

    if let (Channel::Direct, Some(tag)) = (source.channel, &utm_source) {
        source.channel = tagged_channel(tag);
        source.referrer = tag.clone();
    }

    let now = app.now();
    let at = sql_time(now);
    let Place { country, city, agent } = ingest.place();
    let (id, Counts { views, likes }) = app.db.write(|tx| {
        let visitor = ingest.visitor(tx, now)?;
        // The counter goes first: once the event is stored, the visitor was here.
        let counts = tx.query_row(
            "INSERT INTO page_stats (site, slug, views, likes, updated_at)
            VALUES (?1, ?2, NOT EXISTS (
              SELECT 1 FROM events WHERE visitor_hash = ?3 AND slug = ?2 AND type = 'view'
            ), 0, ?4)
            ON CONFLICT(site, slug) DO UPDATE SET views = views + excluded.views, updated_at = excluded.updated_at
            RETURNING views, likes",
            [site, &slug, &visitor, &at],
            Counts::read,
        )?;

        tx.execute(
            "INSERT INTO events (
              site, type, slug, path, referrer, source_group, country, city,
              browser, os, device, visitor_hash, utm_source, utm_medium, utm_campaign, created_at
            ) VALUES (?1, 'view', ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                site,
                slug,
                path,
                source.referrer,
                source.channel.name(),
                country,
                city,
                agent.browser,
                agent.os,
                agent.device,
                visitor,
                utm_source,
                tag("utm_medium"),
                tag("utm_campaign"),
                at,
            ],
        )?;

        Ok((tx.last_insert_rowid(), counts))
    })?;

    Ok(json(StatusCode::OK, &json!({ "ok": true, "id": id, "views": views, "likes": likes })))
}

async fn like(State(app): State<Shared>, request: Request<Body>) -> Answer {
    record_like(&app, request, false).await
}

async fn old_like(State(app): State<Shared>, request: Request<Body>) -> Answer {
    record_like(&app, request, true).await
}

/// Adds at most what is left of the visitor's daily likes for this page.
async fn record_like(app: &App, request: Request<Body>, old: bool) -> Answer {
    let ingest = Ingest::read(app, request, "likes", LIKES_PER_MINUTE, old).await?;
    let sent_path = ingest.text("path").and_then(text::path);
    let mut slug = text::slug(ingest.text("slug").unwrap_or_default());

    if let (true, Some(path)) = (slug.is_empty(), &sent_path) {
        slug = text::slug_from_path(path);
    }

    if slug.is_empty() {
        return Err(Problem::wrong("Invalid or missing slug"));
    }

    let path = sent_path.unwrap_or_else(|| format!("/{slug}/"));
    // NaN becomes 0.
    let count = (ingest.number("count") as i64).clamp(1, MAX_DAILY_LIKES);
    let site = &ingest.site.id;
    let now = app.now();
    let at = sql_time(now);
    let Place { country, city, agent } = ingest.place();
    let Counts { views, likes } = app.db.write(|tx| {
        let visitor = ingest.visitor(tx, now)?;
        let used: i64 = tx.query_row(
            "SELECT COALESCE(SUM(value), 0) FROM events
            WHERE visitor_hash = ?3 AND slug = ?2 AND site = ?1 AND type = 'like'",
            [site, &slug, &visitor],
            |row| row.get(0),
        )?;
        let added = count.min(MAX_DAILY_LIKES - used).max(0);

        if added > 0 {
            tx.execute(
                "INSERT INTO events (
                  site, type, slug, path, referrer, source_group, country, city,
                  browser, os, device, visitor_hash, value, created_at
                ) VALUES (?1, 'like', ?2, ?3, 'direct', 'direct', ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![site, slug, path, country, city, agent.browser, agent.os, agent.device, visitor, added, at],
            )?;
        }

        tx.query_row(
            "INSERT INTO page_stats (site, slug, views, likes, updated_at) VALUES (?1, ?2, 0, ?3, ?4)
            ON CONFLICT(site, slug) DO UPDATE SET likes = likes + excluded.likes, updated_at = excluded.updated_at
            RETURNING views, likes",
            params![site, slug, added, at],
            Counts::read,
        )
    })?;

    Ok(json(StatusCode::OK, &json!({ "ok": true, "views": views, "likes": likes })))
}

/// A visit to the site's 404 page. It is stored without a visitor hash and never counts as a view.
async fn missing(State(app): State<Shared>, request: Request<Body>) -> Answer {
    let ingest = Ingest::read(&app, request, "views", VIEWS_PER_MINUTE, false).await?;
    let path = ingest.text("path").and_then(text::path).ok_or_else(|| Problem::wrong("Invalid or missing path"))?;

    if !ingest.is_bot() {
        let referrer = ingest.text("referrer");
        let source = classify(referrer, &ingest.site.domain);
        // For a link on the site itself, the page that holds it is what the owner needs.
        let page = match source.channel {
            Channel::Internal => referrer
                .and_then(|referrer| url::Url::parse(text::trim(referrer)).ok())
                .and_then(|url| text::path(url.path())),
            _ => None,
        };
        let linked_from = page.unwrap_or(source.referrer);

        // The slug is fixed: a missing page has no counter, and its path can clean to nothing.
        app.db.write(|tx| {
            tx.execute(
                "INSERT INTO events (site, type, slug, path, referrer, source_group, created_at)
                VALUES (?1, 'missing', 'missing', ?2, ?3, ?4, ?5)",
                [&ingest.site.id, &path, &linked_from, source.channel.name(), &sql_time(app.now())],
            )
        })?;
    }

    Ok(StatusCode::NO_CONTENT.into_response())
}

fn view_id(ingest: &Ingest) -> Result<i64, Problem> {
    const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
    let id = ingest.number("id");

    if id.fract() == 0.0 && (1.0..=MAX_SAFE_INTEGER).contains(&id) {
        return Ok(id as i64);
    }

    Err(Problem::wrong("Invalid id"))
}

async fn engagement(State(app): State<Shared>, request: Request<Body>) -> Answer {
    let ingest = Ingest::read(&app, request, "views", VIEWS_PER_MINUTE, false).await?;
    // Who leaves before the answer to the view has no id yet, and names the path of a view that just came.
    let path = ingest.text("path").and_then(text::path).filter(|_| !ingest.body.contains_key("id"));
    let id = if path.is_some() { None } else { Some(view_id(&ingest)?) };
    // NaN becomes 0.
    let engaged_ms = text::round(ingest.number("engaged_ms").clamp(0.0, MAX_ENGAGED_MS));
    let scroll_depth = match ingest.body.get("scroll_depth") {
        Some(Value::Number(depth)) => depth.as_f64().map(|depth| text::round(depth.clamp(0.0, 100.0))),
        _ => None,
    };
    // Without a value when the browser did not measure it, or it makes no sense.
    let speed = |name, max| Some(ingest.number(name)).filter(|value| (0.0..=max).contains(value));
    let lcp = speed("lcp", MAX_SPEED_MS).map(text::round);
    let inp = speed("inp", MAX_SPEED_MS).map(text::round);
    let cls = speed("cls", MAX_CLS).map(|cls| (cls * 1000.0).round() / 1000.0);
    let now = app.now();

    // Messages can arrive in another order. The newest one has the longest time, and its speed counts: the click response
    // can also become lower.
    app.db.write(|tx| {
        tx.execute(
            "UPDATE events
            SET
              engaged_ms = MAX(COALESCE(engaged_ms, 0), ?1),
              scroll_depth = CASE
                WHEN ?2 IS NULL THEN scroll_depth
                ELSE MAX(COALESCE(scroll_depth, 0), ?2)
              END,
              lcp_ms = IIF(?1 >= COALESCE(engaged_ms, 0), COALESCE(?6, lcp_ms), COALESCE(lcp_ms, ?6)),
              inp_ms = IIF(?1 >= COALESCE(engaged_ms, 0), COALESCE(?7, inp_ms), COALESCE(inp_ms, ?7)),
              cls = IIF(?1 >= COALESCE(engaged_ms, 0), COALESCE(?8, cls), COALESCE(cls, ?8))
            WHERE id = COALESCE(?3, (
                SELECT MAX(id) FROM events
                WHERE visitor_hash = ?5 AND site = ?4 AND type = 'view' AND path = ?9 AND created_at >= ?10
                  AND engaged_ms IS NULL
              )) AND site = ?4 AND visitor_hash = ?5 AND type = 'view'",
            params![
                engaged_ms,
                scroll_depth,
                id,
                ingest.site.id,
                ingest.visitor(tx, now)?,
                lcp,
                inp,
                cls,
                path,
                sql_time(now - MINUTE),
            ],
        )
    })?;

    // The same answer for the view of another visitor: the caller must not learn whose it is.
    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Keeps only the page and the kind of visitor, without the visitor hash.
async fn outbound(State(app): State<Shared>, request: Request<Body>) -> Answer {
    let ingest = Ingest::read(&app, request, "views", VIEWS_PER_MINUTE, false).await?;
    let id = view_id(&ingest)?;
    let destination = ingest
        .text("destination")
        .filter(|destination| text::is_destination(destination, &ingest.site.domain))
        .ok_or_else(|| Problem::wrong("Invalid destination"))?;
    let now = app.now();

    app.db.write(|tx| {
        tx.execute(
            "INSERT INTO events (site, type, slug, path, referrer, source_group, country, city, browser, os, device,
              created_at)
            SELECT site, 'outbound', slug, ?1, referrer, source_group, country, city, browser, os, device, ?5
            FROM events WHERE id = ?2 AND site = ?3 AND visitor_hash = ?4 AND type = 'view'",
            params![destination, id, ingest.site.id, ingest.visitor(tx, now)?, sql_time(now)],
        )
    })?;

    Ok(StatusCode::NO_CONTENT.into_response())
}

/// Unlike outbound clicks, these keep the visitor hash and the campaign tags of the view: the owner needs to know how
/// many people clicked, and which campaign brought them. They also keep its time, so a click and its visitor are
/// always in the same report.
async fn click(State(app): State<Shared>, request: Request<Body>) -> Answer {
    // A limit of their own: many clicks must not use up the one of the page views.
    let ingest = Ingest::read(&app, request, "clicks", CLICKS_PER_MINUTE, false).await?;
    let id = view_id(&ingest)?;
    let name = ingest.text("name").and_then(text::button).ok_or_else(|| Problem::wrong("Invalid name"))?;
    let now = app.now();

    app.db.write(|tx| {
        tx.execute(
            "INSERT INTO events (site, type, slug, path, referrer, source_group, country, city, browser, os, device,
              visitor_hash, utm_source, utm_medium, utm_campaign, created_at)
            SELECT site, 'click', slug, ?1, referrer, source_group, country, city, browser, os, device,
              visitor_hash, utm_source, utm_medium, utm_campaign, created_at
            FROM events WHERE id = ?2 AND site = ?3 AND visitor_hash = ?4 AND type = 'view'",
            params![name, id, ingest.site.id, ingest.visitor(tx, now)?],
        )
    })?;

    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn stats(State(app): State<Shared>, request: Request<Body>) -> Answer {
    page_stats(&app, &Query::of(&request), false)
}

async fn old_stats(State(app): State<Shared>, request: Request<Body>) -> Answer {
    page_stats(&app, &Query::of(&request), true)
}

fn page_stats(app: &App, query: &Query, old: bool) -> Answer {
    let site = known_site(app, query.get("site").unwrap_or_default(), old)?.id;
    let slug = text::slug(query.get("slug").unwrap_or_default());

    if slug.is_empty() {
        return Err(Problem::wrong("Missing slug parameter"));
    }

    let Counts { views, likes } = app.db.get(|connection| Counts::of_page(connection, &site, &slug))?;

    Ok(json(StatusCode::OK, &json!({ "site": site, "slug": slug, "views": views, "likes": likes })))
}

async fn batch_stats(State(app): State<Shared>, request: Request<Body>) -> Answer {
    let query = Query::of(&request);
    let site = known_site(&app, query.get("site").unwrap_or_default(), false)?.id;
    let slugs = query.get("slugs").unwrap_or_default().split(',').map(text::slug).filter(|slug| !slug.is_empty());
    let mut stats = Map::new();

    app.db.get(|connection| {
        let mut statement = connection.prepare("SELECT views, likes FROM page_stats WHERE site = ?1 AND slug = ?2")?;

        for slug in slugs.take(MAX_BATCH_SLUGS) {
            if let Some(counts) = statement.query_row([&site, &slug], Counts::read).optional()? {
                stats.insert(slug, json!(counts));
            }
        }

        Ok(())
    })?;

    Ok(json(StatusCode::OK, &json!({ "site": site, "stats": stats })))
}

async fn popular(State(app): State<Shared>, request: Request<Body>) -> Response {
    let headers = request.headers();
    let answer = popular_pages(&app, headers, &Query::of(&request)).await;

    // The owner can switch the list off at any time.
    no_store(answer.into_response())
}

/// The most viewed pages of a site that switched the list on.
async fn popular_pages(app: &App, headers: &HeaderMap, query: &Query) -> Answer {
    #[derive(Serialize)]
    struct Page {
        slug: String,
        #[serde(flatten)]
        counts: Counts,
    }

    check_limit(app, headers, "popular", POPULAR_PER_MINUTE)?;

    let site = known_site(app, query.get("site").unwrap_or_default(), false)?;

    if site.popular != 1 {
        return Err(Problem::Refused(StatusCode::FORBIDDEN, "The list of popular pages is off for this site".into()));
    }

    let limit = match query.get("limit").unwrap_or_default().trim().parse::<f64>() {
        Ok(limit) if limit.is_finite() => (limit as usize).clamp(1, MAX_POPULAR_PAGES),
        _ => 10,
    };
    let prefix = query.get("prefix").unwrap_or_default();
    // A slash at the start is ignored, here and in a stored ID.
    let prefix = text::slug(prefix.trim_start_matches(|c: char| c.is_whitespace() || c == '/'));
    let pages = app.db.get(|connection| {
        // Page IDs hold only ASCII below DEL, so each range is an exact prefix that the index can use.
        let mut statement = connection.prepare(
            "SELECT views, likes, slug FROM page_stats
            WHERE site = ?1 AND (
              (slug >= ?2 AND slug < ?2 || char(127)) OR (slug >= '/' || ?2 AND slug < '/' || ?2 || char(127))
            )
            ORDER BY views DESC, likes DESC, slug ASC LIMIT ?3",
        )?;
        let pages = statement.query_map(params![site.id, prefix, limit as i64], |row| {
            Ok(Page { counts: Counts::read(row)?, slug: row.get(2)? })
        })?;

        pages.collect::<rusqlite::Result<Vec<_>>>()
    })?;

    Ok(json(StatusCode::OK, &json!({ "site": site.id, "pages": pages })))
}
