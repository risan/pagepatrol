//! Uptime: each website is checked once a minute. After three failed checks in a row it is down, and the owner gets an
//! email. The checks of a day are only counted, so a website needs one small row for each day.

mod probe;

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use rusqlite::{Connection, Row, Transaction};
use serde::Serialize;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use url::Url;

use self::probe::{Outcome, Probe};
use crate::app::{App, Shared};
use crate::errors::mail::{self, Outage};
use crate::http::{Answer, error, ok};

const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;
/// Away from the full minute, when the other scheduled work runs.
const OFFSET_MS: i64 = 30_000;
/// Each open connection takes some tens of kilobytes.
const CHECKS_AT_ONCE: usize = 4;
const FAILURES_TO_BE_DOWN: i64 = 3;
/// After a longer pause, such as without internet, failed checks are no longer in a row.
const MAX_GAP_MS: i64 = 5 * MINUTE_MS;
/// Between two emails that a website is down, for one that goes down again and again.
const MAIL_PAUSE_MS: i64 = 30 * MINUTE_MS;
const MAIL_RETRY_MS: i64 = 5 * MINUTE_MS;
/// An older outage is no news, such as when the emails are switched on later.
const MAIL_MAX_AGE_MS: i64 = DAY_MS;
/// The days that the numbers and the outages are kept, today included.
const DAYS: i64 = 90;
const MAX_LISTED: i64 = 200;
const MAX_ADDRESS: usize = 500;

/// The address to check, from what the owner set: nothing, a path on the domain, or a full address.
fn address_of(domain: &str, text: &str) -> Option<Url> {
    if text.is_empty() || text.starts_with('/') {
        return Url::parse(&format!("https://{domain}{text}")).ok();
    }

    Url::parse(text).ok().filter(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
    })
}

/// What the owner typed, when it is an address that can be checked.
pub fn clean_address(domain: &str, text: &str) -> Option<String> {
    let text = text.trim();

    (text.len() <= MAX_ADDRESS && address_of(domain, text).is_some()).then(|| text.to_string())
}

/// Checks all websites once a minute, until `shutdown`.
pub async fn watch(app: Shared, shutdown: CancellationToken) {
    loop {
        let wait = MINUTE_MS - (app.now() - OFFSET_MS).rem_euclid(MINUTE_MS);

        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(wait as u64)) => {}
            _ = shutdown.cancelled() => return,
        }

        tokio::select! {
            result = round(&app) => {
                if let Err(error) = result {
                    eprintln!("uptime: {error}");
                }
            }
            _ = shutdown.cancelled() => return,
        }
    }
}

struct Watched {
    site: String,
    domain: String,
    address: String,
}

/// Checks every website once, and sends the emails that are due.
pub async fn round(app: &Shared) -> rusqlite::Result<()> {
    let sites: Vec<Watched> = app.db.get(|connection| {
        connection
            .prepare("SELECT id, domain, uptime_address FROM sites WHERE uptime = 1 AND removed_at IS NULL")?
            .query_map([], |row| Ok(Watched { site: row.get(0)?, domain: row.get(1)?, address: row.get(2)? }))?
            .collect()
    })?;

    if !sites.is_empty() {
        let probe = Arc::new(Probe::new());
        let checks = check_all(&probe, sites).await;
        let is_online = checks.iter().all(|(_, outcome)| outcome.result.is_ok())
            || checks.iter().any(|(_, outcome)| outcome.is_online)
            || probe.reaches_one_of(&app.config.online_hosts).await;

        // Without internet here, nobody knows how the websites are, and no email would arrive.
        if !is_online {
            return Ok(());
        }

        let now = app.now();

        app.db.write(|tx| checks.iter().try_for_each(|(site, outcome)| record(tx, site, &outcome.result, now)))?;
    }

    send_emails(app).await
}

async fn check_all(probe: &Arc<Probe>, sites: Vec<Watched>) -> Vec<(Watched, Outcome)> {
    let mut checks = Vec::with_capacity(sites.len());
    let mut waiting = sites.into_iter().filter_map(|site| Some((address_of(&site.domain, &site.address)?, site)));
    let mut running = JoinSet::new();

    loop {
        while running.len() < CHECKS_AT_ONCE
            && let Some((address, site)) = waiting.next()
        {
            let probe = probe.clone();

            running.spawn(async move { (site, probe.check(address).await) });
        }

        match running.join_next().await {
            Some(check) => checks.push(check.expect("a check panicked")),
            None => return checks,
        }
    }
}

fn record(tx: &Transaction, site: &Watched, result: &Result<i64, String>, now: i64) -> rusqlite::Result<()> {
    // The owner can change or remove a website while it is checked.
    let is_current: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM sites WHERE id = ? AND uptime_address = ? AND uptime = 1 AND removed_at IS NULL)",
        [&site.site, &site.address],
        |row| row.get(0),
    )?;

    if !is_current {
        return Ok(());
    }

    match result {
        Ok(ms) => record_good(tx, &site.site, *ms, now),
        Err(reason) => record_failed(tx, &site.site, reason, now),
    }
}

fn record_good(tx: &Transaction, site: &str, ms: i64, now: i64) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO monitors (site, checked_at, good_at, ms) VALUES (?1, ?2, ?2, ?3)
         ON CONFLICT (site) DO UPDATE SET checked_at = ?2, good_at = ?2, ms = ?3, failures = 0, failing_since = NULL,
           reason = NULL",
        (site, now, ms),
    )?;
    tx.execute("UPDATE outages SET ended_at = ? WHERE site = ? AND ended_at IS NULL", (now, site))?;

    count(tx, site, now, (1, 0, ms))
}

fn record_failed(tx: &Transaction, site: &str, reason: &str, now: i64) -> rusqlite::Result<()> {
    let (failures, since, has_answered): (i64, i64, bool) = tx.query_row(
        "INSERT INTO monitors (site, checked_at, failures, failing_since, reason) VALUES (?1, ?2, 1, ?2, ?3)
         ON CONFLICT (site) DO UPDATE SET checked_at = ?2, reason = ?3,
           failures = CASE WHEN failures = 0 OR checked_at < ?4 THEN 1 ELSE failures + 1 END,
           failing_since = CASE WHEN failures = 0 OR checked_at < ?4 THEN ?2 ELSE failing_since END
         RETURNING failures, failing_since, good_at IS NOT NULL",
        (site, now, reason, now - MAX_GAP_MS),
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;

    // A website that is not online yet, or a wrong address, is not down.
    if !has_answered {
        return Ok(());
    }

    let is_down: bool =
        tx.query_row("SELECT EXISTS (SELECT 1 FROM outages WHERE site = ? AND ended_at IS NULL)", [site], |row| {
            row.get(0)
        })?;

    if is_down {
        return count(tx, site, now, (0, 1, 0));
    }

    if failures < FAILURES_TO_BE_DOWN {
        return Ok(());
    }

    tx.execute(
        "INSERT INTO outages (site, started_at, reason, quiet_until)
         SELECT ?1, ?2, ?3, COALESCE(MAX(down_mailed_at) + ?4, 0) FROM outages WHERE site = ?1",
        (site, since, reason, MAIL_PAUSE_MS),
    )?;

    count(tx, site, now, (0, failures, 0))
}

fn count(tx: &Transaction, site: &str, now: i64, (up, down, ms): (i64, i64, i64)) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO uptime_daily (site, day, up, down, up_ms) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (site, day) DO UPDATE SET up = up + ?3, down = down + ?4, up_ms = up_ms + ?5",
        (site, now.div_euclid(DAY_MS), up, down, ms),
    )?;

    Ok(())
}

/// For a website that is removed, no longer checked, or checked at another address: it must answer once before it can be
/// down again. The numbers stay.
pub fn start_over(tx: &Transaction, site: &str, now: i64) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM monitors WHERE site = ?", [site])?;
    tx.execute(
        "UPDATE outages SET ended_at = COALESCE(ended_at, ?), told = 2 WHERE site = ? AND told < 2",
        (now, site),
    )?;

    Ok(())
}

/// One email about the websites that are down, and one about those that are up again. A failed one is tried again.
async fn send_emails(app: &App) -> rusqlite::Result<()> {
    if !app.mailer.is_on() {
        return Ok(());
    }

    let now = app.now();
    let due: Vec<Outage> = app.db.get(|connection| {
        connection
            .prepare(
                "SELECT o.id, s.domain, o.started_at, o.ended_at, o.reason, o.told FROM outages o JOIN sites s ON s.id = o.site
                 WHERE o.told < 2 AND o.quiet_until <= ?1 AND (o.told = 0 OR o.ended_at IS NOT NULL)
                   AND COALESCE(o.ended_at, ?1) > ?2
                 ORDER BY o.started_at LIMIT 50",
            )?
            .query_map([now, now - MAIL_MAX_AGE_MS], |row| {
                Ok(Outage {
                    id: row.get(0)?,
                    domain: row.get(1)?,
                    started_at: row.get(2)?,
                    ended_at: row.get(3)?,
                    reason: row.get(4)?,
                    told: row.get(5)?,
                })
            })?
            .collect()
    })?;
    let (ended, open): (Vec<Outage>, Vec<Outage>) = due.into_iter().partition(|outage| outage.ended_at.is_some());

    for (outages, told) in [(open, 1), (ended, 2)] {
        if outages.is_empty() {
            continue;
        }

        // When the send fails, or the server stops here, a later round tries again.
        app.db.write(|tx| {
            outages.iter().try_for_each(|outage| {
                tx.execute("UPDATE outages SET quiet_until = ? WHERE id = ?", (now + MAIL_RETRY_MS, outage.id))
                    .map(drop)
            })
        })?;

        if !app.mailer.send(mail::compose_outages(&app.config, &outages)).await {
            continue;
        }

        app.db.write(|tx| {
            outages.iter().try_for_each(|outage| {
                // Not one that the owner's change ended while the email was sent.
                tx.execute(
                    "UPDATE outages SET told = ?1, quiet_until = 0,
                       down_mailed_at = CASE told WHEN 0 THEN ?2 ELSE down_mailed_at END
                     WHERE id = ?3 AND told = ?4",
                    (told, now, outage.id, outage.told),
                )
                .map(drop)
            })
        })?;
    }

    Ok(())
}

/// Deletes the numbers and outages that are past their time.
pub fn daily(app: &App) {
    let now = app.now();
    let result = app.db.write(|tx| {
        tx.execute("DELETE FROM uptime_daily WHERE day <= ?", [now.div_euclid(DAY_MS) - DAYS])?;
        tx.execute("DELETE FROM outages WHERE ended_at < ?", [now - DAYS * DAY_MS])
    });

    if let Err(error) = result {
        eprintln!("uptime: old numbers not deleted: {error}");
    }
}

#[derive(Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Status {
    Up,
    Down,
    /// It did not answer yet, not even once.
    Waiting,
    Off,
}

/// The checks of one UTC day.
#[derive(Serialize)]
struct Day {
    day: i64,
    up: i64,
    down: i64,
    /// Of all good checks together.
    up_ms: i64,
}

#[derive(Serialize)]
struct Site {
    id: String,
    name: String,
    domain: String,
    address: String,
    status: Status,
    checked_at: Option<i64>,
    down_since: Option<i64>,
    /// Why the last check failed.
    reason: Option<String>,
    /// How long the last good answer took.
    ms: Option<i64>,
    ms_7d: Option<i64>,
    /// From 0 to 1. None without checks.
    uptime_7d: Option<f64>,
    uptime_30d: Option<f64>,
    uptime_90d: Option<f64>,
    /// Oldest first, only days with checks.
    days: Vec<Day>,
}

impl Site {
    fn read(row: &Row) -> rusqlite::Result<Site> {
        let domain: String = row.get(2)?;
        let set_address: String = row.get(3)?;
        let is_on: bool = row.get(4)?;
        let good_at: Option<i64> = row.get(6)?;
        let down_since: Option<i64> = row.get(9)?;

        Ok(Site {
            id: row.get(0)?,
            name: row.get(1)?,
            address: address_of(&domain, &set_address).map_or(set_address, String::from),
            domain,
            status: match (is_on, good_at, down_since) {
                (false, ..) => Status::Off,
                (_, None, _) => Status::Waiting,
                (_, _, Some(_)) => Status::Down,
                _ => Status::Up,
            },
            checked_at: row.get(5)?,
            down_since,
            reason: row.get(8)?,
            ms: row.get(7)?,
            ms_7d: None,
            uptime_7d: None,
            uptime_30d: None,
            uptime_90d: None,
            days: Vec::new(),
        })
    }

    fn sum_up(&mut self, today: i64) {
        let last = |number: i64| {
            let days = self.days.iter().filter(move |day| day.day > today - number);

            days.fold((0, 0, 0), |sum, day| (sum.0 + day.up, sum.1 + day.down, sum.2 + day.up_ms))
        };
        let share = |(up, down, _): (i64, i64, i64)| (up + down > 0).then(|| up as f64 / (up + down) as f64);
        let week = last(7);

        self.ms_7d = (week.0 > 0).then(|| week.2 / week.0);
        self.uptime_7d = share(week);
        self.uptime_30d = share(last(30));
        self.uptime_90d = share(last(DAYS));
    }
}

#[derive(Serialize)]
struct PastOutage {
    id: i64,
    site: String,
    domain: String,
    started_at: i64,
    ended_at: Option<i64>,
    reason: String,
}

#[derive(Serialize)]
struct Overview {
    /// The number of days since 1970, in UTC.
    today: i64,
    sites: Vec<Site>,
    /// Newest first.
    outages: Vec<PastOutage>,
}

fn overview(connection: &Connection, now: i64) -> rusqlite::Result<Overview> {
    let today = now.div_euclid(DAY_MS);
    let mut sites: Vec<Site> = connection
        .prepare(
            "SELECT s.id, s.name, s.domain, s.uptime_address, s.uptime, m.checked_at, m.good_at, m.ms, m.reason,
               (SELECT started_at FROM outages WHERE site = s.id AND ended_at IS NULL)
             FROM sites s LEFT JOIN monitors m ON m.site = s.id WHERE s.removed_at IS NULL ORDER BY s.domain",
        )?
        .query_map([], Site::read)?
        .collect::<rusqlite::Result<_>>()?;
    let mut days =
        connection.prepare("SELECT day, up, down, up_ms FROM uptime_daily WHERE site = ? AND day > ? ORDER BY day")?;

    for site in &mut sites {
        site.days = days
            .query_map((&site.id, today - DAYS), |row| {
                Ok(Day { day: row.get(0)?, up: row.get(1)?, down: row.get(2)?, up_ms: row.get(3)? })
            })?
            .collect::<rusqlite::Result<_>>()?;
        site.sum_up(today);
    }

    let outages = connection
        .prepare(
            "SELECT o.id, o.site, s.domain, o.started_at, o.ended_at, o.reason FROM outages o JOIN sites s ON s.id = o.site
             WHERE s.removed_at IS NULL ORDER BY o.started_at DESC LIMIT ?",
        )?
        .query_map([MAX_LISTED], |row| {
            Ok(PastOutage {
                id: row.get(0)?,
                site: row.get(1)?,
                domain: row.get(2)?,
                started_at: row.get(3)?,
                ended_at: row.get(4)?,
                reason: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;

    Ok(Overview { today, sites, outages })
}

async fn show(State(app): State<Shared>) -> Answer {
    let now = app.now();

    ok(&app.db.get(|connection| overview(connection, now))?)
}

/// Below `/dashboard/api`. The caller has checked the login and the origin.
pub fn admin_routes() -> Router<Shared> {
    Router::new().route("/uptime", get(show).fallback(|| async { error(StatusCode::NOT_FOUND, "Not found") }))
}
