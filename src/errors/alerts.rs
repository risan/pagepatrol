//! The email about new, returned, no longer ignored and growing issues.

use serde_json::json;

use super::json::names;
use super::mail::{self, Waiting};
use super::{DAY_MS, PAUSE_MS, set_state, time_state};
use crate::app::App;

const MAX_ISSUES: i64 = 200;
const SENT_AT: &str = "errors.alert_at";

/// Sends one email for the issues that wait for one, at most every 30 minutes. The marks are cleared after the send: a
/// crash in between repeats an email instead of losing one.
pub async fn run(app: &App) -> rusqlite::Result<()> {
    if !app.mailer.is_on() {
        return Ok(());
    }

    let now = app.now();
    let sql = format!(
        "SELECT i.id, i.alert, p.name, i.level, i.type, i.message, i.count, i.first_seen, i.last_release,
           i.regressed_at, i.ignore_ended_at, i.environments, i.traffic = 1, i.grown_at, i.grown_from, i.visits,
           i.visit_events, (SELECT count FROM issue_daily WHERE issue_id = i.id AND day = i.grown_at / {DAY_MS})
         FROM issues i INDEXED BY issues_alert JOIN projects p ON p.id = i.project_id
         WHERE i.alert IS NOT NULL AND i.status = 'open'
         ORDER BY i.last_seen DESC, i.id DESC LIMIT {MAX_ISSUES}"
    );
    let waiting: Vec<Waiting> = app.db.write(|tx| {
        if now - time_state(tx, SENT_AT)? < PAUSE_MS {
            return Ok(Vec::new());
        }

        let waiting = tx
            .prepare(&sql)?
            .query_map([], |row| {
                Ok(Waiting {
                    id: row.get(0)?,
                    alert: row.get(1)?,
                    project_name: row.get(2)?,
                    level: row.get(3)?,
                    kind: row.get(4)?,
                    message: row.get(5)?,
                    count: row.get(6)?,
                    first_seen: row.get(7)?,
                    last_release: row.get(8)?,
                    regressed_at: row.get(9)?,
                    ignore_ended_at: row.get(10)?,
                    environments: names(&row.get::<_, String>(11)?),
                    is_bot: row.get(12)?,
                    grown_at: row.get(13)?,
                    grown_from: row.get(14)?,
                    visits: row.get(15)?,
                    visit_events: row.get(16)?,
                    grown_to: row.get(17)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<Waiting>>>()?;

        if !waiting.is_empty() {
            // Before the send, so that a failed one waits for its turn too.
            set_state(tx, SENT_AT, &now.to_string())?;
        }

        Ok(waiting)
    })?;

    if waiting.is_empty() || !app.mailer.send(mail::compose(&app.config, &waiting)).await {
        return Ok(());
    }

    // By mark and not by issue: one that got a new reason during the send keeps waiting.
    let marks = json!(waiting.iter().map(|issue| &issue.alert).collect::<Vec<_>>()).to_string();

    app.db.write(|tx| {
        tx.execute("UPDATE issues SET alert = NULL WHERE alert IN (SELECT value FROM json_each(?))", [marks])?;

        Ok(())
    })
}
