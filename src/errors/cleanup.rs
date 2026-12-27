//! Deletes what is past its time, once a day and whenever something asks for it.

use rusqlite::Connection;
use serde_json::json;

use super::{DAY_MS, RETENTION_DAYS, day_of, set_state, time_state};
use crate::app::App;

const DUE_AT: &str = "errors.cleanup_at";
/// 03:00 UTC, when little happens.
const DAILY_AT_MS: i64 = 3 * 3_600_000;
const ISSUE_RETENTION_DAYS: i64 = 90;
const KEEP_RELEASES: i64 = 3;
/// Room for new maps under the caps in maps.rs: 8 of 32 MiB, 400 of 1,500 files.
const MAP_BYTES_TARGET: i64 = 24 << 20;
const MAP_FILES_TARGET: i64 = 1100;
/// Work is done in steps of this size, each in its own transaction, and others are served in between.
const ISSUES_PER_STEP: usize = 100;
const DAILY_ROWS_PER_STEP: usize = 5000;
const MAPS_PER_STEP: usize = 50;

/// Has the cleanup run with the next check, within five minutes.
pub fn request(connection: &Connection) -> rusqlite::Result<()> {
    set_state(connection, DUE_AT, "0")
}

pub async fn run(app: &App) -> rusqlite::Result<()> {
    let now = app.now();
    let is_due = app.db.write(|tx| {
        if time_state(tx, DUE_AT)? > now {
            return Ok(false);
        }

        let today = day_of(now) * DAY_MS + DAILY_AT_MS;
        let next = if today > now { today } else { today + DAY_MS };

        // Before the work, so that a request that comes meanwhile is not lost.
        set_state(tx, DUE_AT, &next.to_string())?;

        Ok(true)
    })?;

    if !is_due {
        return Ok(());
    }

    let result = clean(app, now).await;

    if result.is_err() {
        app.db.write(|tx| request(tx))?;
    }

    result
}

async fn clean(app: &App, now: i64) -> rusqlite::Result<()> {
    // An issue ignored until a later day stays, or its next event would be a new issue.
    let expired = format!("i.last_seen < ?1 AND COALESCE(i.ignore_until, 0) <= {now}");
    let first_day = day_of(now) - RETENTION_DAYS + 1;

    delete_issues(app, &expired, now - ISSUE_RETENTION_DAYS * DAY_MS).await?;
    // Those of a deleted project, when the delete stopped halfway.
    delete_issues(app, "?1 = 0 AND i.project_id NOT IN (SELECT id FROM projects)", 0).await?;

    // Joining from the issues costs one seek for each issue instead of a scan of every daily row.
    let old_days = "DELETE FROM issue_daily WHERE (issue_id, day) IN (
      SELECT d.issue_id, d.day FROM issues i JOIN issue_daily d ON d.issue_id = i.id AND d.day < ?1 LIMIT ?2)";

    while app.db.write(|tx| tx.execute(old_days, (first_day, DAILY_ROWS_PER_STEP as i64)))? == DAILY_ROWS_PER_STEP {
        tokio::task::yield_now().await;
    }

    while app.db.write(|tx| delete_old_maps(tx))? == MAPS_PER_STEP {
        tokio::task::yield_now().await;
    }

    app.db.write(|tx| tx.execute("DELETE FROM usage_daily WHERE day < ?", [first_day]))?;

    Ok(())
}

/// Deletes the issues that `condition` matches (the issue is `i`, and `value` is `?1`), with everything that belongs
/// to them.
pub async fn delete_issues(app: &App, condition: &str, value: i64) -> rusqlite::Result<()> {
    let find = format!("SELECT i.id FROM issues i WHERE {condition} LIMIT {ISSUES_PER_STEP}");

    loop {
        let deleted = app.db.write(|tx| {
            let ids: Vec<i64> =
                tx.prepare(&find)?.query_map([value], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;

            if ids.is_empty() {
                return Ok(0);
            }

            let list = json!(ids).to_string();

            tx.execute(
                "UPDATE projects SET issue_count = MAX(0, issue_count - c.number)
                 FROM (SELECT project_id, COUNT(*) AS number FROM issues
                   WHERE id IN (SELECT value FROM json_each(?)) GROUP BY project_id) c
                 WHERE projects.id = c.project_id",
                [&list],
            )?;

            for (table, column) in [("issue_daily", "issue_id"), ("samples", "issue_id"), ("issues", "id")] {
                tx.execute(
                    &format!("DELETE FROM {table} WHERE {column} IN (SELECT value FROM json_each(?))"),
                    [&list],
                )?;
            }

            Ok(ids.len())
        })?;

        if deleted < ISSUES_PER_STEP {
            return Ok(());
        }

        tokio::task::yield_now().await;
    }
}

/// Deletes the maps of deleted projects, those past a project's newest releases, and then the oldest releases while more
/// than the targets would remain, but never a project's newest.
///
/// `bytes` and `files` are what remains when all releases older than this one are gone; the newest of each project come
/// last because they always stay. Within a release the first map goes last, so a run that stops halfway does not change
/// the release's place. The query never reads a payload.
fn delete_old_maps(connection: &Connection) -> rusqlite::Result<usize> {
    connection.execute(
        "WITH releases AS (
           SELECT project_id, release, MIN(created_at) AS first, SUM(bytes) AS bytes, COUNT(*) AS files
           FROM source_maps WHERE project_id IN (SELECT id FROM projects) GROUP BY project_id, release
         ), ranked AS (
           SELECT *, ROW_NUMBER() OVER (PARTITION BY project_id ORDER BY first DESC, release DESC) AS position
           FROM releases
         ), kept AS (
           SELECT project_id, release, first, position, SUM(bytes) OVER remaining AS bytes,
             SUM(files) OVER remaining AS files
           FROM ranked WHERE position <= ?1
           WINDOW remaining AS (ORDER BY position = 1, first, project_id, release
             ROWS BETWEEN CURRENT ROW AND UNBOUNDED FOLLOWING)
         )
         DELETE FROM source_maps WHERE (project_id, release, asset) IN (
           SELECT m.project_id, m.release, m.asset
           FROM source_maps m LEFT JOIN kept k ON k.project_id = m.project_id AND k.release = m.release
           WHERE k.release IS NULL OR (k.position > 1 AND (k.bytes > ?2 OR k.files > ?3))
           ORDER BY k.first, k.project_id, k.release, m.created_at DESC LIMIT ?4)",
        (KEEP_RELEASES, MAP_BYTES_TARGET, MAP_FILES_TARGET, MAPS_PER_STEP as i64),
    )
}
