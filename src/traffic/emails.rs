//! The weekly report and the emails about much more traffic than usual. Every hour looks for what is due, so an email
//! that failed is tried again an hour later.

use rusqlite::{Connection, params};

use super::email_content::{SiteWeek, Spike, WeekTotals, spike_email, weekly_email};
use super::email_dates::{Week, days_before, due_week};
use super::insights::median;
use super::report::{TopPage, TopSource};
use super::sources::top_sources_sql;
use super::speed::slower_pages;
use super::time::{DAY, HOUR, iso, sql_time};
use crate::app::Shared;
use crate::mail::Email;

/// Less than the hour until the next try, and more than a slow mail server takes.
const CLAIM: i64 = 30 * 60_000;
const SPIKE_PAUSE: i64 = 48 * HOUR;
const SPIKE_MIN_VIEWS: i64 = 50;
const SPIKE_FACTOR: f64 = 3.0;
const SPIKE_BASELINE_DAYS: i64 = 28;
const SPIKE_MIN_AGE: i64 = 14 * DAY;
const LIST_LENGTH: usize = 5;

pub async fn send_due(app: &Shared) {
    if !app.mailer.is_on() {
        return;
    }

    if let Err(error) = send_weekly(app).await {
        eprintln!("Problem with the weekly email: {error}");
    }

    if let Err(error) = send_spikes(app).await {
        eprintln!("Problem with the spike emails: {error}");
    }
}

/// Which email it is, and when it may be sent again.
#[derive(Clone)]
struct Notification {
    /// Empty for an email about all sites.
    site: String,
    kind: &'static str,
    /// Not again for this period or an earlier one.
    period: Option<String>,
    /// Not again within this time.
    pause: i64,
}

impl Notification {
    fn is_due(&self, connection: &Connection, now: i64) -> rusqlite::Result<bool> {
        connection.query_row(
            "SELECT NOT EXISTS (
              SELECT 1 FROM notifications WHERE site = ?1 AND kind = ?2 AND (sent_period >= ?3 OR sent_at > ?4)
            )",
            params![self.site, self.kind, self.period, iso(now - self.pause)],
            |row| row.get(0),
        )
    }
}

/// Claims the email, sends it and saves it as sent. The claim is written first, so nothing goes out when the database
/// takes no changes. After a failed email or a crash it ends by itself, and the next hour tries again.
async fn send_once(app: &Shared, notification: &Notification, email: Email) -> rusqlite::Result<()> {
    let Notification { site, kind, period, pause } = notification;
    let now = app.now();
    // Also reads again whether it is due and the site still there: the emails before it take time.
    let claimed = app.db.write(|tx| {
        tx.execute(
            "INSERT INTO notifications (site, kind, claimed_at)
            SELECT ?1, ?2, ?3 WHERE ?1 = '' OR EXISTS (SELECT 1 FROM sites WHERE id = ?1 AND removed_at IS NULL)
            ON CONFLICT(site, kind) DO UPDATE SET claimed_at = excluded.claimed_at
            WHERE (claimed_at IS NULL OR claimed_at <= ?4)
              AND (?5 IS NULL OR sent_period IS NULL OR sent_period < ?5)
              AND (sent_at IS NULL OR sent_at <= ?6)",
            params![site, kind, iso(now), iso(now - CLAIM), period, iso(now - pause)],
        )
    })?;

    if claimed == 0 || !app.mailer.send(email).await {
        return Ok(());
    }

    app.db.write(|tx| {
        tx.execute(
            "UPDATE notifications SET claimed_at = NULL, sent_period = ?3, sent_at = ?4 WHERE site = ?1 AND kind = ?2",
            params![site, kind, period, iso(app.now())],
        )
    })?;

    Ok(())
}

/// For one site: the most viewed pages, the sources with the most views, and the views between each two times.
fn details(
    connection: &Connection,
    site: &str,
    times: &[i64],
) -> rusqlite::Result<(Vec<TopPage>, Vec<TopSource>, Vec<i64>)> {
    let views = "events WHERE site = ?1 AND created_at >= ?2 AND created_at < ?3 AND type = 'view'";
    let bounds = [site, &sql_time(times[0]), &sql_time(times[times.len() - 1])];
    let pages = connection
        .prepare(&format!(
            "SELECT slug, MAX(path) AS path, COUNT(*) AS views FROM {views}
            GROUP BY slug ORDER BY views DESC, slug LIMIT {LIST_LENGTH}"
        ))?
        .query_map(bounds, |row| Ok(TopPage { slug: row.get(0)?, path: row.get(1)?, views: row.get(2)? }))?
        .collect::<rusqlite::Result<_>>()?;
    let sources = connection
        .prepare(&top_sources_sql(&format!("{views} AND source_group <> 'internal'"), LIST_LENGTH, "NULL"))?
        .query_map(bounds, |row| Ok(TopSource { name: row.get(1)?, channel: row.get(2)?, views: row.get(3)? }))?
        .collect::<rusqlite::Result<_>>()?;
    let counts = times
        .windows(2)
        .map(|slot| count_views(connection, site, slot[0], slot[1]))
        .collect::<rusqlite::Result<_>>()?;

    Ok((pages, sources, counts))
}

fn count_views(connection: &Connection, site: &str, from: i64, end: i64) -> rusqlite::Result<i64> {
    connection.query_row(
        "SELECT COUNT(*) FROM events WHERE site = ?1 AND created_at >= ?2 AND created_at < ?3 AND type = 'view'",
        [site, &sql_time(from), &sql_time(end)],
        |row| row.get(0),
    )
}

fn week_report(connection: &Connection, week: &Week) -> rusqlite::Result<Vec<SiteWeek>> {
    let totals = |site: &str, from: i64, end: i64| {
        connection.query_row(
            "SELECT COUNT(CASE WHEN type = 'view' THEN 1 END),
              COUNT(CASE WHEN type = 'view' THEN visitor_hash END),
              COUNT(DISTINCT CASE WHEN type = 'view' THEN visitor_hash END),
              COALESCE(SUM(CASE WHEN type = 'like' THEN value END), 0)
            FROM events WHERE site = ?1 AND created_at >= ?2 AND created_at < ?3 AND type IN ('view', 'like')",
            [site, &sql_time(from), &sql_time(end)],
            |row| {
                Ok(WeekTotals {
                    views: row.get(0)?,
                    hashed_views: row.get(1)?,
                    visitors: row.get(2)?,
                    likes: row.get(3)?,
                })
            },
        )
    };
    let mut statement = connection.prepare("SELECT id, name, domain FROM sites WHERE removed_at IS NULL")?;
    let mut rows = statement.query([])?;
    let mut sites = Vec::new();

    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let (pages, sources, days) = details(connection, &id, &week.days)?;

        sites.push(SiteWeek {
            current: totals(&id, week.days[0], week.days[7])?,
            previous: totals(&id, week.previous_from, week.days[0])?,
            slower: slower_pages(connection, &id, [week.previous_from, week.days[0], week.days[7]])?,
            name: row.get(1)?,
            domain: row.get(2)?,
            id,
            pages,
            sources,
            days,
        });
    }

    sites.sort_by(|a, b| b.current.views.cmp(&a.current.views).then_with(|| a.domain.cmp(&b.domain)));

    Ok(sites)
}

async fn send_weekly(app: &Shared) -> rusqlite::Result<()> {
    let now = app.now();
    let week = due_week(now, &app.config.time_zone);
    let notification =
        Notification { site: String::new(), kind: "weekly", period: Some(week.first.to_string()), pause: 0 };

    if !app.db.get(|connection| notification.is_due(connection, now))? {
        return Ok(());
    }

    let read = {
        let week = week.clone();

        move |connection: &Connection| week_report(connection, &week)
    };
    let sites = app.db.report(read).await?;

    if sites.is_empty() {
        return Ok(());
    }

    send_once(app, &notification, weekly_email(&week, &sites, &app.config)).await
}

fn spike_notification(site: String) -> Notification {
    Notification { site, kind: "spike", period: None, pause: SPIKE_PAUSE }
}

/// Sites whose 24 hours up to `end` are far above their usual day, the busiest first.
fn find_spikes(connection: &Connection, now: i64, end: i64, zone: &jiff::tz::TimeZone) -> rusqlite::Result<Vec<Spike>> {
    let from = end - DAY;
    let mut starts = vec![from];

    starts.extend(days_before(from, SPIKE_BASELINE_DAYS, zone));

    let mut statement = connection.prepare(
        "SELECT id, name, domain,
          (SELECT created_at FROM events
            WHERE site = sites.id AND type = 'view' ORDER BY created_at LIMIT 1) AS first_view
        FROM sites WHERE removed_at IS NULL",
    )?;
    let mut rows = statement.query([])?;
    let mut spikes = Vec::new();

    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        let first_view = row.get::<_, Option<String>>(3)?;
        let Some(first_view) = first_view.filter(|first| *first <= sql_time(end - SPIKE_MIN_AGE)) else {
            continue;
        };
        let views = count_views(connection, &id, from, end)?;

        if views < SPIKE_MIN_VIEWS || !spike_notification(id.clone()).is_due(connection, now)? {
            continue;
        }

        // Days that ended before the first view say nothing about a usual day.
        let days = starts
            .windows(2)
            .filter(|day| sql_time(day[0]) > first_view)
            .map(|day| count_views(connection, &id, day[1], day[0]))
            .collect::<rusqlite::Result<_>>()?;
        let usual = median(days);

        if (views as f64) < SPIKE_FACTOR * usual {
            continue;
        }

        let hours: Vec<i64> = (0..=24).map(|hour| from + hour * HOUR).collect();
        let (pages, sources, hours) = details(connection, &id, &hours)?;

        spikes.push(Spike { id, name: row.get(1)?, domain: row.get(2)?, views, usual, pages, sources, hours });
    }

    spikes.sort_by_key(|spike| std::cmp::Reverse(spike.views));

    Ok(spikes)
}

async fn send_spikes(app: &Shared) -> rusqlite::Result<()> {
    let now = app.now();
    // Only full seconds, as the views are stored.
    let end = now.div_euclid(1000) * 1000;
    let zone = app.config.time_zone.clone();
    let spikes = app.db.report(move |connection| find_spikes(connection, now, end, &zone)).await?;

    for spike in spikes {
        let email = spike_email(&spike, end, &app.config);

        send_once(app, &spike_notification(spike.id), email).await?;
    }

    Ok(())
}
