//! The statistics page that anyone may open, for a site that switched it on.

use std::collections::HashMap;
use std::sync::LazyLock;

use axum::body::Body;
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, State};
use axum::http::{Request, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use super::collect::check_limit;
use super::sites::{Site, find_by_id};
use super::sources::{CHANNEL_SQL, Channel, label_sql};
use super::text::{escape_html, fixed, month, number, page_link, round, short_month};
use super::time::{Granularity, HOUR, MINUTE, Period, Window, civil, sql_time};
use super::{Answer, Problem};
use crate::app::{App, Shared};
use crate::http::Query;

/// An address that few people opened can be a secret, and a country with one reader can point to a person.
const MIN_VIEWS: i64 = 5;
const MAX_ROWS: usize = 10;
const REQUESTS_PER_MINUTE: u32 = 120;
const REFRESH: i64 = HOUR;
/// Time for one request to make a report, before another one may try.
const LEASE: i64 = MINUTE;
const PERIODS: [(Period, &str); 3] =
    [(Period::Days7, "7 days"), (Period::Days30, "30 days"), (Period::Months12, "12 months")];
/// `CODE Name` on each line.
const COUNTRIES: &str = include_str!("countries.txt");
const STYLE: &str = include_str!("public_page.css");

/// Only names that PagePatrol knows: any other host can be private, such as a company's own wiki, or spam.
static SOURCE_SQL: LazyLock<String> = LazyLock::new(|| {
    format!(
        "CASE {} WHEN 'internal' THEN NULL WHEN 'direct' THEN '{}' WHEN 'campaign' THEN '{}' ELSE {} END",
        *CHANNEL_SQL,
        Channel::Direct.label(),
        Channel::Campaign.label(),
        label_sql(&format!("'{}'", Channel::Other.label()))
    )
});

#[derive(Clone, Default, Serialize, Deserialize)]
struct Counts {
    views: i64,
    visitors: i64,
    /// Views that have a visitor ID. Older views have none.
    hashed_views: i64,
}

#[derive(Serialize, Deserialize)]
struct Point {
    bucket: String,
    #[serde(flatten)]
    counts: Counts,
}

#[derive(Serialize, Deserialize)]
struct Row {
    name: String,
    views: i64,
    /// Missing when one ID stands for several addresses: one of them can be a secret.
    #[serde(default)]
    path: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct List {
    rows: Vec<Row>,
    /// Views of the rows that are left out.
    other: i64,
}

#[derive(Serialize, Deserialize)]
struct Report {
    made_at: i64,
    totals: Counts,
    likes: i64,
    points: Vec<Point>,
    pages: List,
    sources: List,
    countries: List,
    devices: List,
}

pub async fn show(
    State(app): State<Shared>,
    id: Result<Path<String>, PathRejection>,
    request: Request<Body>,
) -> Answer {
    if check_limit(&app, request.headers(), "public", REQUESTS_PER_MINUTE).is_err() {
        return Ok(message(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many requests",
            "Wait a minute, then load the page again.",
        ));
    }

    let site = match id {
        Ok(Path(id)) => app.db.get(|connection| find_by_id(connection, &id))?,
        Err(_) => None,
    };
    // The same answer for an unknown site and for one that is off, so nobody learns which sites exist.
    let Some(site) = site.filter(|site| site.public_stats == 1) else {
        return Ok(message(
            StatusCode::NOT_FOUND,
            "No public statistics here",
            "Check the address. The owner may have switched this page off.",
        ));
    };
    let requested = Query::of(&request).get("period").unwrap_or_default().to_string();
    let period =
        PERIODS.iter().map(|(period, _)| *period).find(|period| period.name() == requested).unwrap_or(Period::Days30);

    Ok(match load(&app, &site.id, period).await? {
        Some(report) => page(&site, period, &report),
        None => message(
            StatusCode::SERVICE_UNAVAILABLE,
            "The first numbers are being prepared",
            "Load the page again in a few seconds.",
        ),
    })
}

/// The saved report. When it is due, one request makes a new one, and the others get the old one meanwhile. None while
/// the first report is being made.
async fn load(app: &App, site: &str, period: Period) -> Result<Option<Report>, Problem> {
    let now = app.now();
    let at = sql_time(now);
    let saved: Option<(Option<String>, String)> = app.db.get(|connection| {
        let sql = "SELECT report, refresh_at FROM public_reports WHERE site = ?1 AND period = ?2";

        connection.query_row(sql, [site, period.name()], |row| Ok((row.get(0)?, row.get(1)?))).optional()
    })?;
    let is_fresh = saved.as_ref().is_some_and(|(_, refresh_at)| *refresh_at > at);
    let last: Option<Report> = saved.and_then(|(report, _)| serde_json::from_str(&report?).ok());

    if is_fresh {
        return Ok(last);
    }

    let claimed = app.db.write(|tx| {
        tx.execute(
            "INSERT INTO public_reports (site, period, refresh_at) VALUES (?1, ?2, ?3)
            ON CONFLICT (site, period) DO UPDATE SET refresh_at = ?3 WHERE refresh_at <= ?4",
            [site, period.name(), &sql_time(now + LEASE), &at],
        )
    })?;

    if claimed == 0 {
        return Ok(last);
    }

    let id = site.to_string();
    let made = app.db.report(move |connection| read_report(connection, &id, period, now)).await;
    let report = match (made, last) {
        (Ok(report), _) => report,
        (Err(error), Some(last)) => {
            eprintln!("Problem with the public page: {error}");

            return Ok(Some(last));
        }
        (Err(error), None) => return Err(error.into()),
    };
    let text = serde_json::to_string(&report).expect("the report is plain data");

    app.db.write(|tx| {
        tx.execute(
            "UPDATE public_reports SET report = ?3, refresh_at = ?4 WHERE site = ?1 AND period = ?2",
            [site, period.name(), &text, &sql_time(now + REFRESH)],
        )
    })?;

    Ok(Some(report))
}

fn public_list(mut rows: Vec<Row>, total: i64) -> List {
    rows.retain(|row| row.views >= MIN_VIEWS);
    rows.truncate(MAX_ROWS);

    List { other: total - rows.iter().map(|row| row.views).sum::<i64>(), rows }
}

fn sorted(totals: HashMap<String, i64>) -> Vec<Row> {
    let mut rows: Vec<_> = totals.into_iter().map(|(name, views)| Row { name, views, path: None }).collect();

    rows.sort_by(|a, b| {
        b.views.cmp(&a.views).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())).then(a.name.cmp(&b.name))
    });

    rows
}

/// Whole days in UTC. The visitor hash changes at midnight UTC, so the visitors of the days add up to the visitors of
/// the period.
fn read_report(connection: &Connection, site: &str, period: Period, now: i64) -> rusqlite::Result<Report> {
    let window = Window::new(period, now, 0, None, 0);
    let rows = "events WHERE site = ?1 AND created_at >= ?2 AND created_at < ?3";
    let values = [site, &sql_time(window.from), &sql_time(window.current_limit)];
    let mut points: Vec<Point> = window
        .buckets
        .iter()
        .map(|start| Point { bucket: window.granularity.label(*start), counts: Counts::default() })
        .collect();
    let mut totals = Counts::default();
    let mut likes = 0;
    let mut statement = connection.prepare(&format!(
        "SELECT strftime('{}', created_at) AS bucket,
          SUM(type = 'view'), COUNT(DISTINCT CASE WHEN type = 'view' THEN visitor_hash END),
          SUM(type = 'view' AND visitor_hash IS NOT NULL), SUM(CASE WHEN type = 'like' THEN value ELSE 0 END)
        FROM {rows} AND type IN ('view', 'like') GROUP BY 1",
        window.granularity.sql_format()
    ))?;
    let mut found = statement.query(values)?;

    while let Some(row) = found.next()? {
        let bucket: String = row.get(0)?;
        let counts = Counts { views: row.get(1)?, visitors: row.get(2)?, hashed_views: row.get(3)? };

        totals.views += counts.views;
        totals.visitors += counts.visitors;
        totals.hashed_views += counts.hashed_views;
        likes += row.get::<_, i64>(4)?;

        if let Some(point) = points.iter_mut().find(|point| point.bucket == bucket) {
            point.counts = counts;
        }
    }

    // The first version stored addresses as they came, also with "?token=…".
    let pages = connection
        .prepare(&format!(
            "SELECT slug, MAX(path) AS path, MIN(path) = MAX(path) AS one_path, COUNT(*) AS views FROM {rows}
          AND type = 'view' AND path GLOB '/*' AND path NOT GLOB '*[?#]*'
        GROUP BY slug HAVING views >= {MIN_VIEWS} ORDER BY views DESC, slug ASC LIMIT {MAX_ROWS}"
        ))?
        .query_map(values, |row| {
            let path: Option<String> = if row.get(2)? { Some(row.get(1)?) } else { None };
            let name = path.clone().map_or_else(|| row.get(0), Ok)?;

            Ok(Row { name, views: row.get(3)?, path })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut totals_by: [HashMap<String, i64>; 3] = Default::default();
    let mut statement = connection.prepare(&format!(
        "SELECT country, device, {} AS source, COUNT(*) FROM {rows} AND type = 'view' GROUP BY 1, 2, 3",
        *SOURCE_SQL
    ))?;
    let mut found = statement.query(values)?;

    while let Some(row) = found.next()? {
        let views: i64 = row.get(3)?;

        for (column, totals) in totals_by.iter_mut().enumerate() {
            if let Some(name) = row.get::<_, Option<String>>(column)?.filter(|name| !name.is_empty()) {
                *totals.entry(name).or_default() += views;
            }
        }
    }

    let [countries, devices, sources] = totals_by;
    let external = sources.values().sum();

    Ok(Report {
        made_at: now,
        likes,
        points,
        pages: public_list(pages, totals.views),
        sources: public_list(sorted(sources), external),
        countries: public_list(sorted(countries), totals.views),
        devices: public_list(sorted(devices), totals.views),
        totals,
    })
}

fn country_name(code: &str) -> &str {
    // Cloudflare reports the Tor network as T1.
    if code == "T1" {
        return "Tor network";
    }

    COUNTRIES
        .lines()
        .filter_map(|line| line.split_once(' '))
        .find(|(own, _)| *own == code)
        .map_or(code, |(_, name)| name)
}

/// `2026-06-10` or `2026-06` as `Jun 10`, `Jun 2026` or, when long, `June 2026`.
fn bucket_name(bucket: &str, long: bool) -> String {
    let number = |range: std::ops::Range<usize>| bucket.get(range).and_then(|text| text.parse().ok()).unwrap_or(1);
    let name = number(5..7);

    match bucket.len() {
        7 if long => format!("{} {}", month(name), &bucket[..4]),
        7 => format!("{} {}", short_month(name), &bucket[..4]),
        _ => format!("{} {}", short_month(name), number(8..10)),
    }
}

/// The first round number at or above the highest bar, so the label of the line is easy to read.
fn chart_top(highest: i64) -> i64 {
    let step = 10_i64.pow(highest.max(1).ilog10());

    [1, 2, 3, 4, 6, 8, 10].iter().map(|factor| factor * step).find(|top| *top >= highest).unwrap_or(highest).max(4)
}

/// Without a visitor ID on every view, the number of visitors is a minimum, or not known at all.
fn visitor_count(Counts { views, visitors, hashed_views }: &Counts) -> String {
    if *views > 0 && *hashed_views == 0 {
        return "not known".to_string();
    }

    number(*visitors) + if hashed_views < views { " or more" } else { "" }
}

fn chart(points: &[Point], granularity: Granularity) -> String {
    let top = chart_top(points.iter().map(|point| point.counts.views).max().unwrap_or_default());
    let height = |value: i64| fixed(value as f64 / top as f64 * 100.0, 2);
    let mut bars = String::new();
    let mut rows = String::new();

    for Point { bucket, counts } in points {
        bars += &format!(
            r#"<i title="{}. Views: {}. Visitors: {}."><b style="height:{}%"></b><b class="visitors" style="height:{}%"></b></i>"#,
            bucket_name(bucket, true),
            number(counts.views),
            visitor_count(counts),
            height(counts.views),
            height(counts.visitors)
        );
    }

    for Point { bucket, counts } in points.iter().rev() {
        rows += &format!(
            r#"<tr><th scope="row">{}</th><td>{}</td><td>{}</td></tr>"#,
            bucket_name(bucket, true),
            number(counts.views),
            visitor_count(counts)
        );
    }

    let labels: String = [0, (points.len() - 1) / 2, points.len() - 1]
        .iter()
        .map(|index| format!("<span>{}</span>", bucket_name(&points[*index].bucket, false)))
        .collect();
    let (title, column) = if granularity == Granularity::Month { ("By month", "Month") } else { ("By day", "Day") };

    format!(
        r#"<section class="panel">
  <h2>{title} <span class="legend"><i></i> Views <i class="visitors"></i> Visitors</span></h2>
  <div class="chart" aria-hidden="true">
    <div class="scale"><span>{}</span><span>{}</span><span>0</span></div>
    <div class="bars">{bars}</div>
    <div class="dates">{labels}</div>
  </div>
  <details><summary>Show the numbers</summary>
    <table><thead><tr><th scope="col">{column}</th><th scope="col">Views</th><th scope="col">Visitors</th></tr></thead><tbody>{rows}</tbody></table>
  </details>
</section>"#,
        number(top),
        number(top / 2)
    )
}

/// `name` gives safe HTML.
fn list(title: &str, other: &str, list: &List, columns: u8, name: impl Fn(&Row) -> String) -> String {
    let total = list.rows.iter().map(|row| row.views).sum::<i64>() + list.other;
    let item = |class: &str, name: &str, views: i64| {
        let share = round(views as f64 / total as f64 * 100.0);
        let text = if share < 1 { "&lt;1".to_string() } else { share.to_string() };

        format!(
            r#"<li{class} style="--share:{share}%"><span class="name">{name}</span><span class="count">{}</span><span class="share">{text}%</span></li>"#,
            number(views)
        )
    };
    let mut items: String = list.rows.iter().map(|row| item("", &name(row), row.views)).collect();

    if list.other > 0 {
        items += &item(r#" class="other""#, other, list.other);
    }

    if items.is_empty() {
        return items;
    }

    format!(r#"<section class="panel columns-{columns}"><h2>{title} <span>Views</span></h2><ol>{items}</ol></section>"#)
}

fn visitor_stat(counts: &Counts) -> String {
    if counts.views > 0 && counts.hashed_views == 0 {
        return r#"<dd>–</dd><dd class="note">not known</dd>"#.to_string();
    }

    let note = if counts.hashed_views < counts.views { r#"<dd class="note">or more</dd>"# } else { "" };

    format!("<dd>{}</dd>{note}", number(counts.visitors))
}

/// `May 20, 2026, 02:05`
fn time_name(at: i64) -> String {
    let at = civil(at);

    format!("{} {}, {}, {:02}:{:02}", short_month(at.month()), at.day(), at.year(), at.hour(), at.minute())
}

fn page(site: &Site, period: Period, report: &Report) -> Response {
    let (name, domain) = (escape_html(&site.name), escape_html(&site.domain));
    let tabs: String = PERIODS
        .iter()
        .map(|(value, label)| {
            let current = if *value == period { r#" aria-current="page""# } else { "" };

            format!(r#"<a href="?period={}"{current}>{label}</a>"#, value.name())
        })
        .collect();
    let page_name = |row: &Row| {
        let text = escape_html(&row.name);

        match row.path.as_ref().and_then(|path| page_link(&site.domain, path)) {
            Some(link) => format!(r#"<a href="{}" title="{text}">{text}</a>"#, escape_html(&link)),
            None => text,
        }
    };
    let device_name = |row: &Row| {
        let mut letters = row.name.chars();
        let first = letters.next().map(|letter| letter.to_uppercase().to_string()).unwrap_or_default();

        escape_html(&(first + letters.as_str()))
    };
    let body = if report.totals.views == 0 {
        r#"<section class="panel"><p class="empty">No views in this period.</p></section>"#.to_string()
    } else {
        let granularity = if period == Period::Months12 { Granularity::Month } else { Granularity::Day };

        [
            chart(&report.points, granularity),
            r#"<div class="lists">"#.to_string(),
            list("Pages", "Other pages", &report.pages, 1, page_name),
            list("Traffic sources", "Other sources", &report.sources, 1, |row| escape_html(&row.name)),
            list("Countries", "Other countries", &report.countries, 2, |row| escape_html(country_name(&row.name))),
            list("Devices", "Other devices", &report.devices, 3, device_name),
            "</div>".to_string(),
        ]
        .join("\n")
    };
    let likes = match report.likes {
        ..=0 => String::new(),
        likes => format!("<div><dt>Likes</dt><dd>{}</dd></div>", number(likes)),
    };

    document(
        StatusCode::OK,
        &format!("{name} statistics"),
        &format!(
            r#"<header>
<div><h1>{name} statistics</h1><p><a href="https://{domain}">{domain}</a></p></div>
<nav aria-label="Period">{tabs}</nav>
</header>
<dl class="totals">
<div><dt>Visitors</dt>{}</div>
<div><dt>Page views</dt><dd>{}</dd></div>
{likes}
</dl>
{body}
<footer>
<p>A person counts as one visitor each day. Days are in UTC. Updated {} UTC.</p>
<p>Each list names up to {MAX_ROWS} rows with at least {MIN_VIEWS} views. The rest is “Other”. Counted without cookies by <a href="https://pagepatrol.risanb.com">PagePatrol</a>.</p>
</footer>"#,
            visitor_stat(&report.totals),
            number(report.totals.views),
            time_name(report.made_at)
        ),
    )
}

fn message(status: StatusCode, title: &str, text: &str) -> Response {
    document(status, title, &format!("<h1>{title}</h1>\n<p>{text}</p>"))
}

fn document(status: StatusCode, title: &str, main: &str) -> Response {
    let headers = [
        (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        // Switching the page off works at once.
        (header::CACHE_CONTROL, "no-store"),
        (header::HeaderName::from_static("x-robots-tag"), "noindex"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "strict-origin-when-cross-origin"),
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
        ),
    ];
    let html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<title>{title}</title>
<style>
{STYLE}</style>
</head>
<body>
<main>
{main}
</main>
</body>
</html>"#
    );

    (status, headers, html).into_response()
}
