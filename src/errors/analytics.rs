//! Events per day and level, and the busiest issues.

use axum::extract::{Request, State};
use axum::http::StatusCode;
use serde_json::{Value, json};

use super::issues::project_id;
use super::json::objects;
use super::{DAY_MS, Problem, Reply, day_of};
use crate::app::Shared;
use crate::http::{Query, json as answer};

pub async fn analytics(State(app): State<Shared>, request: Request) -> Reply {
    let query = Query::of(&request);
    let days: i64 = match query.get("days") {
        None | Some("30") => 30,
        Some("7") => 7,
        Some("90") => 90,
        Some(_) => return Err(Problem::bad("days must be 7, 30 or 90")),
    };
    let project = match query.get("project_id") {
        None => None,
        Some(text) => Some(project_id(text).ok_or_else(|| Problem::bad("bad project_id"))?),
    };
    let today = day_of(app.now());
    let start = today - days + 1;
    // Starts with the projects and issues, then probes the days of each issue by primary key. CROSS JOIN keeps SQLite
    // from scanning all daily rows. Issues of deleted projects are left out.
    let from = "FROM projects p CROSS JOIN issues i ON i.project_id = p.id
      CROSS JOIN issue_daily d ON d.issue_id = i.id AND d.day >= ?1 AND d.day <= ?2
      WHERE (?3 IS NULL OR i.project_id = ?3)";
    let by_day = format!("SELECT d.day, i.level, SUM(d.count) AS count {from} GROUP BY d.day, i.level");
    let ranked = format!(
        "WITH active AS (
           SELECT i.id, i.project_id, p.name AS project_name, i.message, i.type, i.level, i.status,
             i.first_seen, SUM(d.count) AS events {from} GROUP BY i.id
         ) SELECT *, SUM(events) OVER () AS total_events, COUNT(*) OVER () AS active_issues,
           SUM(CASE WHEN status = 'open' THEN 1 ELSE 0 END) OVER () AS open_issues,
           SUM(CASE WHEN first_seen >= ?1 * {DAY_MS} AND first_seen < (?2 + 1) * {DAY_MS} THEN 1 ELSE 0 END)
             OVER () AS new_issues
         FROM active ORDER BY events DESC, id DESC LIMIT 10"
    );
    let (daily, levels, top) = app
        .db
        .report(move |connection| {
            let mut daily = vec![0; days as usize];
            let mut levels = [("error", 0), ("warning", 0), ("info", 0)];
            let mut statement = connection.prepare(&by_day)?;
            let mut rows = statement.query((start, today, project))?;

            while let Some(row) = rows.next()? {
                let count: i64 = row.get("count")?;
                let level: String = row.get("level")?;

                daily[(row.get::<_, i64>("day")? - start) as usize] += count;

                if let Some((_, total)) = levels.iter_mut().find(|(name, _)| *name == level) {
                    *total += count;
                }
            }

            Ok((daily, levels, objects(connection, &ranked, (start, today, project))?))
        })
        .await?;
    let total = |name: &str| top.first().map_or(json!(0), |row| row[name].clone());
    let pick = |names: [&str; 8]| {
        top.iter()
            .map(|row| names.iter().map(|name| (name.to_string(), row[*name].clone())).collect::<Value>())
            .collect::<Vec<Value>>()
    };

    Ok(answer(
        StatusCode::OK,
        &json!({
            "today": today,
            "days": days,
            "project_id": project,
            "totals": {
                "events": total("total_events"),
                "active_issues": total("active_issues"),
                "open_issues": total("open_issues"),
                "new_issues": total("new_issues"),
            },
            "daily": daily.iter().enumerate()
                .map(|(index, count)| json!({ "day": start + index as i64, "count": count })).collect::<Vec<Value>>(),
            "levels": levels.into_iter().map(|(name, count)| (name.to_string(), json!(count))).collect::<Value>(),
            "top_issues": pick(["id", "project_id", "project_name", "message", "type", "level", "status", "events"]),
        }),
    ))
}
