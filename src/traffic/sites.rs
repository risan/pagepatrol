//! The list of websites.

use axum::body::Body;
use axum::extract::State;
use axum::http::{Request, StatusCode};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde::Serialize;
use serde_json::{Value, json};

use super::time::{DAY, next_second, sql_time};
use super::{Answer, Problem, read_object, text};
use crate::app::{App, Shared};
use crate::http::json;

const COLUMNS: &str = "id, name, domain, created_at, popular, public_stats, uptime, uptime_address";

#[derive(Debug, Serialize)]
pub struct Site {
    pub id: String,
    pub name: String,
    pub domain: String,
    pub created_at: String,
    /// 1 when the public list of popular pages is on.
    pub popular: i64,
    /// 1 when the public statistics page is on.
    pub public_stats: i64,
    /// 1 when the website is checked each minute.
    pub uptime: i64,
    pub uptime_address: String,
}

impl Site {
    fn read(row: &Row) -> rusqlite::Result<Site> {
        Ok(Site {
            id: row.get(0)?,
            name: row.get(1)?,
            domain: row.get(2)?,
            created_at: row.get(3)?,
            popular: row.get(4)?,
            public_stats: row.get(5)?,
            uptime: row.get(6)?,
            uptime_address: row.get(7)?,
        })
    }
}

/// By ID, or by domain when no site has that ID.
pub fn find(connection: &Connection, site: &str) -> rusqlite::Result<Option<Site>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM sites WHERE (id = ?1 OR domain = ?1) AND removed_at IS NULL ORDER BY id = ?1 DESC LIMIT 1"
    );

    connection.query_row(&sql, [site], Site::read).optional()
}

/// Only by ID: another site can have this text as its domain.
pub fn find_by_id(connection: &Connection, id: &str) -> rusqlite::Result<Option<Site>> {
    Ok(find(connection, id)?.filter(|site| site.id == id))
}

/// The sites that are not removed.
pub fn list_sites(app: &App) -> Result<Vec<Site>, Problem> {
    let sql = format!("SELECT {COLUMNS} FROM sites WHERE removed_at IS NULL ORDER BY domain ASC");

    Ok(app.db.get(|connection| connection.prepare(&sql)?.query_map([], Site::read)?.collect())?)
}

#[derive(Debug, Serialize)]
pub struct Activity {
    pub id: String,
    pub last_view: Option<String>,
    pub views_24h: i64,
}

/// The last view and the views of 24 hours of each site.
pub async fn activity(app: &App) -> Result<Vec<Activity>, Problem> {
    let now = app.now();
    let bounds = [sql_time(next_second(now)), sql_time(now - DAY)];
    let read = move |connection: &Connection| {
        let mut statement = connection.prepare(
            "SELECT id,
              (SELECT created_at FROM events
                WHERE site = sites.id AND type = 'view' AND created_at < ?1
                ORDER BY created_at DESC LIMIT 1) AS last_view,
              (SELECT COUNT(*) FROM events
                WHERE site = sites.id AND type = 'view' AND created_at >= ?2 AND created_at < ?1) AS views_24h
            FROM sites WHERE removed_at IS NULL",
        )?;
        let rows = statement.query_map(bounds, |row| {
            Ok(Activity { id: row.get(0)?, last_view: row.get(1)?, views_24h: row.get(2)? })
        })?;

        rows.collect()
    };

    Ok(app.db.report(read).await?)
}

/// Adds a site, or brings back a removed one with its old ID, so its reports and counters return. None when the
/// domain is already taken.
fn insert(tx: &Transaction, domain: &str, name: &str, now: i64) -> rusqlite::Result<Option<Site>> {
    // A row added by hand can hold the domain with "www." or capitals.
    let same_domain = "lower(domain) IN (?1, 'www.' || ?1)";
    let restore = format!(
        "UPDATE sites SET removed_at = NULL, popular = 0, public_stats = 0, name = CASE WHEN ?2 = '' THEN name ELSE ?2 END
        WHERE id = (SELECT id FROM sites WHERE {same_domain} AND removed_at IS NOT NULL ORDER BY created_at LIMIT 1)
          AND NOT EXISTS (SELECT 1 FROM sites WHERE {same_domain} AND removed_at IS NULL)
        RETURNING {COLUMNS}"
    );

    if let Some(site) = tx.query_row(&restore, [domain, name], Site::read).optional()? {
        // Version 1 of the database removed a site without this.
        crate::uptime::start_over(tx, &site.id, now)?;

        return Ok(Some(site));
    }

    let insert = format!(
        "INSERT INTO sites (id, name, domain, created_at)
        SELECT ?1, ?2, ?1, ?3
        WHERE NOT EXISTS (SELECT 1 FROM sites WHERE id = ?1 OR {same_domain})
        RETURNING {COLUMNS}"
    );
    let name = if name.is_empty() { domain } else { name };

    tx.query_row(&insert, [domain, name, &sql_time(now)], Site::read).optional()
}

/// Adds a website by what the owner typed, and the project for its errors. An empty name becomes the domain.
pub fn add_site(app: &App, domain: &str, name: &str) -> Result<Site, Problem> {
    let domain = text::domain(domain).ok_or_else(|| Problem::wrong("Enter a domain like example.com"))?;
    let name = text::short_text(name, 64);
    let now = app.now();
    let site = app.db.write(|tx| {
        let site = insert(tx, &domain, &name, now)?;

        if let Some(site) = &site {
            crate::errors::project_for_site(tx, &site.id, &site.name, now)?;
        }

        Ok(site)
    })?;

    site.ok_or_else(|| Problem::Refused(StatusCode::CONFLICT, format!("{domain} is already added").into()))
}

pub async fn index(State(app): State<Shared>) -> Answer {
    Ok(json(StatusCode::OK, &json!({ "sites": list_sites(&app)? })))
}

pub async fn show_activity(State(app): State<Shared>) -> Answer {
    Ok(json(StatusCode::OK, &json!({ "activity": activity(&app).await? })))
}

pub async fn create(State(app): State<Shared>, request: Request<Body>) -> Answer {
    let body = read_object(request).await?;
    let text = |name: &str| body.get(name).and_then(Value::as_str).unwrap_or_default();
    let site = add_site(&app, text("domain"), text("name"))?;

    Ok(json(StatusCode::CREATED, &json!({ "site": site })))
}

/// The site that a change is about.
fn target(app: &App, id: Option<&Value>) -> Result<Site, Problem> {
    let id = id.and_then(Value::as_str).unwrap_or_default();

    app.db.get(|connection| find_by_id(connection, id))?.ok_or_else(Problem::unknown_site)
}

pub async fn change(State(app): State<Shared>, request: Request<Body>) -> Answer {
    let body = read_object(request).await?;
    let site = target(&app, body.get("id"))?;
    let name = body.get("name").map(|name| text::short(Some(name), 64));

    if name.as_deref() == Some("") {
        return Err(Problem::wrong("Enter a name for this site"));
    }

    let flag = |name: &str, problem: &'static str| match body.get(name) {
        None => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(Problem::wrong(problem)),
    };
    let popular = flag("popular", "Invalid public list setting")?;
    let public_stats = flag("public_stats", "Invalid public page setting")?;
    let uptime = flag("uptime", "Invalid uptime setting")?;
    let uptime_address = match body.get("uptime_address") {
        None => None,
        Some(value) => {
            let address = value.as_str().and_then(|text| crate::uptime::clean_address(&site.domain, text));

            Some(address.ok_or_else(|| {
                Problem::wrong("Enter a path such as /health, or a full address such as https://example.com/health")
            })?)
        }
    };

    let is_same = name.is_none() && popular.is_none() && public_stats.is_none();

    if is_same && uptime.is_none() && uptime_address.is_none() {
        return Err(Problem::wrong("Nothing to change"));
    }

    // NULL leaves a value as it is, so an old dashboard tab cannot bring back a setting it did not change.
    let sql = format!(
        "UPDATE sites SET name = COALESCE(?2, name), popular = COALESCE(?3, popular),
          public_stats = COALESCE(?4, public_stats), uptime = COALESCE(?5, uptime),
          uptime_address = COALESCE(?6, uptime_address)
        WHERE id = ?1 AND removed_at IS NULL RETURNING {COLUMNS}"
    );
    let now = app.now();
    let site = app.db.write(|tx| {
        let changed =
            tx.query_row(&sql, params![site.id, name, popular, public_stats, uptime, uptime_address], Site::read)?;

        if (changed.uptime, &changed.uptime_address) != (site.uptime, &site.uptime_address) {
            crate::uptime::start_over(tx, &site.id, now)?;
        }

        Ok(changed)
    })?;

    Ok(json(StatusCode::OK, &json!({ "site": site })))
}

/// Only marks the site: every lookup skips it, so collecting stops and the data stays.
pub async fn remove(State(app): State<Shared>, request: Request<Body>) -> Answer {
    let body = read_object(request).await?;
    let site = target(&app, body.get("id"))?;
    let typed = text::trim(body.get("domain").and_then(Value::as_str).unwrap_or_default()).to_lowercase();

    if typed.is_empty() || typed != site.domain.to_lowercase() {
        return Err(Problem::wrong(format!("Type {} to remove this site", site.domain)));
    }

    let now = app.now();

    app.db.write(|tx| {
        tx.execute(
            "UPDATE sites SET removed_at = ?2, popular = 0, public_stats = 0 WHERE id = ?1 AND removed_at IS NULL",
            [&site.id, &sql_time(now)],
        )?;
        crate::uptime::start_over(tx, &site.id, now)
    })?;

    Ok(json(StatusCode::OK, &json!({ "ok": true })))
}
