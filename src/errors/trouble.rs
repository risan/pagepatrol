//! The email about the tracker itself: a tracker that records nothing looks like an app without errors.

use serde::{Deserialize, Serialize};

use super::mail::{self, Problem, quantity, time};
use super::{DAY_MS, PAUSE_MS, day_of, grouped, set_state, state};
use crate::app::App;
use crate::config::Config;

const STATE: &str = "errors.trouble";
/// How long a run still looks at the day before: for what happened after its last run, and for an email that failed then.
const LATE_MS: i64 = 60 * 60_000;
const ITEMS_SHARE: f64 = 0.9;

#[derive(Default, Deserialize, Serialize)]
struct Sent {
    /// The keys of problems that were named. Each starts with its UTC day.
    keys: Vec<String>,
    /// Until when a run waits after a send that may have failed.
    wait_until: i64,
}

struct Usage {
    day: i64,
    id: i64,
    name: String,
    items: i64,
    dropped: i64,
    new_issues: i64,
    issue_count: i64,
    daily_item_cap: i64,
    daily_new_issue_cap: i64,
    max_issues: i64,
}

/// Sends one email about the problems that today's emails have not named yet.
pub async fn run(app: &App) -> rusqlite::Result<()> {
    if !app.mailer.is_on() {
        return Ok(());
    }

    let now = app.now();
    let today = day_of(now);
    let first_day = if now - today * DAY_MS < LATE_MS { today - 1 } else { today };
    let bytes = app.db.used_bytes()?;
    let (sent, usage) = app.db.get(|connection| {
        let sent: Sent =
            state(connection, STATE)?.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
        let usage = connection
            .prepare(
                "SELECT u.day, p.id, p.name, u.items, u.dropped, u.new_issues, p.issue_count, p.daily_item_cap,
                   p.daily_new_issue_cap, p.max_issues
                 FROM usage_daily u JOIN projects p ON p.id = u.project_id WHERE u.day BETWEEN ? AND ?
                 ORDER BY u.day, p.name",
            )?
            .query_map([first_day, today], |row| {
                Ok(Usage {
                    day: row.get(0)?,
                    id: row.get(1)?,
                    name: row.get(2)?,
                    items: row.get(3)?,
                    dropped: row.get(4)?,
                    new_issues: row.get(5)?,
                    issue_count: row.get(6)?,
                    daily_item_cap: row.get(7)?,
                    daily_new_issue_cap: row.get(8)?,
                    max_issues: row.get(9)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<Usage>>>()?;

        Ok((sent, usage))
    })?;

    if sent.wait_until > now {
        return Ok(());
    }

    let mut keys: Vec<String> = sent
        .keys
        .into_iter()
        .filter(|key| key.split(':').next().and_then(|day| day.parse().ok()).is_some_and(|day: i64| day >= today - 1))
        .collect();
    let problems: Vec<Problem> = storage_problem(app, bytes, today)
        .into_iter()
        .chain(usage.iter().flat_map(|usage| project_problems(&app.config, usage, today)))
        .filter(|problem| !keys.contains(&problem.key))
        .collect();

    if problems.is_empty() {
        return Ok(());
    }

    let save = |keys: &[String], wait_until: i64| {
        let sent = Sent { keys: keys.to_vec(), wait_until };

        app.db.write(|tx| set_state(tx, STATE, &serde_json::to_string(&sent).expect("plain data")))
    };

    // Before the send: when it fails, or the server stops here, a later run tries again.
    save(&keys, now + PAUSE_MS)?;

    if !app.mailer.send(mail::compose_trouble(&app.config, &problems)).await {
        return Ok(());
    }

    keys.extend(problems.into_iter().map(|problem| problem.key));

    save(&keys, 0)
}

fn storage_problem(app: &App, bytes: u64, today: i64) -> Option<Problem> {
    let megabytes = |bytes: u64| grouped((bytes >> 20) as i64);
    let max = app.config.max_db_bytes;

    (bytes > max).then(|| Problem {
        key: format!("{today}:storage"),
        title: "PagePatrol saves no new errors: its storage is full".to_string(),
        detail: format!(
            "The database holds {} MB, over its limit of {} MB. Known issues are still counted, without details. Delete projects or issues, or raise PAGEPATROL_MAX_DB_MB.",
            megabytes(bytes),
            megabytes(max)
        ),
    })
}

/// A day that is over only matters for what was lost on it: the limits that end with the day are free again.
fn project_problems(config: &Config, usage: &Usage, today: i64) -> Vec<Problem> {
    let Usage { day, id, name, dropped, .. } = usage;
    let reset = time(config, (day + 1) * DAY_MS);
    let used = (usage.items + dropped) as f64 / usage.daily_item_cap as f64;
    let mut problems = Vec::new();

    if used >= (if *day == today { ITEMS_SHARE } else { 1.0 }) {
        problems.push(Problem {
            key: format!("{day}:items-{id}"),
            title: format!("{name} has used {}% of its daily items", (used * 100.0) as i64),
            detail: format!(
                "At its limit of {}, PagePatrol refuses its errors until {reset}.",
                quantity(usage.daily_item_cap, "item")
            ),
        });
    }

    if *dropped > 0 {
        problems.push(Problem {
            key: format!("{day}:dropped-{id}"),
            title: format!("{name} lost {}", quantity(*dropped, "new error")),
            detail: format!("{} This was before {reset}.", drop_reason(usage)),
        });
    }

    problems
}

/// The limits as they are now: nothing stores which one it was.
fn drop_reason(usage: &Usage) -> String {
    if usage.issue_count >= usage.max_issues {
        return format!(
            "It holds its limit of {}. Delete issues or raise the limit.",
            quantity(usage.max_issues, "stored issue")
        );
    }

    if usage.new_issues >= usage.daily_new_issue_cap {
        return format!("It reached its limit of {} for one day.", quantity(usage.daily_new_issue_cap, "new issue"));
    }

    "The storage was full, or a limit was reached that has room again.".to_string()
}
