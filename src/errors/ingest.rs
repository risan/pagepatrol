//! `/api/ingest`: takes a batch of errors, or the report of one run of a job, from any website or app.

use std::borrow::Cow;

use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, Transaction, named_params};
use serde_json::{Value, json};

use super::client_version::client_number;
use super::context::bot_name;
use super::issues::LEVELS;
use super::jobs::{self, Job};
use super::json::{Fields, NotFields, cut, integer_from, names, text_of, units};
use super::{DAY_MS, Problem, Reply, day_of, storage_full};
use crate::app::{App, Shared};
use crate::http::{BodyError, Query, cors, json as answer, read_body};

const MAX_BODY: usize = 65_536;
const MAX_ITEMS: usize = 50;
const MAX_COUNT: i64 = 1_000_000;
const MAX_MESSAGE: usize = 1000;
const MAX_TYPE: usize = 200;
const MAX_LABEL: usize = 200;
const MAX_SAMPLE: usize = 8192;
const SAMPLE_SLOTS: i64 = 3;
const SAMPLE_INTERVAL_MS: i64 = 3_600_000;
/// An open issue grows when today has this many events, and this many times those of its busiest day in the week before.
const GROWTH_MIN_EVENTS: i64 = 100;
const GROWTH_FACTOR: i64 = 5;
const GROWTH_DAYS: i64 = 7;
const MAX_ENVIRONMENTS: i64 = 10;
const MAX_RELEASES: i64 = 100;
const MARK: &str = "hex(randomblob(16))";

struct Item<'a> {
    fingerprint: String,
    level: String,
    kind: Option<String>,
    message: String,
    count: i64,
    visits: Option<i64>,
    /// How many of the events came with a number of visits.
    visit_events: i64,
    first: i64,
    last: i64,
    sample: Option<Cow<'a, str>>,
    bot_count: i64,
}

enum Report<'a> {
    Errors(Vec<Item<'a>>),
    Job(Job),
}

struct Batch<'a> {
    release: Option<String>,
    environment: Option<String>,
    /// When the page was loaded or the process started, by the server's clock.
    started_at: Option<i64>,
    client: Option<i64>,
    report: Report<'a>,
}

struct Project {
    id: i64,
    daily_item_cap: i64,
    /// How many new issues still have room today.
    new_issues_left: i64,
    /// Items of today, with the dropped ones: so a flood of new errors stays bounded too.
    items_today: i64,
    /// Empty: every environment sends emails.
    alert_environments: Vec<String>,
}

pub async fn ingest(State(app): State<Shared>, request: Request) -> Response {
    let answer = receive(&app, request).await.unwrap_or_else(Problem::into_response);
    let mut response = cors(answer);

    response.headers_mut().insert(header::ACCESS_CONTROL_EXPOSE_HEADERS, HeaderValue::from_static("Retry-After"));

    response
}

fn preflight() -> Response {
    let headers = [
        (header::ACCESS_CONTROL_ALLOW_METHODS, "POST"),
        (header::ACCESS_CONTROL_ALLOW_HEADERS, "Content-Type"),
        (header::ACCESS_CONTROL_MAX_AGE, "86400"),
    ];

    (StatusCode::NO_CONTENT, headers).into_response()
}

async fn receive(app: &App, request: Request) -> Reply {
    match request.method().as_str() {
        "POST" => {}
        "OPTIONS" => return Ok(preflight()),
        _ => return Err(Problem::Refused(StatusCode::METHOD_NOT_ALLOWED, "method not allowed".to_string())),
    }

    let query = Query::of(&request);
    let key = query.get("key").unwrap_or_default();

    if key.len() != 32 || !is_hex(key) {
        return Err(unknown_key());
    }

    let body = read_body(request, MAX_BODY).await.map_err(|error| match error {
        BodyError::TooLarge => Problem::Refused(StatusCode::PAYLOAD_TOO_LARGE, "body too large".to_string()),
        BodyError::Broken => Problem::bad("could not read body"),
    })?;
    let text = text_of(body);
    let now = app.now();
    let batch = parse(&text, now).map_err(Problem::bad)?;

    app.db
        .write(|tx| {
            let full = storage_full(tx, app.config.max_db_bytes, 0)?;

            store(tx, key, &batch, full, now)
        })
        .map_err(Problem::from)?
}

fn unknown_key() -> Problem {
    Problem::Refused(StatusCode::UNAUTHORIZED, "unknown key".to_string())
}

fn is_hex(text: &str) -> bool {
    text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Not cut when it is too long: two long names would become the same one.
fn label(fields: &Fields, name: &str) -> Option<String> {
    fields.text(name).filter(|text| !text.is_empty() && units(text) <= MAX_LABEL)
}

fn parse(text: &str, now: i64) -> Result<Batch<'_>, String> {
    let body = Fields::of(text).map_err(|error| match error {
        NotFields::BadJson => "bad json",
        NotFields::NotAnObject => "body must be an object",
    })?;
    let report = if body.has("job") {
        if body.has("items") {
            return Err("send a job without items".to_string());
        }

        Report::Job(Job::parse(&body.value("job"))?)
    } else {
        Report::Errors(parse_items(body.raw("items").unwrap_or_default(), now)?)
    };

    Ok(Batch {
        release: label(&body, "release"),
        environment: label(&body, "environment"),
        started_at: body.value("age").as_f64().filter(|age| *age >= 0.0).map(|age| now - age as i64),
        client: body.text("sdk").and_then(|sdk| client_number(&sdk)),
        report,
    })
}

fn parse_items(text: &str, now: i64) -> Result<Vec<Item<'_>>, String> {
    let raw: Vec<&serde_json::value::RawValue> = serde_json::from_str(text).unwrap_or_default();

    if raw.is_empty() || raw.len() > MAX_ITEMS {
        return Err(format!("items must be an array of 1 to {MAX_ITEMS}"));
    }

    let mut items: Vec<Item> = Vec::with_capacity(raw.len());

    for raw in raw {
        let item = parse_item(raw.get(), now)?;

        // Repeats of one fingerprint in a batch become one item.
        match items.iter_mut().find(|seen| seen.fingerprint == item.fingerprint) {
            Some(seen) => {
                seen.bot_count += item.bot_count;
                seen.count += item.count;
                seen.visits = item.visits.map(|visits| visits + seen.visits.unwrap_or(0)).or(seen.visits);
                seen.visit_events += item.visit_events;
                seen.first = seen.first.min(item.first);
                seen.last = seen.last.max(item.last);
                seen.sample = seen.sample.take().or(item.sample);
            }
            None => items.push(item),
        }
    }

    Ok(items)
}

fn parse_item(text: &str, now: i64) -> Result<Item<'_>, String> {
    let item = Fields::of(text).map_err(|_| "item must be an object")?;
    let fingerprint = item.text("fp").filter(|fp| (8..=64).contains(&fp.len()) && is_hex(fp)).ok_or("bad fp")?;
    let level = item.text("level").filter(|level| LEVELS.contains(&level.as_str())).ok_or("bad level")?;
    let count = integer_from(&item.value("count"), 1, MAX_COUNT).ok_or("bad count")?;
    let visits = match item.value("visits") {
        Value::Null => None,
        value => Some(integer_from(&value, 0, count).ok_or("bad visits")?),
    };
    let message = item.text("message").ok_or("bad message")?;
    let kind = match item.value("type") {
        Value::Null => None,
        Value::String(kind) => Some(cut(&kind, MAX_TYPE).to_string()),
        _ => return Err("bad type".to_string()),
    };
    let first = time(&item.value("first_ts"), now);
    let last = time(&item.value("last_ts"), now);
    let raw = item.raw("sample").filter(|sample| sample.starts_with(['{', '[']));
    // None when it is nested too deep to be read again.
    let sample = raw.and_then(|raw| Some((raw, serde_json::from_str::<Value>(raw).ok()?)));
    let agent = sample.as_ref().and_then(|(_, sample)| sample["user_agent"].as_str());

    Ok(Item {
        fingerprint,
        level,
        kind,
        message: cut(&message, MAX_MESSAGE).to_string(),
        count,
        visits,
        visit_events: visits.map_or(0, |_| count),
        first: first.min(last),
        last: first.max(last),
        bot_count: if agent.is_some_and(|agent| bot_name(agent).is_some()) { count } else { 0 },
        // Spaces and escapes such as `\u00e9` do not count.
        sample: sample
            .map(|(raw, sample)| if raw.len() > MAX_SAMPLE { sample.to_string().into() } else { Cow::from(raw) })
            .filter(|sample| sample.len() <= MAX_SAMPLE),
    })
}

/// A time of the client, but within the last 24 hours: its clock can be wrong.
fn time(value: &Value, now: i64) -> i64 {
    value.as_f64().map_or(now, |time| (time.floor() as i64).clamp(now - DAY_MS, now))
}

fn store(tx: &Transaction, key: &str, batch: &Batch, full: bool, now: i64) -> rusqlite::Result<Reply> {
    let Some(project) = find_project(tx, key, now)? else {
        return Ok(Err(unknown_key()));
    };
    // An event without an environment sends emails: nothing says it should not.
    let mails = project.alert_environments.is_empty()
        || batch.environment.as_ref().is_none_or(|name| project.alert_environments.contains(name));

    match &batch.report {
        // The same job on staging would hide that the real one stopped.
        Report::Job(_) if !mails => Ok(Ok(answer(StatusCode::ACCEPTED, &json!({ "accepted": 0 })))),
        Report::Job(job) => store_job(tx, &project, batch, job, now),
        Report::Errors(items) => store_errors(tx, &project, batch, items, full, mails, now),
    }
}

fn find_project(tx: &Transaction, key: &str, now: i64) -> rusqlite::Result<Option<Project>> {
    tx.query_row(
        "SELECT p.id, p.daily_item_cap, p.alert_environments, COALESCE(u.items + u.dropped, 0),
           MIN(p.max_issues - p.issue_count, p.daily_new_issue_cap - COALESCE(u.new_issues, 0))
         FROM projects p LEFT JOIN usage_daily u ON u.project_id = p.id AND u.day = ?2
         WHERE p.public_key = ?1",
        (key, day_of(now)),
        |row| {
            Ok(Project {
                id: row.get(0)?,
                daily_item_cap: row.get(1)?,
                alert_environments: names(&row.get::<_, String>(2)?),
                items_today: row.get(3)?,
                new_issues_left: row.get(4)?,
            })
        },
    )
    .optional()
}

/// The answer when the daily limit leaves no room for `items` more items.
fn over_limit(project: &Project, items: i64, now: i64) -> Option<Response> {
    if project.items_today + items <= project.daily_item_cap {
        return None;
    }

    let seconds = ((day_of(now) + 1) * DAY_MS - now + 999) / 1000;
    let body = json!({ "error": "project daily item cap reached", "retry_after": seconds });
    let mut response = answer(StatusCode::TOO_MANY_REQUESTS, &body);

    response.headers_mut().insert(header::RETRY_AFTER, seconds.into());

    Some(response)
}

fn count_usage(
    tx: &Transaction,
    project: &Project,
    batch: &Batch,
    (items, dropped, new_issues): (i64, i64, i64),
    now: i64,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO usage_daily (day, project_id, items, dropped, new_issues, client) VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (day, project_id) DO UPDATE SET
           items = items + excluded.items,
           dropped = dropped + excluded.dropped,
           new_issues = new_issues + excluded.new_issues,
           client = NULLIF(MAX(COALESCE(client, 0), COALESCE(excluded.client, 0)), 0)",
        (day_of(now), project.id, items, dropped, new_issues, batch.client),
    )?;

    Ok(())
}

/// A run counts as one item.
fn store_job(tx: &Transaction, project: &Project, batch: &Batch, job: &Job, now: i64) -> rusqlite::Result<Reply> {
    if let Some(refused) = over_limit(project, 1, now) {
        return Ok(Ok(refused));
    }

    if !jobs::report(tx, project.id, job, batch.environment.as_deref(), now)? {
        return Ok(Err(Problem::Refused(
            StatusCode::CONFLICT,
            "not stored: this project has too many jobs, is gone or just changed".to_string(),
        )));
    }

    count_usage(tx, project, batch, (1, 0, 0), now)?;

    Ok(Ok(answer(StatusCode::ACCEPTED, &json!({ "accepted": 1 }))))
}

/// What an issue was before this event.
struct Known {
    id: i64,
    status: String,
    sample_seq: i64,
    last_sample_at: i64,
    resolved_at: Option<i64>,
    resolved_releases: Option<String>,
    count: i64,
    ignore_until: Option<i64>,
    ignore_count: Option<i64>,
    quiet: bool,
}

impl Known {
    /// Whether the event comes from code that is newer than the resolve. After "resolved in the next release" the
    /// release tells: the ones known at that moment are old. Else the start of the page or process does, because a tab
    /// can still run the old code.
    fn runs_new_code(&self, batch: &Batch) -> bool {
        let Some(resolved_at) = self.resolved_at else {
            return true;
        };

        match (&self.resolved_releases, &batch.release) {
            (Some(releases), Some(release)) => !names(releases).contains(release),
            _ => batch.started_at.is_none_or(|started_at| started_at > resolved_at),
        }
    }

    /// An ignored issue comes back when its time is over or its number of events is reached.
    fn ignore_ends(&self, item: &Item, now: i64) -> bool {
        self.status == "ignored"
            && (self.ignore_until.is_some_and(|until| until <= now)
                || self.ignore_count.is_some_and(|count| self.count + item.count >= count))
    }
}

fn store_errors(
    tx: &Transaction,
    project: &Project,
    batch: &Batch,
    items: &[Item],
    full: bool,
    mails: bool,
    now: i64,
) -> rusqlite::Result<Reply> {
    if let Some(refused) = over_limit(project, items.len() as i64, now) {
        return Ok(Ok(refused));
    }

    let mut find = tx.prepare(
        "SELECT id, status, sample_seq, last_sample_at, resolved_at, resolved_releases, count, ignore_until,
           ignore_count, quiet
         FROM issues WHERE project_id = ? AND fingerprint = ?",
    )?;
    let mut updated = Vec::new();
    let mut new_issues = 0;

    for item in items {
        let known = find
            .query_row((project.id, &item.fingerprint), |row| {
                Ok(Known {
                    id: row.get(0)?,
                    status: row.get(1)?,
                    sample_seq: row.get(2)?,
                    last_sample_at: row.get(3)?,
                    resolved_at: row.get(4)?,
                    resolved_releases: row.get(5)?,
                    count: row.get(6)?,
                    ignore_until: row.get(7)?,
                    ignore_count: row.get(8)?,
                    quiet: row.get(9)?,
                })
            })
            .optional()?;
        let sample = item.sample.as_deref().filter(|_| !full);
        let (id, slot) = match known {
            Some(known) => {
                let sampled = update(tx, &known, batch, item, sample.is_some(), mails, now)?;

                updated.push(known.id);

                (known.id, sampled.then_some(known.sample_seq % SAMPLE_SLOTS))
            }
            None if full || new_issues >= project.new_issues_left => continue,
            None => {
                new_issues += 1;

                (insert(tx, project, batch, item, sample.is_some(), mails, now)?, sample.map(|_| 0))
            }
        };

        if let Some(slot) = slot {
            tx.execute(
                "INSERT OR REPLACE INTO samples (issue_id, slot, ts, release, environment, data)
                 VALUES (?, ?, ?, ?, ?, ?)",
                (id, slot, item.first, &batch.release, &batch.environment, sample),
            )?;
        }

        if !full {
            tx.execute(
                "INSERT INTO issue_daily (issue_id, day, count) VALUES (?, ?, ?)
                 ON CONFLICT (issue_id, day) DO UPDATE SET count = count + excluded.count",
                (id, day_of(item.last), item.count),
            )?;
        }
    }

    if new_issues > 0 {
        tx.execute("UPDATE projects SET issue_count = issue_count + ? WHERE id = ?", (new_issues, project.id))?;
    }

    // Without daily counts there is nothing to compare.
    if !full && mails && !updated.is_empty() {
        mark_growth(tx, &updated, now)?;
    }

    if let Some(release) = &batch.release {
        tx.execute(
            &format!(
                "UPDATE projects SET releases = json_insert(
                   CASE WHEN json_array_length(releases) >= {MAX_RELEASES} THEN json_remove(releases, '$[0]')
                     ELSE releases END, '$[#]', json_array(?2, ?3))
                 WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM json_each(releases) WHERE value ->> 0 = ?2)"
            ),
            (project.id, release, now),
        )?;
    }

    let accepted = updated.len() as i64 + new_issues;
    let dropped = items.len() as i64 - accepted;

    count_usage(tx, project, batch, (accepted, dropped, new_issues), now)?;

    let body =
        if dropped > 0 { json!({ "accepted": accepted, "dropped": dropped }) } else { json!({ "accepted": accepted }) };

    Ok(Ok(answer(StatusCode::ACCEPTED, &body)))
}

fn insert(
    tx: &Transaction,
    project: &Project,
    batch: &Batch,
    item: &Item,
    sampled: bool,
    mails: bool,
    now: i64,
) -> rusqlite::Result<i64> {
    // The first event of an issue is at least one page visit, also when the visit was counted in an event that found
    // no room.
    let visits = item.visits.map(|visits| visits.max(1));
    let sql = format!(
        "INSERT INTO issues (project_id, fingerprint, level, type, message, count, first_seen, last_seen,
           first_release, last_release, sample_seq, last_sample_at, bot_count, alert, environments, quiet,
           visits, visits_since, visit_events)
         VALUES (:project, :fingerprint, :level, :type, :message, :count, :first, :last, :release, :release, :sampled,
           :sampled * :now, :bot_count, CASE WHEN :level != 'info' AND :mails THEN {MARK} END,
           CASE WHEN :environment IS NULL THEN '[]' ELSE json_array(:environment) END, NOT :mails,
           :visits, CASE WHEN :visits IS NOT NULL THEN :first END, :visit_events)"
    );

    tx.execute(
        &sql,
        named_params! {
            ":project": project.id,
            ":fingerprint": item.fingerprint,
            ":level": item.level,
            ":type": item.kind,
            ":message": item.message,
            ":count": item.count,
            ":first": item.first,
            ":last": item.last,
            ":release": batch.release,
            ":sampled": sampled,
            ":now": now,
            ":bot_count": item.bot_count,
            ":mails": mails,
            ":environment": batch.environment,
            ":visits": visits,
            ":visit_events": item.visit_events,
        },
    )?;

    Ok(tx.last_insert_rowid())
}

/// Adds the event to its issue, and tells whether its sample is wanted.
fn update(
    tx: &Transaction,
    known: &Known,
    batch: &Batch,
    item: &Item,
    has_sample: bool,
    mails: bool,
    now: i64,
) -> rusqlite::Result<bool> {
    let new_code = known.runs_new_code(batch);
    let returns = known.status == "resolved" && new_code;
    let ends = known.ignore_ends(item, now);
    // The first event from an environment that sends emails, for an issue without one so far. An issue that returned
    // quietly keeps `resolved_at`, so that an old tab does not count here.
    let speaks = mails && known.status == "open" && known.quiet && new_code;
    // Each reason for an email also stores a sample of the event that caused it.
    let due = known.status != "ignored" && now - known.last_sample_at >= SAMPLE_INTERVAL_MS;
    let sampled = has_sample && (returns || ends || speaks || due);
    // Without a sample of the event that opened it, the issue gets the next one at once: `last_sample_at` becomes 0.
    let sql = format!(
        "UPDATE issues SET
           count = count + :count,
           visits = CASE WHEN :visits IS NULL THEN visits ELSE COALESCE(visits, 0) + :visits END,
           visits_since = CASE WHEN :visits IS NULL THEN visits_since ELSE COALESCE(visits_since, :now) END,
           visit_events = visit_events + :visit_events,
           last_seen = MAX(last_seen, :last),
           first_release = COALESCE(first_release, last_release, :release),
           last_release = COALESCE(:release, last_release),
           bot_count = bot_count + :bot_count,
           environments = CASE
             WHEN :environment IS NULL OR json_array_length(environments) >= {MAX_ENVIRONMENTS}
               OR EXISTS (SELECT 1 FROM json_each(environments) WHERE value = :environment)
             THEN environments ELSE json_insert(environments, '$[#]', :environment) END,
           regressed_at = CASE WHEN :returns THEN :now ELSE regressed_at END,
           ignore_ended_at = CASE WHEN :ends THEN :now ELSE ignore_ended_at END,
           ignore_until = CASE WHEN :ends THEN NULL ELSE ignore_until END,
           ignore_count = CASE WHEN :ends THEN NULL ELSE ignore_count END,
           status = CASE WHEN :returns OR :ends THEN 'open' ELSE status END,
           quiet = CASE WHEN :returns OR :ends THEN NOT :mails WHEN :speaks THEN 0 ELSE quiet END,
           resolved_at = CASE WHEN (:returns AND :mails) OR :speaks THEN NULL ELSE resolved_at END,
           resolved_releases = CASE WHEN (:returns AND :mails) OR :speaks THEN NULL ELSE resolved_releases END,
           alert = CASE WHEN level != 'info' AND (((:returns OR :ends) AND :mails) OR :speaks) THEN {MARK}
             ELSE alert END,
           sample_seq = sample_seq + :sampled,
           last_sample_at = CASE WHEN :sampled THEN :now WHEN :returns OR :ends OR :speaks THEN 0
             ELSE last_sample_at END
         WHERE id = :id"
    );

    tx.execute(
        &sql,
        named_params! {
            ":id": known.id,
            ":count": item.count,
            ":visits": item.visits,
            ":visit_events": item.visit_events,
            ":last": item.last,
            ":release": batch.release,
            ":bot_count": item.bot_count,
            ":environment": batch.environment,
            ":returns": returns,
            ":ends": ends,
            ":speaks": speaks,
            ":mails": mails,
            ":sampled": sampled,
            ":now": now,
        },
    )?;

    Ok(sampled)
}

/// Runs after the daily counts. A new or returned issue just had its own alert, so its first day is left out. A mark that
/// still waits is replaced: the email then names the growth, also when one with the old mark is on its way. A quiet issue
/// got only events of old code here, which send no email.
fn mark_growth(tx: &Transaction, ids: &[i64], now: i64) -> rusqlite::Result<()> {
    let sql = format!(
        "UPDATE issues SET alert = {MARK}, grown_at = ?2, grown_from = c.busiest
         FROM (
           SELECT i.id,
             (SELECT count FROM issue_daily WHERE issue_id = i.id AND day = ?3) AS today,
             COALESCE((SELECT MAX(count) FROM issue_daily
               WHERE issue_id = i.id AND day >= ?3 - {GROWTH_DAYS} AND day < ?3), 0) AS busiest
           FROM issues i
           WHERE i.id IN (SELECT value FROM json_each(?1))
             AND i.status = 'open' AND i.quiet = 0 AND i.level != 'info' AND COALESCE(i.grown_at, 0) < ?3 * {DAY_MS}
             AND MAX(i.first_seen, COALESCE(i.regressed_at, 0), COALESCE(i.ignore_ended_at, 0)) <= ?2 - {DAY_MS}
         ) c
         WHERE issues.id = c.id AND c.today >= MAX({GROWTH_MIN_EVENTS}, {GROWTH_FACTOR} * c.busiest)"
    );

    tx.execute(&sql, (json!(ids).to_string(), now, day_of(now)))?;

    Ok(())
}
