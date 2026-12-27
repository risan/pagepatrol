//! The issues: the list with its filters, one issue with its samples, and the changes an owner can make.

use axum::extract::{Path, Request, State};
use axum::http::StatusCode;
use rusqlite::types::Value as Sql;
use rusqlite::{OptionalExtension, params_from_iter};
use serde_json::{Map, Value, json};

use super::context::diagnostics;
use super::json::{cut, integer_from, make_flag, make_json, object, objects};
use super::projects::{DEPLOY_MS, fields_of, has_releases, id_of};
use super::{DAY_MS, Problem, Reply, day_of};
use crate::app::{App, Shared};
use crate::http::{Query, json as answer};

const STATUSES: [&str; 3] = ["open", "resolved", "ignored"];
pub const LEVELS: [&str; 3] = ["error", "warning", "info"];
const SORTS: [&str; 3] = ["last_seen", "count", "visits"];
const MAX_FIX_REF: usize = 200;
const MAX_IGNORE_DAYS: i64 = 365;
const MAX_IGNORE_EVENTS: i64 = 1_000_000;
const MAX_ID: i64 = 9_007_199_254_740_991;
const DEFAULT_PAGE: i64 = 50;
const MAX_PAGE: i64 = 100;
/// The names that the list offers for a filter: environments and releases.
const MAX_FILTER_NAMES: i64 = 20;
const MAX_SEARCH: usize = 200;
const TREND_DAYS: i64 = 30;
/// The newest release at the moment of "resolved in the next release".
const RESOLVED_AFTER: &str =
    "CASE WHEN status = 'resolved' THEN json_extract(resolved_releases, '$[0]') END AS resolved_after";

/// An id in a query: no sign, no zero in front.
pub fn project_id(text: &str) -> Option<i64> {
    let is_id = (1..=15).contains(&text.len()) && !text.starts_with('0') && text.bytes().all(|b| b.is_ascii_digit());

    text.parse().ok().filter(|_| is_id)
}

fn page_number(query: &Query, name: &str, default: i64) -> Option<i64> {
    match query.get(name).unwrap_or_default() {
        "" => Some(default),
        text if text.len() <= 9 && text.bytes().all(|byte| byte.is_ascii_digit()) => text.parse().ok(),
        _ => None,
    }
}

/// `{issues, total, counts, environments, releases}`. The filters are those of the address: `project_id` (an id or
/// `all`), `status`, `level`, `bots`, `regressions=1`, `release`, `environment`, `q`, `sort`, `limit`, `offset`.
pub async fn list(app: &App, query: &Query) -> Result<Value, Problem> {
    let text = |name: &str| query.get(name).unwrap_or_default();
    let project = match text("project_id") {
        "all" => None,
        id => Some(project_id(id).ok_or_else(|| Problem::bad("project_id must be an id or all"))?),
    };
    let mut filters = String::from("FROM issues i JOIN projects p ON p.id = i.project_id");
    let mut values: Vec<Sql> = Vec::new();
    let mut filter = |sql: &str, bound: &[&str]| {
        filters.push_str(" AND ");
        filters.push_str(sql);
        values.extend(bound.iter().map(|text| Sql::from(text.to_string())));
    };
    // For the names in the filters, so without the filters themselves.
    let mut all = String::from("FROM issues i JOIN projects p ON p.id = i.project_id");

    if let Some(id) = project {
        let only = format!("i.project_id = {id}");

        filter(&only, &[]);
        all.push_str(" AND ");
        all.push_str(&only);
    }

    match text("bots") {
        "hide" => filter("traffic != 1", &[]),
        "only" => filter("traffic = 1", &[]),
        "" | "all" => {}
        _ => return Err(Problem::bad("bad bot filter")),
    }

    if text("regressions") == "1" {
        filter("regressed_at IS NOT NULL", &[]);
    }

    if !text("release").is_empty() {
        filter("(first_release = ? OR last_release = ?)", &[text("release"), text("release")]);
    }

    if !text("environment").is_empty() {
        filter("EXISTS (SELECT 1 FROM json_each(i.environments) WHERE value = ?)", &[text("environment")]);
    }

    let status = text("status");

    if !status.is_empty() && !STATUSES.contains(&status) {
        return Err(Problem::bad("bad status"));
    }

    if !text("level").is_empty() {
        if !LEVELS.contains(&text("level")) {
            return Err(Problem::bad("bad level"));
        }

        filter("level = ?", &[text("level")]);
    }

    if !text("q").is_empty() {
        let mut pattern = String::from("%");

        for character in cut(text("q"), MAX_SEARCH).chars() {
            if matches!(character, '\\' | '%' | '_') {
                pattern.push('\\');
            }

            pattern.push(character);
        }

        pattern.push('%');
        filter("(message LIKE ? ESCAPE '\\' OR type LIKE ? ESCAPE '\\')", &[&pattern, &pattern]);
    }

    // Never the text of the address: it becomes a part of the SQL.
    let sort = SORTS
        .into_iter()
        .find(|sort| *sort == query.get("sort").unwrap_or("last_seen"))
        .ok_or_else(|| Problem::bad("sort must be last_seen, count or visits"))?;
    let limit = page_number(query, "limit", DEFAULT_PAGE)
        .filter(|limit| (1..=MAX_PAGE).contains(limit))
        .ok_or_else(|| Problem::bad(format!("limit must be 1 to {MAX_PAGE}")))?;
    let offset = page_number(query, "offset", 0).ok_or_else(|| Problem::bad("bad offset"))?;
    let status = status.to_string();

    Ok(app
        .db
        .report(move |connection| {
            // Counts all tabs in the same scan, before the status and the page.
            let mut counts = Map::from_iter(STATUSES.map(|status| (status.to_string(), json!(0))));
            let sql = format!("SELECT status, COUNT(*) {filters} GROUP BY status");
            let mut statement = connection.prepare(&sql)?;
            let mut rows = statement.query(params_from_iter(&values))?;

            while let Some(row) = rows.next()? {
                counts.insert(row.get(0)?, row.get::<_, i64>(1)?.into());
            }

            let total: i64 = counts
                .iter()
                .filter(|(name, _)| status.is_empty() || **name == status)
                .filter_map(|(_, count)| count.as_i64())
                .sum();
            let only = if status.is_empty() { "" } else { "WHERE status = ?" };
            let sql = format!(
                "SELECT i.id, project_id, p.name AS project_name, fingerprint, level, type, message, status,
                   count, first_seen, last_seen, last_release, first_release, traffic, regressed_at, grown_at, fix_ref,
                   environments, ignore_until, ignore_count, visits, visits_since, {RESOLVED_AFTER}
                 {filters} {only} ORDER BY {sort} DESC, i.id DESC LIMIT {limit} OFFSET {offset}"
            );

            if !status.is_empty() {
                values.push(status.into());
            }

            let mut issues = objects(connection, &sql, params_from_iter(&values))?;

            for issue in &mut issues {
                make_json(issue, "environments");
            }

            let names = |sql: &str| -> rusqlite::Result<Vec<String>> {
                connection.prepare(sql)?.query_map([], |row| row.get(0))?.collect()
            };
            let environments = names(&format!(
                "SELECT value {all}, json_each(i.environments)
                 GROUP BY value ORDER BY COUNT(*) DESC, value LIMIT {MAX_FILTER_NAMES}"
            ))?;
            // Newest first: a release is as new as the last time an issue shows it.
            let releases = names(&format!(
                "SELECT value {all}, json_each(json_array(i.first_release, i.last_release))
                 WHERE value IS NOT NULL GROUP BY value
                 ORDER BY MAX(CASE key WHEN 0 THEN i.first_seen ELSE i.last_seen END) DESC, value
                 LIMIT {MAX_FILTER_NAMES}"
            ))?;

            Ok(json!({
                "issues": issues,
                "total": total,
                "counts": counts,
                "environments": environments,
                "releases": releases,
            }))
        })
        .await?)
}

/// `{issue, samples, daily, today}`: the samples with what they say about the browser, and the last 30 days.
pub fn get(app: &App, id: i64) -> Result<Value, Problem> {
    let now = app.now();
    let today = day_of(now);
    let sql = format!(
        "SELECT i.*, p.name AS project_name, {RESOLVED_AFTER}, {}
         FROM issues i JOIN projects p ON p.id = i.project_id WHERE i.id = ?2",
        has_releases()
    );
    let found = app.db.get(|connection| {
        let Some(issue) = connection.query_row(&sql, [now, id], object).optional()? else {
            return Ok(None);
        };
        let samples = objects(
            connection,
            "SELECT slot, ts, release, environment, data FROM samples WHERE issue_id = ? ORDER BY ts DESC",
            [id],
        )?;
        let daily = objects(
            connection,
            "SELECT day, count FROM issue_daily WHERE issue_id = ? AND day > ? AND day <= ? ORDER BY day",
            [id, today - TREND_DAYS, today],
        )?;

        Ok(Some((issue, samples, daily)))
    })?;
    let (mut issue, mut samples, daily) = found.ok_or_else(Problem::not_found)?;

    issue.shift_remove("alert");
    issue.shift_remove("resolved_releases");
    make_flag(&mut issue, "has_releases");
    make_json(&mut issue, "environments");

    for sample in &mut samples {
        make_json(sample, "data");

        let found = diagnostics(&sample["data"]);

        sample.extend(found);
    }

    Ok(json!({ "issue": issue, "samples": samples, "daily": daily, "today": today }))
}

/// `[{date, count}]` for the last `days` UTC days, today included, from the answer of [`get`].
pub fn trend(answer: &Value, days: i64) -> Vec<Value> {
    let today = answer["today"].as_i64().unwrap_or(0);
    let counts = answer["daily"].as_array().map(Vec::as_slice).unwrap_or_default();

    (today - days + 1..=today)
        .map(|day| {
            let date = jiff::Timestamp::from_millisecond(day * DAY_MS).unwrap_or_default().strftime("%F").to_string();
            let count = counts.iter().find(|row| row["day"] == day).map_or(json!(0), |row| row["count"].clone());

            json!({ "date": date, "count": count })
        })
        .collect()
}

struct StatusChange {
    status: String,
    days: Option<i64>,
    events: Option<i64>,
    next_release: bool,
}

fn status_change(fields: &Map<String, Value>) -> Result<StatusChange, Problem> {
    let status = fields.get("status").and_then(Value::as_str).unwrap_or_default();

    if !STATUSES.contains(&status) {
        return Err(Problem::bad("status must be open, resolved or ignored"));
    }

    if fields.contains_key("fix_ref") {
        return Err(Problem::bad("change the status or the fix, not both"));
    }

    let limit = |name: &str, max: i64| match fields.get(name) {
        None => Ok(None),
        Some(value) => integer_from(value, 1, max)
            .map(Some)
            .ok_or_else(|| Problem::bad(format!("{name} must be an integer from 1 to {max}"))),
    };
    let days = limit("ignore_days", MAX_IGNORE_DAYS)?;
    let events = limit("ignore_events", MAX_IGNORE_EVENTS)?;

    if status != "ignored" && (days.is_some() || events.is_some()) {
        return Err(Problem::bad("ignore_days and ignore_events need the status ignored"));
    }

    let next_release = match fields.get("next_release") {
        None => false,
        Some(Value::Bool(true)) if status == "resolved" => true,
        Some(_) => return Err(Problem::bad("next_release must be true, and needs the status resolved")),
    };

    Ok(StatusChange { status: status.to_string(), days, events, next_release })
}

/// The releases of each project, with the newest first: as old as their first map or their first event.
const KNOWN_RELEASES: &str = "SELECT project_id, json_group_array(name ORDER BY at DESC, name) AS names FROM (
  SELECT project_id, name, MIN(at) AS at FROM (
    SELECT p.id AS project_id, r.value ->> 0 AS name, r.value ->> 1 AS at FROM projects p, json_each(p.releases) r
    UNION ALL
    SELECT project_id, release, MIN(created_at) FROM source_maps GROUP BY project_id, release
      HAVING MIN(created_at) <= ?7
  ) WHERE ?6 = 1 AND project_id IN (SELECT project_id FROM issues WHERE id IN (SELECT value FROM json_each(?3)))
  GROUP BY project_id, name
) GROUP BY project_id";

/// A repeated resolve keeps the first time and the first releases: a page opened in between runs the code that was
/// live then, so its error is a real return.
const REPEATED: &str = "(status = 'resolved' AND (resolved_releases IS NOT NULL) = ?6)";

/// The changed issues. Changes nothing when the next release is asked for and a project has no release, because then
/// every one would be the next.
fn change_status(app: &App, ids: &[i64], change: &StatusChange) -> Result<Vec<Map<String, Value>>, Problem> {
    let now = app.now();
    let list = json!(ids).to_string();
    let sql = format!(
        "WITH known AS MATERIALIZED ({KNOWN_RELEASES})
         UPDATE issues SET status = ?1,
           resolved_at = CASE WHEN ?1 != 'resolved' THEN NULL WHEN {REPEATED} THEN resolved_at ELSE ?2 END,
           resolved_releases = CASE WHEN ?6 = 0 THEN NULL WHEN {REPEATED} THEN resolved_releases
             ELSE (SELECT names FROM known WHERE known.project_id = issues.project_id) END,
           alert = CASE WHEN ?1 = 'open' THEN alert END,
           ignore_until = ?4,
           ignore_count = count + ?5
         WHERE id IN (SELECT value FROM json_each(?3)) AND (?6 = 0 OR NOT EXISTS (
           SELECT 1 FROM issues i WHERE i.id IN (SELECT value FROM json_each(?3))
             AND i.project_id NOT IN (SELECT project_id FROM known)))
         RETURNING id, status, count, visits, visits_since, ignore_until, ignore_count, {RESOLVED_AFTER}"
    );
    let until = change.days.map(|days| now + days * DAY_MS);
    let (changed, found) = app.db.write(|tx| {
        let changed = objects(
            tx,
            &sql,
            (&change.status, now, &list, until, change.events, change.next_release, now - DEPLOY_MS),
        )?;
        let found: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM issues WHERE id IN (SELECT value FROM json_each(?)))",
            [&list],
            |row| row.get(0),
        )?;

        Ok((changed, found))
    })?;

    if change.next_release && changed.is_empty() && found {
        return Err(Problem::Refused(
            StatusCode::CONFLICT,
            "this needs a release: set one in the client first".to_string(),
        ));
    }

    Ok(changed)
}

/// Changes the status of one issue (`status`, and maybe `ignore_days`, `ignore_events` or `next_release`), or links its
/// fix (`fix_ref`, null to remove it).
pub fn update(app: &App, id: i64, fields: &Map<String, Value>) -> Result<Value, Problem> {
    if let Some(fix) = fields.get("fix_ref") {
        return link_fix(app, id, fix, fields.len() > 1);
    }

    let changed = change_status(app, &[id], &status_change(fields)?)?;
    let issue = changed.into_iter().next().ok_or_else(Problem::not_found)?;

    Ok(Map::from_iter(std::iter::once(("ok".to_string(), json!(true))).chain(issue)).into())
}

fn link_fix(app: &App, id: i64, fix: &Value, has_more: bool) -> Result<Value, Problem> {
    if has_more {
        return Err(Problem::bad("change the status or the fix, not both"));
    }

    if !fix.is_null() && !fix.as_str().is_some_and(is_fix) {
        return Err(Problem::bad("Use a commit SHA, owner/repo#123 or owner/repo@sha"));
    }

    match app.db.write(|tx| tx.execute("UPDATE issues SET fix_ref = ? WHERE id = ?", (fix.as_str(), id)))? {
        0 => Err(Problem::not_found()),
        _ => Ok(json!({ "ok": true })),
    }
}

/// A commit, `owner/repo#12` or `owner/repo@commit`.
pub fn is_fix(text: &str) -> bool {
    let is_commit =
        |text: &str| (7..=40).contains(&text.len()) && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let is_word = |text: &str, extra: &str| {
        !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
    };

    if text.len() > MAX_FIX_REF {
        return false;
    }

    let Some((owner, rest)) = text.split_once('/') else {
        return is_commit(text);
    };
    let Some(index) = rest.find(['#', '@']) else {
        return false;
    };
    let (repo, target) = (&rest[..index], &rest[index + 1..]);
    let is_target = if rest[index..].starts_with('#') {
        (1..=10).contains(&target.len()) && !target.starts_with('0') && target.bytes().all(|b| b.is_ascii_digit())
    } else {
        is_commit(target)
    };

    is_word(owner, "_-") && is_word(repo, "_.-") && repo != "." && repo != ".." && is_target
}

pub async fn list_handler(State(app): State<Shared>, request: Request) -> Reply {
    Ok(answer(StatusCode::OK, &list(&app, &Query::of(&request)).await?))
}

pub async fn get_handler(State(app): State<Shared>, Path(id): Path<String>) -> Reply {
    Ok(answer(StatusCode::OK, &get(&app, id_of(&id)?)?))
}

pub async fn update_handler(State(app): State<Shared>, Path(id): Path<String>, request: Request) -> Reply {
    let id = id_of(&id)?;

    Ok(answer(StatusCode::OK, &update(&app, id, &fields_of(request).await.unwrap_or_default())?))
}

pub async fn update_many_handler(State(app): State<Shared>, request: Request) -> Reply {
    let fields = fields_of(request).await.unwrap_or_default();
    let ids: Option<Vec<i64>> = fields
        .get("ids")
        .and_then(Value::as_array)
        .and_then(|ids| ids.iter().map(|id| integer_from(id, 1, MAX_ID)).collect());
    let ids = ids
        .filter(|ids| (1..=MAX_PAGE as usize).contains(&ids.len()))
        .ok_or_else(|| Problem::bad(format!("ids must be 1 to {MAX_PAGE} issue ids")))?;
    let changed = change_status(&app, &ids, &status_change(&fields)?)?;

    Ok(answer(StatusCode::OK, &json!({ "ok": true, "changed": changed.len() })))
}

pub async fn delete_handler(State(app): State<Shared>, Path(id): Path<String>) -> Reply {
    let id = id_of(&id)?;
    let deleted = app.db.write(|tx| {
        tx.execute(
            "UPDATE projects SET issue_count = MAX(0, issue_count - 1)
             WHERE id = (SELECT project_id FROM issues WHERE id = ?)",
            [id],
        )?;
        tx.execute("DELETE FROM samples WHERE issue_id = ?", [id])?;
        tx.execute("DELETE FROM issue_daily WHERE issue_id = ?", [id])?;
        tx.execute("DELETE FROM issues WHERE id = ?", [id])
    })?;

    if deleted == 0 {
        return Err(Problem::not_found());
    }

    Ok(answer(StatusCode::OK, &json!({ "ok": true })))
}
