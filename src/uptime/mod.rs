//! Uptime: each website that the owner chose is checked once a minute. After three failed checks in a row it is down, and the owner gets an
//! email. The checks of a day are only counted, so a website needs one small row for each day.

mod probe;

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use rusqlite::{Connection, OptionalExtension, Row, Transaction};
use serde::Serialize;
use tokio::sync::watch::channel;
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout, timeout_at};
use tokio_util::sync::CancellationToken;
use url::Url;

use self::probe::Probe;
use crate::app::{App, Shared};
use crate::errors::mail::{self, Outage};
use crate::http::{Answer, error, ok};

const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;
/// Away from the full minute, when the other scheduled work runs.
const OFFSET_MS: i64 = 30_000;
/// Each open connection takes some tens of kilobytes. With this many, 50 websites that do not answer fit in a round, unless the lookups of their names are slow too.
const CHECKS_AT_ONCE: usize = 13;
const ROUND_LIMIT: Duration = Duration::from_secs(45);
/// To find out whether there is internet here. Together with a round it is less than a minute.
const ONLINE_LIMIT: Duration = Duration::from_secs(10);
const FAILURES_TO_BE_DOWN: i64 = 3;
/// After a longer pause, such as without internet, failed checks are no longer in a row.
const MAX_GAP_MS: i64 = 5 * MINUTE_MS;
/// Between two emails that a website is down, for one that goes down again and again.
const MAIL_PAUSE_MS: i64 = 30 * MINUTE_MS;
const MAIL_RETRY_MS: i64 = 5 * MINUTE_MS;
/// An older outage is no news, such as when the emails are switched on later.
const MAIL_MAX_AGE_MS: i64 = DAY_MS;
/// The days that the numbers and the outages are kept, today included.
const DAYS: i64 = 365;
/// The page has one mark for each of the last days, or one for each of the last weeks.
const SHOWN_DAYS: i64 = 90;
const SHOWN_WEEKS: i64 = 52;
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

/// Checks all websites once a minute, until `shutdown`. The emails go out next to the checks, because a mail server can be
/// slow. One that is on its way at the end is waited for, so that nobody gets it again after a restart.
pub async fn watch(app: Shared, shutdown: CancellationToken) {
    // When the last round that was recorded began.
    let (recorded, mut news) = channel(0);
    let checks = async {
        loop {
            let wait = MINUTE_MS - (app.now() - OFFSET_MS).rem_euclid(MINUTE_MS);

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(wait as u64)) => {}
                _ = shutdown.cancelled() => return,
            }

            tokio::select! {
                result = check_sites(&app) => match result {
                    Ok(Some(begin)) => drop(recorded.send(begin)),
                    Ok(None) => {}
                    Err(error) => eprintln!("uptime: {error}"),
                },
                _ = shutdown.cancelled() => return,
            }
        }
    };
    let emails = async {
        loop {
            tokio::select! {
                _ = news.changed() => {}
                _ = shutdown.cancelled() => return,
            }

            let begin = *news.borrow_and_update();

            if let Err(error) = send_emails(&app, begin).await {
                eprintln!("uptime: {error}");
            }
        }
    };

    tokio::join!(checks, emails);
}

struct Watched {
    site: String,
    domain: String,
    address: String,
}

struct Check {
    site: Watched,
    at: i64,
    /// The milliseconds until the answer, or why the website counts as failed.
    result: Result<i64, String>,
}

/// Checks every website once. The time at which that began, or None when nothing was recorded.
pub async fn check_sites(app: &Shared) -> rusqlite::Result<Option<i64>> {
    let begin = app.now();
    let sites: Vec<Watched> = app.db.get(|connection| {
        connection
            .prepare(
                "SELECT s.id, s.domain, s.uptime_address FROM sites s LEFT JOIN monitors m ON m.site = s.id
                 WHERE s.uptime = 1 AND s.removed_at IS NULL ORDER BY m.checked_at",
            )?
            .query_map([], |row| Ok(Watched { site: row.get(0)?, domain: row.get(1)?, address: row.get(2)? }))?
            .collect()
    })?;

    if sites.is_empty() {
        return Ok(None);
    }

    let probe = Arc::new(Probe::new());
    let checks = check_all(&probe, sites, ROUND_LIMIT, || app.now()).await;

    // Without internet here, nobody knows how the websites are. One that answers proves nothing: it can be on this network.
    if checks.iter().any(|check| check.result.is_err()) {
        let is_online = timeout(ONLINE_LIMIT, probe.reaches_one_of(&app.config.online_addresses)).await;

        if is_online != Ok(true) {
            return Ok(None);
        }
    }

    app.db.write(|tx| checks.iter().try_for_each(|check| record(tx, check)))?;

    Ok(Some(begin))
}

/// Leaves out the websites whose check is not done within `limit`. Their turn comes first in the next round.
async fn check_all(probe: &Arc<Probe>, sites: Vec<Watched>, limit: Duration, now: impl Fn() -> i64) -> Vec<Check> {
    let end = Instant::now() + limit;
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

        match timeout_at(end, running.join_next()).await {
            Ok(Some(check)) => {
                let (site, result) = check.expect("a check panicked");

                checks.push(Check { site, at: now(), result });
            }
            Ok(None) | Err(_) => return checks,
        }
    }
}

fn record(tx: &Transaction, Check { site, at, result }: &Check) -> rusqlite::Result<()> {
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
        Ok(ms) => record_good(tx, &site.site, *ms, *at),
        Err(reason) => record_failed(tx, &site.site, reason, *at),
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
    let before: Option<i64> =
        tx.query_row("SELECT checked_at FROM monitors WHERE site = ?", [site], |row| row.get(0)).optional()?;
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

    tx.execute("INSERT INTO outages (site, started_at, reason) VALUES (?, ?, ?)", (site, since, reason))?;

    // The three failed checks, each on its own day.
    [Some(since), before, Some(now)].into_iter().flatten().try_for_each(|at| count(tx, site, at, (0, 1, 0)))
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

/// One email about the websites that are down, and one about those that are up again. Only what was checked since `begin`
/// is news.
pub async fn send_emails(app: &App, begin: i64) -> rusqlite::Result<()> {
    if app.mailer.is_on() {
        send_due(app, begin, true).await?;
        send_due(app, begin, false).await?;
    }

    Ok(())
}

async fn send_due(app: &App, begin: i64, is_down: bool) -> rusqlite::Result<()> {
    let now = app.now();
    // "Up again" waits when the website already fails again. It also tells about earlier outages that no email named yet.
    let due: Vec<Outage> = app.db.get(|connection| {
        connection
            .prepare(
                "SELECT o.id, s.domain, o.started_at, o.ended_at, o.reason
                 FROM outages o JOIN sites s ON s.id = o.site JOIN monitors m ON m.site = o.site
                 WHERE o.told < 2 AND o.quiet_until <= ?1 AND s.uptime = 1 AND s.removed_at IS NULL
                   AND m.checked_at >= ?4
                   AND (COALESCE(s.down_mailed_at, 0) <= ?5
                     OR NOT ?3 AND EXISTS (SELECT 1 FROM outages WHERE site = o.site AND told = 1 AND quiet_until <= ?1))
                   AND CASE WHEN ?3 THEN o.ended_at IS NULL AND o.told = 0 ELSE o.ended_at > ?2 AND m.failures = 0 END
                 ORDER BY o.started_at LIMIT 50",
            )?
            .query_map((now, now - MAIL_MAX_AGE_MS, is_down, begin, now - MAIL_PAUSE_MS), |row| {
                Ok(Outage {
                    id: row.get(0)?,
                    domain: row.get(1)?,
                    started_at: row.get(2)?,
                    ended_at: row.get(3)?,
                    reason: row.get(4)?,
                })
            })?
            .collect()
    })?;

    if due.is_empty() {
        return Ok(());
    }

    // When the send fails, a later round tries again. The same after a crash: twice is better than never.
    app.db.write(|tx| {
        due.iter().try_for_each(|outage| {
            tx.execute("UPDATE outages SET quiet_until = ? WHERE id = ?", (now + MAIL_RETRY_MS, outage.id)).map(drop)
        })
    })?;

    if !app.mailer.send(mail::compose_outages(&app.config, &due)).await {
        return Ok(());
    }

    app.db.write(|tx| {
        for Outage { id, .. } in &due {
            if is_down {
                tx.execute(
                    "UPDATE sites SET down_mailed_at = ? WHERE id = (SELECT site FROM outages WHERE id = ?)",
                    (app.now(), id),
                )?;
                // Not an outage that the owner's change ended while the email was sent: that one has 2 already.
                tx.execute("UPDATE outages SET told = 1, quiet_until = 0 WHERE id = ? AND told < 2", [id])?;
            } else {
                tx.execute("UPDATE outages SET told = 2 WHERE id = ?", [id])?;
            }
        }

        Ok(())
    })
}

/// Deletes the numbers and outages that are past their time, and gives up on emails that are too late. Whether that worked.
pub fn daily(app: &App) -> bool {
    let now = app.now();
    let result = app.db.write(|tx| {
        tx.execute("DELETE FROM uptime_daily WHERE day <= ?", [now.div_euclid(DAY_MS) - DAYS])?;
        tx.execute("UPDATE outages SET told = 2 WHERE told < 2 AND ended_at < ?", [now - MAIL_MAX_AGE_MS])?;
        tx.execute("DELETE FROM outages WHERE ended_at < ?", [now - DAYS * DAY_MS])
    });

    if let Err(error) = &result {
        eprintln!("uptime: old numbers not deleted: {error}");
    }

    result.is_ok()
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

/// The checks of one UTC day, or of the seven days from there.
#[derive(Serialize, Clone, Copy, Default)]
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
    uptime_12mo: Option<f64>,
    /// Oldest first, only days with checks.
    days: Vec<Day>,
    weeks: Vec<Day>,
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
            uptime_12mo: None,
            days: Vec::new(),
            weeks: Vec::new(),
        })
    }

    /// `all` has the days that are kept, oldest first.
    fn sum_up(&mut self, all: &[Day], today: i64) {
        // Of `number` days, the last one of them `ago` days before today.
        let sum = |number: i64, ago: i64| {
            let begin = today - ago - number + 1;
            let days = all.iter().filter(|day| (begin..begin + number).contains(&day.day));

            days.fold(Day { day: begin, ..Day::default() }, |sum, day| Day {
                up: sum.up + day.up,
                down: sum.down + day.down,
                up_ms: sum.up_ms + day.up_ms,
                ..sum
            })
        };
        let share = |days: i64| {
            let Day { up, down, .. } = sum(days, 0);

            (up + down > 0).then(|| up as f64 / (up + down) as f64)
        };
        let week = sum(7, 0);

        self.ms_7d = (week.up > 0).then(|| week.up_ms / week.up);
        self.uptime_7d = share(7);
        self.uptime_30d = share(30);
        self.uptime_90d = share(90);
        self.uptime_12mo = share(DAYS);
        self.days = all.iter().filter(|day| day.day > today - SHOWN_DAYS).copied().collect();
        self.weeks = (0..SHOWN_WEEKS).rev().map(|ago| sum(7, 7 * ago)).filter(|week| week.up + week.down > 0).collect();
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
        let all: Vec<Day> = days
            .query_map((&site.id, today - DAYS), |row| {
                Ok(Day { day: row.get(0)?, up: row.get(1)?, down: row.get(2)?, up_ms: row.get(3)? })
            })?
            .collect::<rusqlite::Result<_>>()?;

        site.sum_up(&all, today);
    }

    let outages = connection
        .prepare(
            "SELECT o.id, o.site, s.domain, o.started_at, o.ended_at, o.reason FROM outages o JOIN sites s ON s.id = o.site
             WHERE s.removed_at IS NULL AND COALESCE(o.ended_at, ?1) >= ?1 - ?2 ORDER BY o.started_at DESC LIMIT ?3",
        )?
        .query_map([now, DAYS * DAY_MS, MAX_LISTED], |row| {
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

    ok(&app.db.report(move |connection| overview(connection, now)).await?)
}

/// Below `/dashboard/api`. The caller has checked the login and the origin.
pub fn admin_routes() -> Router<Shared> {
    Router::new().route("/uptime", get(show).fallback(|| async { error(StatusCode::NOT_FOUND, "Not found") }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_round_ends_in_time_and_leaves_out_what_is_not_done() {
        // Connections wait in its queue, so nothing answers.
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        let site = |address: std::net::SocketAddr| Watched {
            site: address.to_string(),
            domain: "example.com".to_string(),
            address: format!("http://{address}/"),
        };
        let sites = vec![site(silent.local_addr().unwrap()), site(closed)];
        let checks = check_all(&Arc::new(Probe::new()), sites, Duration::from_millis(300), || 7).await;

        assert_eq!(checks.len(), 1);
        assert_eq!((checks[0].site.site.clone(), checks[0].at), (closed.to_string(), 7));
        assert!(checks[0].result.is_err());
    }
}
