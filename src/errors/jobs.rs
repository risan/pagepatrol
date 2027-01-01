//! Scheduled jobs of the apps: each good run is reported, and an email goes out when the next report is late.

use axum::extract::{Request, State};
use axum::http::StatusCode;
use rusqlite::Transaction;
use serde_json::{Map, Value, json};

use super::json::{integer_from, make_flag, objects, units};
use super::mail::{self, LateJob};
use super::{MINUTE_MS, PAUSE_MS, Problem, Reply, day_of};
use crate::app::{App, Shared};
use crate::http::{Query, json as answer};

const MAX_JOBS: i64 = 20;
const MAX_NAME: usize = 100;
const MIN_EVERY: i64 = 5;
const MAX_EVERY: i64 = 31 * 24 * 60;
const MAX_LATE: i64 = 50;
/// No email about a job until it reports again.
const AFTER_EMAIL: i64 = 9_000_000_000_000_000;
/// Whether the project still watches the environment that the job `j` reported from.
const WATCHED: &str = "(p.alert_environments = '[]' OR j.environment IS NULL
  OR j.environment IN (SELECT value FROM json_each(p.alert_environments)))";

pub struct Job {
    name: String,
    /// Minutes between two runs.
    every: i64,
}

impl Job {
    pub fn parse(value: &Value) -> Result<Job, String> {
        let name = value.get("name").and_then(Value::as_str).unwrap_or_default();

        if name.trim().is_empty() || units(name) > MAX_NAME {
            return Err(format!("job name must be 1 to {MAX_NAME} characters"));
        }

        let every = value
            .get("every")
            .and_then(|every| integer_from(every, MIN_EVERY, MAX_EVERY))
            .ok_or_else(|| format!("job every must be {MIN_EVERY} to {MAX_EVERY} minutes"))?;

        Ok(Job { name: name.trim().to_string(), every })
    }

    /// A run takes a while and does not always start on the minute, so the next one is late after a tenth of its
    /// interval, but after 10 minutes at least and an hour at most.
    fn due_at(&self, now: i64) -> i64 {
        now + self.every * MINUTE_MS + (self.every * MINUTE_MS / 10).clamp(10 * MINUTE_MS, 60 * MINUTE_MS)
    }
}

/// Stores a good run, unless the project has its limit of other jobs.
pub fn report(
    tx: &Transaction,
    project: i64,
    job: &Job,
    environment: Option<&str>,
    now: i64,
) -> rusqlite::Result<bool> {
    let sql = format!(
        "INSERT INTO jobs (project_id, name, every, last_at, due_at, environment)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6
         WHERE EXISTS (SELECT 1 FROM jobs WHERE project_id = ?1 AND name = ?2)
           OR (SELECT COUNT(*) FROM jobs WHERE project_id = ?1) < {MAX_JOBS}
         ON CONFLICT (project_id, name) DO UPDATE SET every = excluded.every, last_at = excluded.last_at,
           due_at = excluded.due_at, environment = excluded.environment, quiet_until = 0"
    );

    Ok(tx.execute(&sql, (project, &job.name, job.every, now, job.due_at(now), environment))? > 0)
}

/// Sends one email about the jobs that are late, once for each job until it reports again.
pub async fn run_alerts(app: &App) -> rusqlite::Result<()> {
    if !app.mailer.is_on() {
        return Ok(());
    }

    let now = app.now();
    let claimed_until = now + PAUSE_MS;
    // When the send fails, or the server stops here, a later run tries again. A report that was refused, because the
    // daily limit was reached, looks like a late job: so none is named on that day and the next one.
    let sql = format!(
        "UPDATE jobs SET quiet_until = ?2 WHERE (project_id, name) IN (
           SELECT j.project_id, j.name FROM jobs j JOIN projects p ON p.id = j.project_id
           WHERE j.due_at <= ?1 AND j.quiet_until <= ?1 AND {WATCHED}
             AND NOT EXISTS (SELECT 1 FROM usage_daily u WHERE u.day >= ?3 AND u.project_id = p.id
               AND u.items + u.dropped >= p.daily_item_cap)
           ORDER BY j.due_at LIMIT {MAX_LATE})
         RETURNING project_id, name, every, last_at, (SELECT name FROM projects WHERE id = project_id)"
    );
    let late: Vec<(i64, LateJob)> = app.db.write(|tx| {
        tx.prepare(&sql)?
            .query_map((now, claimed_until, day_of(now) - 1), |row| {
                let job =
                    LateJob { name: row.get(1)?, every: row.get(2)?, last_at: row.get(3)?, project_name: row.get(4)? };

                Ok((row.get(0)?, job))
            })?
            .collect()
    })?;

    if late.is_empty() {
        return Ok(());
    }

    let (projects, jobs): (Vec<i64>, Vec<LateJob>) = late.into_iter().unzip();

    if !app.mailer.send(mail::compose_jobs(&app.config, &jobs)).await {
        return Ok(());
    }

    app.db.write(|tx| {
        for (project, job) in projects.iter().zip(&jobs) {
            // Not a job that reported while the email was sent: that set the time to 0.
            tx.execute(
                "UPDATE jobs SET quiet_until = ? WHERE project_id = ? AND name = ? AND quiet_until = ?",
                (AFTER_EMAIL, project, &job.name, claimed_until),
            )?;
        }

        Ok(())
    })
}

/// `{jobs}`, late ones first.
pub fn list(app: &App) -> Result<Value, Problem> {
    let sql = format!(
        "SELECT j.project_id, p.name AS project_name, j.name, j.every, j.last_at, j.due_at,
           {WATCHED} AS watched, (j.due_at <= ? AND {WATCHED}) AS late
         FROM jobs j JOIN projects p ON p.id = j.project_id ORDER BY late DESC, p.name, j.name"
    );
    let mut jobs: Vec<Map<String, Value>> = app.db.get(|connection| objects(connection, &sql, [app.now()]))?;

    for job in &mut jobs {
        make_flag(job, "late");
        make_flag(job, "watched");
    }

    Ok(json!({ "jobs": jobs }))
}

pub async fn list_handler(State(app): State<Shared>) -> Reply {
    Ok(answer(StatusCode::OK, &list(&app)?))
}

pub async fn delete_handler(State(app): State<Shared>, request: Request) -> Reply {
    let query = Query::of(&request);
    let project: Option<i64> = query.get("project_id").and_then(|id| id.parse().ok());
    let name = query.get("name").unwrap_or_default();

    match app.db.write(|tx| tx.execute("DELETE FROM jobs WHERE project_id = ? AND name = ?", (project, name)))? {
        0 => Err(Problem::not_found()),
        _ => Ok(answer(StatusCode::OK, &json!({ "ok": true }))),
    }
}
