//! The apps that report errors: their keys, limits and upload tokens.

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use rusqlite::{Connection, OptionalExtension, Transaction, params_from_iter};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::client_version::{LATEST, add_client};
use super::json::{cut, integer_from, make_flag, make_json, object, objects, units};
use super::{MINUTE_MS, Problem, RETENTION_DAYS, Reply, cleanup, day_of};
use crate::app::{App, Shared};
use crate::auth::{hex, random_hex};
use crate::http::{self, json as answer};

const MAX_NAME: usize = 100;
const MAX_CAP: i64 = 1_000_000;
const MAX_ALERT_ENVIRONMENTS: usize = 10;
const MAX_ENVIRONMENT: usize = 200;
const CAPS: [(&str, i64); 3] = [("daily_item_cap", 5000), ("daily_new_issue_cap", 200), ("max_issues", 2000)];
const BAD_ADDRESS: &str = "address must be a host such as shop.example.com";
const TOKEN_PREFIX: &str = "ooops_";
/// A build uploads its maps minutes before it is live. Its release is the next one then: a wrong email is better than
/// an error that nobody hears about.
pub const DEPLOY_MS: i64 = 10 * MINUTE_MS;
/// Never the token hash itself: answers only say whether there is one.
const COLUMNS: &str = "id, name, address, site_id, public_key, daily_item_cap, daily_new_issue_cap, max_issues,
  created_at, alert_environments, upload_token_hash IS NOT NULL AS has_upload_token";

/// Whether "resolved in the next release" is possible for `p`, by the same rule as the change itself. `?1` is now.
pub fn has_releases() -> String {
    format!(
        "(p.releases != '[]' OR EXISTS (SELECT 1 FROM source_maps m
           WHERE m.project_id = p.id AND m.created_at <= ?1 - {DEPLOY_MS})) AS has_releases"
    )
}

pub fn hash_token(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

/// Whether `token` looks like an upload token at all.
pub fn is_token(token: &str) -> bool {
    token.strip_prefix(TOKEN_PREFIX).is_some_and(|digits| {
        digits.len() == 64 && digits.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    })
}

fn view(mut project: Map<String, Value>) -> Map<String, Value> {
    make_json(&mut project, "alert_environments");
    make_flag(&mut project, "has_upload_token");

    project
}

/// `{projects, latest_client}`, with today's usage of each project.
pub fn list(app: &App) -> Result<Value, Problem> {
    let now = app.now();
    let today = day_of(now);
    let sql = format!(
        "SELECT p.id, p.name, p.address, p.site_id, p.public_key, p.daily_item_cap, p.daily_new_issue_cap,
           p.max_issues, p.created_at, p.alert_environments, p.upload_token_hash IS NOT NULL AS has_upload_token,
           COALESCE(u.items, 0) AS today_items, COALESCE(u.dropped, 0) AS today_dropped, c.client, {}
         FROM projects p LEFT JOIN usage_daily u ON u.day = ?2 AND u.project_id = p.id
           LEFT JOIN (SELECT project_id, MAX(client) AS client FROM usage_daily WHERE day >= ?3 GROUP BY project_id) c
             ON c.project_id = p.id
         ORDER BY p.name",
        has_releases()
    );
    let mut projects = app.db.get(|connection| objects(connection, &sql, [now, today, today - RETENTION_DAYS + 1]))?;

    for project in &mut projects {
        *project = view(std::mem::take(project));
        make_flag(project, "has_releases");
        add_client(project);
    }

    Ok(json!({ "projects": projects, "latest_client": LATEST }))
}

fn project_name(value: &Value) -> Result<String, Problem> {
    let name = value.as_str().unwrap_or_default().trim();

    if name.is_empty() || units(name) > MAX_NAME {
        return Err(Problem::bad(format!("name must be 1 to {MAX_NAME} characters")));
    }

    Ok(name.to_string())
}

/// The host of a website. A pasted link counts too, and "" means no website.
fn site_address(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();

    if text.is_empty() {
        return Some(String::new());
    }

    let lower = text.to_ascii_lowercase();
    let after_scheme = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"));
    let is_link = after_scheme.is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'));

    // Else the scheme of ftp://example.com would become the host.
    if !is_link && !starts_with_host(text) {
        return None;
    }

    let url = url::Url::parse(&if is_link { text.to_string() } else { format!("https://{text}") }).ok()?;
    let host = url.host_str()?;
    let is_label = |label: &str| {
        let edge = |byte: Option<&u8>| byte.is_some_and(|byte| *byte != b'-');
        let bytes = label.as_bytes();

        bytes.len() <= 63
            && edge(bytes.first())
            && edge(bytes.last())
            && bytes.iter().all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-'))
    };

    if host.len() > 253 || !host.split('.').all(is_label) {
        return None;
    }

    Some(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    })
}

/// `host` or `host:port`, and then nothing or a path.
fn starts_with_host(text: &str) -> bool {
    let end = text.find(['/', '?', '#']).unwrap_or(text.len());
    let (host, port) = text[..end].split_once(':').unwrap_or((&text[..end], "0"));

    !host.is_empty()
        && !host.contains(|c: char| c.is_whitespace() || c == '@' || c == '\\')
        && !port.is_empty()
        && port.bytes().all(|byte| byte.is_ascii_digit())
}

fn cap(field: &str, value: &Value) -> Result<i64, Problem> {
    integer_from(value, 1, MAX_CAP)
        .ok_or_else(|| Problem::bad(format!("{field} must be an integer from 1 to {MAX_CAP}")))
}

/// Tells a taken name or website from other errors.
fn taken_problem(error: rusqlite::Error) -> Problem {
    let text = error.to_string();

    if text.contains("UNIQUE constraint failed: projects.name") {
        return Problem::Refused(StatusCode::CONFLICT, "a project with this name exists".to_string());
    }

    if text.contains("UNIQUE constraint failed: projects.site_id") {
        return has_project_already();
    }

    error.into()
}

/// The new project. `fields`: `name`, and maybe `address`, the caps and the `site_id` of its website. With only a
/// `site_id` it is the project that a new website gets.
pub fn create(app: &App, fields: &Map<String, Value>) -> Result<Value, Problem> {
    if let (Some(Value::String(site)), 1) = (fields.get("site_id"), fields.len()) {
        return create_for_site(app, site);
    }

    let name = project_name(fields.get("name").unwrap_or(&Value::Null))?;
    let address = match fields.get("address") {
        Some(value) => site_address(value).ok_or_else(|| Problem::bad(BAD_ADDRESS))?,
        None => String::new(),
    };
    let site = match fields.get("site_id") {
        None | Some(Value::Null) => None,
        Some(Value::String(site)) => Some(site),
        Some(_) => return Err(Problem::bad("site_id must be a text")),
    };
    let mut caps = CAPS.map(|(_, default)| default);

    for (index, (field, _)) in CAPS.iter().enumerate() {
        if let Some(value) = fields.get(*field) {
            caps[index] = cap(field, value)?;
        }
    }

    let now = app.now();
    let sql = format!(
        "INSERT INTO projects (name, address, site_id, public_key, daily_item_cap, daily_new_issue_cap, max_issues,
           created_at)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8
         WHERE ?3 IS NULL OR EXISTS (SELECT 1 FROM sites WHERE id = ?3 AND removed_at IS NULL)
         RETURNING {COLUMNS}"
    );
    let project = app
        .db
        .write(|tx| {
            tx.query_row(&sql, (name, address, site, random_hex(16), caps[0], caps[1], caps[2], now), object).optional()
        })
        .map_err(taken_problem)?
        .ok_or_else(unknown_site)?;

    Ok(view(project).into())
}

fn create_for_site(app: &App, site: &str) -> Result<Value, Problem> {
    let now = app.now();

    app.db.write(|tx| {
        let name = "SELECT name, EXISTS (SELECT 1 FROM projects WHERE site_id = ?1) FROM sites
          WHERE id = ?1 AND removed_at IS NULL";
        let Some((name, has_project)) =
            tx.query_row(name, [site], |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?))).optional()?
        else {
            return Ok(Err(unknown_site()));
        };

        if has_project {
            return Ok(Err(has_project_already()));
        }

        project_for_site(tx, site, &name, now)?;

        let project = tx.query_row(&format!("SELECT {COLUMNS} FROM projects WHERE site_id = ?"), [site], object)?;

        Ok(Ok(view(project).into()))
    })?
}

fn unknown_site() -> Problem {
    Problem::Refused(StatusCode::NOT_FOUND, "unknown site".to_string())
}

fn has_project_already() -> Problem {
    Problem::Refused(StatusCode::CONFLICT, "this site has a project already".to_string())
}

/// Without commas, because the dashboard shows the names as one text.
fn environment_names(value: &Value) -> Option<Vec<&str>> {
    let mut names = Vec::new();

    for value in value.as_array()? {
        let name = value.as_str()?.trim();

        if name.is_empty() || units(name) > MAX_ENVIRONMENT || name.contains([',', '\r', '\n']) {
            return None;
        }

        if !names.contains(&name) {
            names.push(name);
        }
    }

    Some(names).filter(|names| names.len() <= MAX_ALERT_ENVIRONMENTS)
}

fn update(app: &App, id: i64, fields: &Map<String, Value>) -> Result<Value, Problem> {
    let mut sets: Vec<String> = Vec::new();
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    let mut set = |column: &str, value: rusqlite::types::Value| {
        sets.push(format!("{column} = ?"));
        values.push(value);
    };
    let asked = |name: &str| fields.get(name) == Some(&Value::Bool(true));

    for (field, _) in CAPS {
        if let Some(value) = fields.get(field) {
            set(field, cap(field, value)?.into());
        }
    }

    if let Some(value) = fields.get("name") {
        set("name", project_name(value)?.into());
    }

    if let Some(value) = fields.get("address") {
        set("address", site_address(value).ok_or_else(|| Problem::bad(BAD_ADDRESS))?.into());
    }

    if let Some(value) = fields.get("alert_environments") {
        let names = environment_names(value).ok_or_else(|| {
            Problem::bad(format!(
                "alert_environments must be up to {MAX_ALERT_ENVIRONMENTS} names of 1 to {MAX_ENVIRONMENT} characters without a comma"
            ))
        })?;

        set("alert_environments", json!(names).to_string().into());
    }

    if asked("rotate_key") {
        set("public_key", random_hex(16).into());
    }

    let creating = asked("create_upload_token");
    let rotating = asked("rotate_upload_token");
    let revoking = asked("revoke_upload_token");
    let mut token = None;

    if [creating, rotating, revoking].iter().filter(|change| **change).count() > 1 {
        return Err(Problem::bad("create, rotate or revoke the upload token, one at a time"));
    }

    if creating || rotating {
        let new = format!("{TOKEN_PREFIX}{}", random_hex(32));

        set("upload_token_hash", hash_token(&new).into());
        token = Some(new);
    }

    if revoking {
        set("upload_token_hash", rusqlite::types::Value::Null);
    }

    if sets.is_empty() {
        return Err(Problem::bad("nothing to change"));
    }

    // Creating must not replace a token that another tab made in the meantime.
    let only_first = if creating { "AND upload_token_hash IS NULL" } else { "" };
    let sql = format!("UPDATE projects SET {} WHERE id = ? {only_first} RETURNING {COLUMNS}", sets.join(", "));

    values.push(id.into());

    let (project, exists) = app
        .db
        .write(|tx| {
            let project = tx.query_row(&sql, params_from_iter(values), object).optional()?;

            Ok((project, exists(tx, id)?))
        })
        .map_err(taken_problem)?;

    match project {
        Some(project) => {
            let mut project = view(project);

            if let Some(token) = token {
                // The only time that the token itself leaves the server.
                project.insert("upload_token".to_string(), token.into());
            }

            Ok(project.into())
        }
        None if exists => Err(Problem::Refused(
            StatusCode::CONFLICT,
            "this project already has an upload token; rotate it to replace it".to_string(),
        )),
        None => Err(Problem::not_found()),
    }
}

pub fn exists(connection: &Connection, id: i64) -> rusqlite::Result<bool> {
    connection.query_row("SELECT EXISTS (SELECT 1 FROM projects WHERE id = ?)", [id], |row| row.get(0))
}

/// The project goes first, so its key stops working at once. Its issues follow in small steps, so that others are
/// served in between. When this stops halfway, the cleanup does the rest.
async fn remove(app: &App, id: i64) -> Result<(), Problem> {
    app.db.write(|tx| {
        tx.execute("DELETE FROM projects WHERE id = ?", [id])?;
        tx.execute("DELETE FROM jobs WHERE project_id = ?", [id])?;
        cleanup::request(tx)
    })?;

    Ok(cleanup::delete_issues(app, "i.project_id = ?1", id).await?)
}

/// Makes the project that collects the errors of a new website, or links the one that is already there. The site must
/// be in the table already.
pub fn project_for_site(tx: &Transaction, site_id: &str, name: &str, now: i64) -> rusqlite::Result<()> {
    if tx.query_row("SELECT EXISTS (SELECT 1 FROM projects WHERE site_id = ?)", [site_id], |row| row.get(0))? {
        return Ok(());
    }

    let domain: String = tx.query_row("SELECT domain FROM sites WHERE id = ?", [site_id], |row| row.get(0))?;
    let linked = tx.execute(
        "UPDATE projects SET site_id = ?1
         WHERE id = (SELECT id FROM projects WHERE site_id IS NULL AND address = lower(?2) ORDER BY id LIMIT 1)",
        [site_id, &domain],
    )?;

    if linked > 0 {
        return Ok(());
    }

    let is_taken = |name: &str| {
        tx.query_row("SELECT EXISTS (SELECT 1 FROM projects WHERE name = ?)", [name], |row| row.get::<_, bool>(0))
    };
    // Room for a number, within the length that the dashboard allows.
    let with_domain = cut(&format!("{name} ({domain})"), MAX_NAME - 4).to_string();
    let mut free = cut(name, MAX_NAME).to_string();
    let mut number = 1;

    while is_taken(&free)? {
        free = if number == 1 { with_domain.clone() } else { format!("{with_domain} {number}") };
        number += 1;
    }

    tx.execute(
        "INSERT INTO projects (name, address, site_id, public_key, created_at) VALUES (?, lower(?), ?, ?, ?)",
        (free, domain, site_id, random_hex(16), now),
    )?;

    Ok(())
}

/// The id at the end of an address, as the old app read it.
pub fn id_of(text: &str) -> Result<i64, Problem> {
    let is_id = (1..=15).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_digit());

    text.parse().ok().filter(|_| is_id).ok_or_else(Problem::not_found)
}

/// The fields of a request with a JSON object.
pub async fn fields_of(request: Request) -> Option<Map<String, Value>> {
    let bytes = axum::body::to_bytes(request.into_body(), usize::MAX).await.ok()?;

    http::json_object(&bytes)
}

pub async fn list_handler(State(app): State<Shared>) -> Reply {
    Ok(answer(StatusCode::OK, &list(&app)?))
}

pub async fn create_handler(State(app): State<Shared>, request: Request) -> Reply {
    Ok(answer(StatusCode::CREATED, &create(&app, &fields_of(request).await.unwrap_or_default())?))
}

pub async fn update_handler(State(app): State<Shared>, Path(id): Path<String>, request: Request) -> Reply {
    let id = id_of(&id)?;
    let fields = fields_of(request).await.ok_or_else(|| Problem::bad("bad body"))?;

    Ok(answer(StatusCode::OK, &update(&app, id, &fields)?))
}

pub async fn delete_handler(State(app): State<Shared>, Path(id): Path<String>) -> Reply {
    remove(&app, id_of(&id)?).await?;

    Ok(answer(StatusCode::OK, &json!({ "done": true })))
}

pub async fn usage(State(app): State<Shared>) -> Reply {
    let day = day_of(app.now());
    let projects = app.db.get(|connection| {
        objects(
            connection,
            "SELECT p.id, p.name, COALESCE(u.items, 0) AS items, p.daily_item_cap, COALESCE(u.dropped, 0) AS dropped
             FROM projects p LEFT JOIN usage_daily u ON u.day = ? AND u.project_id = p.id
             ORDER BY p.name",
            [day],
        )
    })?;

    Ok(answer(
        StatusCode::OK,
        &json!({
            "day": day,
            "db_bytes": app.db.used_bytes()?,
            "max_db_bytes": app.config.max_db_bytes,
            "projects": projects,
        }),
    ))
}
