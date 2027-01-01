//! The reports of the dashboard: the big one, the details of one point of its chart, the comparison of sources, and
//! the visitors of the last minutes. docs/metrics.md says what each number means.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use axum::body::Body;
use axum::extract::State;
use axum::http::{Request, StatusCode};
use rusqlite::{Connection, Row};
use serde::Serialize;

use super::filters::{Filters, Scope, Subject};
use super::insights::{Insight, insights};
use super::sources::{CHANNEL_SQL, Channel, LABEL_SQL, source_views_sql, top_sources_sql};
use super::speed::{Speed, speed};
use super::text::short_text;
use super::time::{Dates, Granularity, MINUTE, Period, Window, iso, next_second, parse_iso, parse_offset, sql_time};
use super::{Answer, Problem};
use crate::app::{App, Shared};
use crate::http::{Query, json};

/// The most rows of the lists of pages.
pub const PAGE_LIST_LIMIT: usize = 50;
const LIVE_MS: i64 = 5 * MINUTE;

const READING_COUNTS: &str = "
  COUNT(CASE WHEN type = 'view' AND engaged_ms > 0 AND scroll_depth IS NOT NULL THEN 1 END) AS reading_views,
  COUNT(CASE WHEN type = 'view' AND engaged_ms >= 10000 AND scroll_depth >= 90 THEN 1 END) AS completed_reads";
const TAGGED_VIEW: &str = "(utm_source IS NOT NULL OR utm_medium IS NOT NULL OR utm_campaign IS NOT NULL)";

#[derive(Debug, Default, Serialize)]
pub struct Range {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Totals {
    pub visitors: i64,
    pub views: i64,
    pub likes: i64,
    pub bounce_rate: Option<f64>,
    pub avg_engaged_seconds: Option<f64>,
    pub avg_scroll_depth: Option<f64>,
    pub views_per_visitor: Option<f64>,
    /// Page views that did not come from another page of the same site: the base for the shares of sources.
    pub external_views: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct Summary {
    #[serde(flatten)]
    pub totals: Totals,
    pub pages: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct Point {
    pub bucket: String,
    pub visitors: i64,
    pub views: i64,
    pub likes: i64,
    pub bounce_rate: Option<f64>,
    pub avg_engaged_seconds: Option<f64>,
    pub views_per_visitor: Option<f64>,
}

#[derive(Debug, Default, Serialize)]
pub struct PointWithTop {
    #[serde(flatten)]
    pub point: Point,
    pub top_source: Option<TopSource>,
    pub top_page: Option<TopPage>,
}

#[derive(Debug, Default, Serialize)]
pub struct Series {
    pub granularity: Granularity,
    pub points: Vec<PointWithTop>,
    pub previous: Vec<Point>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct TopPage {
    pub slug: String,
    pub path: String,
    pub views: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct TopSource {
    pub name: String,
    pub channel: Channel,
    pub views: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct ReaderTotals {
    #[serde(flatten)]
    pub reading: Reading,
    pub transitions: i64,
    pub exits: i64,
    pub clicks: i64,
    pub button_clicks: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct Reading {
    pub reading_views: i64,
    pub completed_reads: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct PageRow {
    pub slug: String,
    pub path: String,
    pub views: i64,
    pub visitors: i64,
    pub timed_views: i64,
    pub avg_engaged_seconds: Option<f64>,
    pub scroll_views: i64,
    pub avg_scroll_depth: Option<f64>,
    pub likes: i64,
    pub previous_views: i64,
    /// Only in the list of all pages, and not in the one of entry pages.
    #[serde(flatten)]
    pub reading: Option<Reading>,
}

#[derive(Debug, Serialize)]
pub struct Journey {
    pub path: String,
    pub next_path: String,
    pub transitions: i64,
}

#[derive(Debug, Serialize)]
pub struct Exit {
    pub path: String,
    pub exits: i64,
    pub eligible_views: i64,
}

#[derive(Debug, Serialize)]
pub struct Outbound {
    pub slug: String,
    pub destination: String,
    pub clicks: i64,
}

/// Clicks on a button that the owner named. A visitor counts once a day for each button.
#[derive(Debug, Serialize)]
pub struct Button {
    pub name: String,
    pub clicks: i64,
    pub visitors: i64,
}

#[derive(Debug, Serialize)]
pub struct Missing {
    pub path: String,
    pub source: Option<String>,
    pub hits: i64,
}

#[derive(Debug, Serialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub domain: String,
    pub views: i64,
    pub visitors: i64,
    pub previous_views: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct ChannelRow {
    pub channel: Channel,
    pub views: i64,
    pub visitors: i64,
    pub timed_views: i64,
    pub avg_engaged_seconds: Option<f64>,
    pub previous_views: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct Referrer {
    pub name: String,
    pub channel: Channel,
    pub views: i64,
    pub previous_views: i64,
}

/// Views in one hour of the week. Monday is 0.
#[derive(Debug, Default, Serialize)]
pub struct HourRow {
    pub day: usize,
    pub hour: usize,
    pub views: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct Bins<T> {
    pub bins: Vec<T>,
    pub total: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct EngagementBin {
    pub label: &'static str,
    pub min_seconds: i64,
    pub max_seconds: Option<i64>,
    pub views: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct ScrollBin {
    pub label: &'static str,
    pub min_depth: i64,
    pub max_depth: Option<i64>,
    pub views: i64,
}

#[derive(Debug, Serialize)]
pub struct Campaign {
    pub source: Option<String>,
    pub medium: Option<String>,
    pub campaign: Option<String>,
    pub views: i64,
    pub previous_views: i64,
}

#[derive(Debug, Serialize)]
pub struct Country {
    pub code: String,
    pub views: i64,
}

#[derive(Debug, Serialize)]
pub struct City {
    pub city: String,
    pub country: String,
    pub views: i64,
}

#[derive(Debug, Serialize)]
pub struct Named {
    pub name: String,
    pub views: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct Device {
    pub name: String,
    pub views: i64,
    pub timed_views: i64,
    pub avg_engaged_seconds: Option<f64>,
}

#[derive(Debug, Default, Serialize)]
pub struct Breakdown {
    pub site: String,
    pub period: Period,
    pub page: Option<String>,
    pub range: Range,
    pub back: i64,
    pub previous_range: Option<Range>,
    pub generated_at: String,
    pub ongoing: bool,
    pub tz_offset: i64,
    pub summary: Summary,
    pub previous: Totals,
    pub series: Series,
    pub pages: Vec<PageRow>,
    pub visitor_views: i64,
    pub journeys: Vec<Journey>,
    pub exits: Vec<Exit>,
    pub outbound: Vec<Outbound>,
    pub buttons: Vec<Button>,
    /// Visits to the site's 404 page. Empty, and `missing_hits` is null, with a page or a filter.
    pub missing: Vec<Missing>,
    pub missing_hits: Option<i64>,
    pub reader_totals: ReaderTotals,
    /// Every site in a report over all of them, and null in the report of one.
    pub projects: Option<Vec<Project>>,
    pub entry_pages: Vec<PageRow>,
    pub channels: Vec<ChannelRow>,
    pub referrers: Vec<Referrer>,
    pub hours: Vec<HourRow>,
    pub engagement: Bins<EngagementBin>,
    pub scroll: Bins<ScrollBin>,
    pub campaigns: Vec<Campaign>,
    pub countries: Vec<Country>,
    pub cities: Vec<City>,
    pub browsers: Vec<Named>,
    pub operating_systems: Vec<Named>,
    pub devices: Vec<Device>,
    pub insights: Vec<Insight>,
}

/// One point of the chart.
#[derive(Debug, Serialize)]
pub struct BucketDetails {
    pub views: i64,
    pub pages: Vec<TopPage>,
    pub sources: Vec<TopSource>,
}

#[derive(Debug, Serialize)]
pub struct SourceQuality {
    pub name: Option<String>,
    pub detail: Option<&'static str>,
    pub views: i64,
    pub visitors: i64,
    pub bounced: i64,
    #[serde(flatten)]
    pub reading: Reading,
    pub scroll_views: i64,
    pub avg_scroll_depth: Option<f64>,
    /// Only for campaigns.
    #[serde(flatten)]
    pub tags: Option<Tags>,
}

#[derive(Debug, Serialize)]
pub struct Tags {
    pub medium: Option<String>,
    pub campaign: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum QualityGroup {
    Channels,
    Referrers,
    Campaigns,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum Report {
    Breakdown(Box<Breakdown>),
    Bucket(BucketDetails),
    Quality(Vec<SourceQuality>),
    Speed(Speed),
}

/// The report for the query of `/dashboard/api/breakdown`: with `bucket` the details of one point of the chart, with
/// `quality` the comparison of sources, with `speed` how fast the pages were.
pub async fn report(app: &App, query: &Query) -> Result<Report, Problem> {
    if short_text(query.get("site").unwrap_or_default(), 253).is_empty() {
        return Err(Problem::wrong("Missing site"));
    }

    let period = Period::parse(query.get("period")).ok_or_else(|| Problem::wrong("Unknown period"))?;
    let offset = parse_offset(query.get("tz")).ok_or_else(|| Problem::wrong("Unknown time zone"))?;
    let bucket = query.get("bucket");
    let clock = app.now();
    // Details of a report that is already on the screen use the time of that report.
    let now = match query.get("asOf") {
        None => clock,
        Some(as_of) => parse_iso(as_of)
            .filter(|at| {
                (0..=clock).contains(at)
                    && [bucket, query.get("quality"), query.get("speed")].iter().any(Option::is_some)
            })
            .ok_or_else(|| Problem::wrong("Invalid report timestamp"))?,
    };
    let dates = match period {
        Period::Custom => {
            let date = |name| query.get(name).unwrap_or_default();

            Some(Dates::parse(date("from"), date("to"), now, offset).map_err(Problem::wrong)?)
        }
        _ => None,
    };
    let back = Some(query.get("back").unwrap_or("0"))
        .filter(|back| (1..=5).contains(&back.len()) && back.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|back| back.parse().ok())
        .filter(|back| *back <= period.max_back(now, offset))
        .ok_or_else(|| Problem::wrong("Invalid period offset"))?;
    let window = Window::new(period, now, offset, dates, back);
    let filters = Filters::parse(query, Subject::is_all(query))?;
    let quality = match (query.get("quality"), bucket) {
        (None, _) => None,
        (Some("channels"), None) => Some(QualityGroup::Channels),
        (Some("referrers"), None) => Some(QualityGroup::Referrers),
        (Some("campaigns"), None) => Some(QualityGroup::Campaigns),
        _ => return Err(Problem::wrong("Invalid traffic quality request")),
    };
    let is_speed = query.get("speed").is_some();

    if is_speed && (quality.is_some() || bucket.is_some()) {
        return Err(Problem::wrong("Invalid speed request"));
    }

    let subject = Subject::find(app, query)?;
    let bounds = match bucket {
        None => None,
        Some(bucket) => Some(window.bucket(bucket).ok_or_else(|| {
            Problem::wrong("This interval is outside the current report. Refresh the report and select a point again.")
        })?),
    };
    let read = move |connection: &Connection| {
        let page = subject.page(connection, &window)?;
        let (from, end) = bounds.unwrap_or((window.from, window.current_limit));
        let previous = [window.previous_from, window.previous_limit];
        let mut scope = Scope::new(connection, &subject, &filters, page.clone(), [from, end], previous);

        if let Some(group) = quality {
            return source_quality(&scope, group).map(Report::Quality);
        }

        if is_speed {
            return speed(&scope, period != Period::All).map(Report::Speed);
        }

        if bounds.is_some() {
            return bucket_details(&scope).map(Report::Bucket);
        }

        // A view exactly 30 minutes before the end of a past period still misses the last second of what followed.
        scope.set_extra(sql_time(now.min(window.end - 1) - 30 * MINUTE));

        let mut report = Breakdown {
            site: subject.site.clone(),
            period,
            page,
            range: Range { from: iso(window.from), to: iso(now.min(window.end)) },
            back,
            previous_range: (period != Period::All)
                .then(|| Range { from: iso(window.previous_from), to: iso(window.previous_end) }),
            generated_at: iso(now),
            ongoing: period == Period::All || now < window.end,
            tz_offset: offset,
            ..Breakdown::default()
        };

        fill(&mut report, &scope, &window, filters.has_tag())?;

        if subject.is_all {
            report.projects = Some(projects(&scope)?);
        }

        report.insights = insights(&report, &previous_top_pages(&scope)?);

        Ok(Report::Breakdown(Box::new(report)))
    };

    Ok(app.db.report(read).await?)
}

/// Visitors with a page view in the last five minutes, under the same filters as the report.
pub async fn live(app: &App, query: &Query) -> Result<i64, Problem> {
    let filters = Filters::parse(query, Subject::is_all(query))?;
    let subject = Subject::find(app, query)?;
    let now = app.now();
    let read = move |connection: &Connection| {
        let page = subject.page(connection, &Window::new(Period::Days30, now, 0, None, 0))?;
        let times = [now - LIVE_MS, next_second(now)];
        let scope = Scope::new(connection, &subject, &filters, page, times, times);
        let Scope { events, of_site, of_page, filter, .. } = &scope;
        let sql = format!(
            "SELECT COUNT(DISTINCT visitor_hash) FROM {events}
            WHERE {of_site} AND created_at >= ?2 AND created_at < ?3 AND type = 'view'{of_page}{filter}"
        );

        scope.one(false, &sql, |row| row.get(0))
    };

    Ok(app.db.report(read).await?)
}

pub async fn show(State(app): State<Shared>, request: Request<Body>) -> Answer {
    Ok(json(StatusCode::OK, &report(&app, &Query::of(&request)).await?))
}

pub async fn show_live(State(app): State<Shared>, request: Request<Body>) -> Answer {
    Ok(json(StatusCode::OK, &serde_json::json!({ "live": live(&app, &Query::of(&request)).await? })))
}

fn seconds(row: &Row, column: &str) -> rusqlite::Result<Option<f64>> {
    Ok(row.get::<_, Option<f64>>(column)?.map(|ms| ms / 1000.0))
}

fn ratio(part: i64, whole: i64) -> Option<f64> {
    (whole > 0).then_some(part as f64 / whole as f64)
}

fn fill(report: &mut Breakdown, scope: &Scope, window: &Window, has_tag: bool) -> rusqlite::Result<()> {
    let Scope { events, of_site, of_page, of_type, filter, listed, .. } = scope;
    let is_filtered = scope.has_page() || !filter.is_empty();
    let in_window = format!("{of_site} AND created_at >= ?2 AND created_at < ?3");
    let before = format!("{of_site} AND created_at >= ?4 AND created_at < ?5 AND type = 'view'{of_page}{filter}");
    // The page and the filters choose the visitors.
    let chosen = format!("{in_window}{of_page}{filter}");
    let counted = format!("{chosen}{of_type}");
    let views = format!("{chosen} AND type = 'view'");
    // `report.tz_offset` is a number, so it is safe in the SQL text.
    let local = format!("'{:+} minutes'", report.tz_offset);

    let totals_sql = format!(
        "SELECT
      COUNT(CASE WHEN type = 'view' THEN 1 END) AS views,
      COUNT(CASE WHEN type = 'view' AND visitor_hash IS NOT NULL THEN 1 END) AS hashed_views,
      COUNT(CASE WHEN type = 'view' AND source_group <> 'internal' THEN 1 END) AS external_views,
      COALESCE(SUM(CASE WHEN type = 'like' THEN value ELSE 0 END), 0) AS likes,
      AVG(CASE WHEN type = 'view' AND engaged_ms > 0 THEN engaged_ms END) AS avg_engaged_ms,
      AVG(CASE WHEN type = 'view' AND scroll_depth IS NOT NULL THEN scroll_depth END) AS avg_scroll_depth,
      COUNT(DISTINCT CASE WHEN type = 'view' THEN slug END) AS pages
    FROM {events} WHERE {counted}"
    );
    // A bounce is a visitor with one view on the whole site, also in the report of a page or a source.
    let of_chosen_visitors = if is_filtered {
        format!(
            " AND visitor_hash IN (SELECT DISTINCT visitor_hash FROM {events} WHERE {views} AND visitor_hash IS NOT NULL)"
        )
    } else {
        String::new()
    };
    // The totals, the views with a visitor hash, and the number of pages.
    let totals = |previous: bool, visitors: i64, bounced: i64| {
        scope.one(previous, &totals_sql, |row| {
            // Rows from before version 1 have no visitor hash, so only the hashed views are divided.
            let hashed_views = row.get("hashed_views")?;
            let totals = Totals {
                visitors,
                views: row.get("views")?,
                likes: row.get("likes")?,
                bounce_rate: ratio(bounced, visitors),
                avg_engaged_seconds: seconds(row, "avg_engaged_ms")?,
                avg_scroll_depth: row.get("avg_scroll_depth")?,
                views_per_visitor: ratio(hashed_views, visitors),
                external_views: row.get("external_views")?,
            };

            Ok((totals, hashed_views, row.get("pages")?))
        })
    };
    let format = window.granularity.sql_format();
    let bucket = format!("strftime('{format}', created_at, {local})");
    let series_sql = format!(
        "SELECT {bucket} AS bucket,
      COUNT(CASE WHEN type = 'view' THEN 1 END) AS views,
      COUNT(DISTINCT CASE WHEN type = 'view' THEN visitor_hash END) AS visitors,
      COUNT(CASE WHEN type = 'view' AND visitor_hash IS NOT NULL THEN 1 END) AS hashed_views,
      COALESCE(SUM(CASE WHEN type = 'like' THEN value ELSE 0 END), 0) AS likes,
      AVG(CASE WHEN type = 'view' AND engaged_ms > 0 THEN engaged_ms END) AS avg_engaged_ms
    FROM {events} WHERE {counted}
    GROUP BY bucket"
    );
    // A visitor counts in the bucket of their first view that was chosen, so a visit over two buckets is no bounce
    // in both.
    let first_view = match format!("{of_page}{filter}").strip_prefix(" AND ") {
        Some(conditions) => format!("MIN(CASE WHEN {conditions} THEN created_at END)"),
        None => "MIN(created_at)".to_string(),
    };
    let bounce_sql = format!(
        "SELECT bucket, COUNT(*) AS visitors, COUNT(CASE WHEN n = 1 THEN 1 END) AS bounced
    FROM (
      SELECT strftime('{format}', {first_view}, {local}) AS bucket, visitor_hash, COUNT(*) AS n FROM {events}
      WHERE {in_window} AND type = 'view' AND visitor_hash IS NOT NULL{of_chosen_visitors}
      GROUP BY visitor_hash
    )
    GROUP BY bucket"
    );
    let series = |previous: bool, buckets: &[i64]| {
        let mut points: Vec<Point> = buckets
            .iter()
            .map(|start| Point { bucket: window.granularity.label(*start), ..Point::default() })
            .collect();

        scope.each(previous, &series_sql, |row| {
            if let Some(index) = position(&points, row, |point| &point.bucket)? {
                let visitors = row.get("visitors")?;

                points[index].visitors = visitors;
                points[index].views = row.get("views")?;
                points[index].likes = row.get("likes")?;
                points[index].avg_engaged_seconds = seconds(row, "avg_engaged_ms")?;
                points[index].views_per_visitor = ratio(row.get("hashed_views")?, visitors);
            }

            Ok(())
        })?;

        // Each visitor is in one bucket, so together they are the visitors of the whole period.
        let (mut visitors, mut bounced) = (0, 0);

        scope.each(previous, &bounce_sql, |row| {
            let (of_bucket, bounced_of_bucket): (i64, i64) = (row.get(1)?, row.get(2)?);

            visitors += of_bucket;
            bounced += bounced_of_bucket;

            if let Some(index) = position(&points, row, |point| &point.bucket)? {
                points[index].bounce_rate = ratio(bounced_of_bucket, of_bucket);
            }

            Ok(())
        })?;

        Ok::<_, rusqlite::Error>((points, visitors, bounced))
    };
    let (mut current, visitors, bounced) = series(false, &window.buckets)?;
    let (previous_points, previous_visitors, previous_bounced) = series(true, &window.previous_buckets)?;
    let (summary, hashed_views, pages) = totals(false, visitors, bounced)?;

    report.summary = Summary { totals: summary, pages };
    report.visitor_views = hashed_views;
    report.previous = totals(true, previous_visitors, previous_bounced)?.0;

    // All time begins with the first month that has something to show.
    if report.period == Period::All {
        let first = current.iter().position(|point| point.views > 0 || point.likes > 0);

        current.drain(..first.unwrap_or(current.len() - 1));
    }

    let mut points: Vec<PointWithTop> =
        current.into_iter().map(|point| PointWithTop { point, ..PointWithTop::default() }).collect();

    scope.each(false, &top_sources_sql(&format!("{events} WHERE {views}{listed}"), 1, &bucket), |row| {
        if let Some(index) = position(&points, row, |point| &point.point.bucket)? {
            points[index].top_source = Some(TopSource { name: row.get(1)?, channel: row.get(2)?, views: row.get(3)? });
        }

        Ok(())
    })?;

    let top_pages_sql = format!(
        "SELECT bucket, slug, path, views FROM (
        SELECT bucket, slug, path, views,
          ROW_NUMBER() OVER (PARTITION BY bucket ORDER BY views DESC, slug ASC) AS page_rank
        FROM (
          SELECT {bucket} AS bucket, slug, MAX(path) AS path, COUNT(*) AS views
          FROM {events} WHERE {views}
          GROUP BY bucket, slug
        )
      ) WHERE page_rank = 1"
    );

    scope.each(false, &top_pages_sql, |row| {
        if let Some(index) = position(&points, row, |point| &point.point.bucket)? {
            points[index].top_page = Some(TopPage { slug: row.get(1)?, path: row.get(2)?, views: row.get(3)? });
        }

        Ok(())
    })?;

    report.series = Series { granularity: window.granularity, points, previous: previous_points };

    // All steps of a visitor are put in order before the filters apply. Otherwise a page that is filtered out would
    // make a step that nobody took, or an exit. The window totals include the groups after the first 50.
    let navigation_sql = format!(
        "WITH steps AS (
        SELECT path, slug, created_at, ({chosen}) AS relevant,
          LEAD(slug) OVER visitor AS next_slug, LEAD(path) OVER visitor AS next_path,
          COALESCE(LEAD(created_at) OVER visitor <= datetime(created_at, '+30 minutes'), 0) AS goes_on
        FROM {events} WHERE {in_window} AND type = 'view' AND visitor_hash IS NOT NULL
        WINDOW visitor AS (PARTITION BY visitor_hash, date(created_at) ORDER BY created_at, id)
      ), journeys AS (
        SELECT path, next_path, COUNT(*) AS n, NULL AS eligible_views, SUM(COUNT(*)) OVER () AS total
        FROM steps
        WHERE relevant AND goes_on AND next_slug <> slug AND next_slug IS NOT ?7
        GROUP BY path, next_path ORDER BY n DESC, path, next_path LIMIT {PAGE_LIST_LIMIT}
      ), exits AS (
        SELECT path, NULL AS next_path, n, eligible_views, SUM(n) OVER () AS total
        FROM (
          SELECT path, COUNT(*) AS eligible_views, SUM(NOT goes_on) AS n
          FROM steps WHERE relevant AND created_at <= ?8 AND time(created_at) < '23:30:00'
          GROUP BY path
        ) WHERE n > 0 ORDER BY n DESC, path LIMIT {PAGE_LIST_LIMIT}
      )
      SELECT * FROM journeys UNION ALL SELECT * FROM exits"
    );

    scope.each(false, &navigation_sql, |row| {
        let (path, count, total) = (row.get(0)?, row.get(2)?, row.get(4)?);

        if let Some(next_path) = row.get(1)? {
            report.journeys.push(Journey { path, next_path, transitions: count });
            report.reader_totals.transitions = total;
        } else {
            report.exits.push(Exit { path, exits: count, eligible_views: row.get(3)? });
            report.reader_totals.exits = total;
        }

        Ok(())
    })?;

    // Outbound clicks are stored without the tags of the view.
    if !has_tag {
        let sql = format!(
            "SELECT slug, path, COUNT(*) AS clicks, SUM(COUNT(*)) OVER () AS total FROM {events}
      WHERE {chosen} AND type = 'outbound'
      GROUP BY slug, path ORDER BY clicks DESC, slug, path LIMIT {PAGE_LIST_LIMIT}"
        );

        report.outbound = scope.rows(false, &sql, |row| {
            report.reader_totals.clicks = row.get(3)?;

            Ok(Outbound { slug: row.get(0)?, destination: row.get(1)?, clicks: row.get(2)? })
        })?;
    }

    let buttons_sql = format!(
        "SELECT path, COUNT(*) AS clicks, COUNT(DISTINCT visitor_hash) AS visitors, SUM(COUNT(*)) OVER () AS total
      FROM {events} WHERE {chosen} AND type = 'click'
      GROUP BY path ORDER BY clicks DESC, path LIMIT {PAGE_LIST_LIMIT}"
    );

    report.buttons = scope.rows(false, &buttons_sql, |row| {
        report.reader_totals.button_clicks = row.get(3)?;

        Ok(Button { name: row.get(0)?, clicks: row.get(1)?, visitors: row.get(2)? })
    })?;

    // Missing pages are stored without a device, a country or a slug, so no filter can apply. They were reached from
    // a page of the site itself, which is shown as it is, from a website, or from somewhere unknown.
    if !is_filtered {
        let sql = format!(
            "SELECT path, CASE
          WHEN referrer IN ('direct', 'other', 'internal') THEN NULL
          WHEN instr(referrer, '/') THEN referrer
          ELSE {LABEL_SQL}
        END AS source, COUNT(*) AS hits, SUM(COUNT(*)) OVER () AS total FROM {events}
        WHERE {in_window} AND type = 'missing'
        GROUP BY 1, 2 ORDER BY hits DESC, path, source LIMIT {PAGE_LIST_LIMIT}"
        );
        let mut hits = 0;

        report.missing = scope.rows(false, &sql, |row| {
            hits = row.get(3)?;

            Ok(Missing { path: row.get(0)?, source: row.get(1)?, hits: row.get(2)? })
        })?;
        report.missing_hits = Some(hits);
    }

    let page_row = |row: &Row, reading: Option<Reading>| {
        Ok::<_, rusqlite::Error>(PageRow {
            slug: row.get("slug")?,
            path: row.get("path")?,
            views: row.get("views")?,
            visitors: row.get("visitors")?,
            timed_views: row.get("timed_views")?,
            avg_engaged_seconds: seconds(row, "avg_engaged_ms")?,
            scroll_views: row.get("scroll_views")?,
            avg_scroll_depth: row.get("avg_scroll_depth")?,
            likes: row.get("likes")?,
            previous_views: row.get("previous_views")?,
            reading,
        })
    };
    let pages_sql = |rows: &str, before: &str| {
        format!(
            "SELECT cur.*, COALESCE(prev.views, 0) AS previous_views
      FROM (
        SELECT slug, MAX(path) AS path,
          COUNT(CASE WHEN type = 'view' THEN 1 END) AS views,
          COUNT(DISTINCT CASE WHEN type = 'view' THEN visitor_hash END) AS visitors,
          COUNT(CASE WHEN type = 'view' AND engaged_ms > 0 THEN 1 END) AS timed_views,
          AVG(CASE WHEN type = 'view' AND engaged_ms > 0 THEN engaged_ms END) AS avg_engaged_ms,
          COUNT(CASE WHEN type = 'view' AND scroll_depth IS NOT NULL THEN 1 END) AS scroll_views,
          AVG(CASE WHEN type = 'view' AND scroll_depth IS NOT NULL THEN scroll_depth END) AS avg_scroll_depth,
          {READING_COUNTS},
          COALESCE(SUM(CASE WHEN type = 'like' THEN value ELSE 0 END), 0) AS likes
        FROM {events} WHERE {rows}
        GROUP BY slug ORDER BY views DESC, slug ASC LIMIT {PAGE_LIST_LIMIT}
      ) AS cur
      LEFT JOIN (
        SELECT slug, COUNT(*) AS views FROM {events} WHERE {before} GROUP BY slug
      ) AS prev ON prev.slug = cur.slug
      ORDER BY cur.views DESC, cur.slug ASC"
        )
    };
    let outside = " AND source_group <> 'internal'";

    report.pages = scope.rows(false, &pages_sql(&counted, &before), |row| page_row(row, Some(reading(row)?)))?;
    report.entry_pages =
        scope.rows(false, &pages_sql(&format!("{views}{outside}"), &format!("{before}{outside}")), |row| {
            page_row(row, None)
        })?;

    let channels_sql = format!(
        "SELECT cur.*, COALESCE(prev.views, 0) AS previous_views
      FROM (
        SELECT {CHANNEL_SQL} AS channel, COUNT(*) AS views,
          COUNT(DISTINCT visitor_hash) AS visitors,
          COUNT(CASE WHEN engaged_ms > 0 THEN 1 END) AS timed_views,
          AVG(CASE WHEN engaged_ms > 0 THEN engaged_ms END) AS avg_engaged_ms
        FROM {events} WHERE {views}{listed}
        GROUP BY channel
      ) AS cur
      LEFT JOIN (
        SELECT {CHANNEL_SQL} AS channel, COUNT(*) AS views
        FROM {events} WHERE {before}{listed}
        GROUP BY channel
      ) AS prev ON prev.channel = cur.channel
      ORDER BY cur.views DESC, cur.channel ASC"
    );

    report.channels = scope.rows(false, &channels_sql, |row| {
        Ok(ChannelRow {
            channel: row.get(0)?,
            views: row.get(1)?,
            visitors: row.get(2)?,
            timed_views: row.get(3)?,
            avg_engaged_seconds: seconds(row, "avg_engaged_ms")?,
            previous_views: row.get(5)?,
        })
    })?;

    let from_websites = |rows: &str| {
        source_views_sql(&format!("{events} WHERE {rows} AND source_group NOT IN ('internal', 'direct')"), "NULL")
    };
    let referrers_sql = format!(
        "SELECT cur.name, cur.channel, cur.views, COALESCE(prev.views, 0) AS previous_views
      FROM (
        {} ORDER BY views DESC, name COLLATE NOCASE, channel LIMIT 20
      ) AS cur
      LEFT JOIN ({}) AS prev ON prev.name = cur.name AND prev.channel = cur.channel
      ORDER BY cur.views DESC, cur.name COLLATE NOCASE, cur.channel",
        from_websites(&views),
        from_websites(&before)
    );

    report.referrers = scope.rows(false, &referrers_sql, |row| {
        Ok(Referrer { name: row.get(0)?, channel: row.get(1)?, views: row.get(2)?, previous_views: row.get(3)? })
    })?;

    fill_audience(report, scope, &views)?;

    let campaigns_sql = format!(
        "SELECT cur.*, COALESCE(prev.views, 0) AS previous_views
      FROM (
        SELECT utm_source AS source, utm_medium AS medium, utm_campaign AS campaign, COUNT(*) AS views
        FROM {events} WHERE {views} AND {TAGGED_VIEW}
        GROUP BY utm_source, utm_medium, utm_campaign ORDER BY views DESC, source ASC LIMIT 10
      ) AS cur
      LEFT JOIN (
        SELECT utm_source, utm_medium, utm_campaign, COUNT(*) AS views
        FROM {events} WHERE {before} AND {TAGGED_VIEW}
        GROUP BY utm_source, utm_medium, utm_campaign
      ) AS prev ON prev.utm_source IS cur.source AND prev.utm_medium IS cur.medium AND prev.utm_campaign IS cur.campaign
      ORDER BY cur.views DESC, cur.source ASC"
    );

    report.campaigns = scope.rows(false, &campaigns_sql, |row| {
        Ok(Campaign {
            source: row.get(0)?,
            medium: row.get(1)?,
            campaign: row.get(2)?,
            views: row.get(3)?,
            previous_views: row.get(4)?,
        })
    })?;

    Ok(())
}

/// Where the point is for the first column of a row. The labels are in order.
fn position<T>(points: &[T], row: &Row, label: impl Fn(&T) -> &String) -> rusqlite::Result<Option<usize>> {
    let bucket = row.get_ref(0)?.as_str_or_null()?.unwrap_or_default();

    Ok(points.binary_search_by(|point| label(point).as_str().cmp(bucket)).ok())
}

fn reading(row: &Row) -> rusqlite::Result<Reading> {
    Ok(Reading { reading_views: row.get("reading_views")?, completed_reads: row.get("completed_reads")? })
}

/// What is counted for one name of a list, such as a browser.
#[derive(Default)]
struct Tally {
    views: i64,
    timed_views: i64,
    engaged_ms: i64,
}

impl Tally {
    fn add(&mut self, engaged_ms: Option<i64>) {
        self.views += 1;

        if let Some(ms) = engaged_ms {
            self.timed_views += 1;
            self.engaged_ms += ms;
        }
    }
}

/// The entry of a name, which is new at its first view.
fn of_name<'a, T: Default>(names: &'a mut BTreeMap<String, T>, name: Option<&str>) -> &'a mut T {
    let name = name.unwrap_or("Unknown");

    if !names.contains_key(name) {
        names.insert(name.to_string(), T::default());
    }

    names.get_mut(name).expect("it was just added")
}

/// The names with the most views. Equal ones stay in the order of the names.
fn most_viewed<T>(rows: impl Iterator<Item = T>, views: impl Fn(&T) -> i64, limit: usize) -> Vec<T> {
    let mut rows: Vec<T> = rows.collect();

    rows.sort_by_key(|row| Reverse(views(row)));
    rows.truncate(limit);

    rows
}

/// The lists with few different names, and the counts with fixed steps, from one pass over the views. In SQL, each list
/// would sort all rows again.
fn fill_audience(report: &mut Breakdown, scope: &Scope, views: &str) -> rusqlite::Result<()> {
    const ENGAGEMENT: [(&str, i64, Option<i64>); 6] = [
        ("Under 10s", 0, Some(10)),
        ("10–30s", 10, Some(30)),
        ("30s–1m", 30, Some(60)),
        ("1–3m", 60, Some(180)),
        ("3–10m", 180, Some(600)),
        ("10m+", 600, None),
    ];
    const SCROLL: [(&str, i64, Option<i64>); 4] =
        [("Under 25%", 0, Some(25)), ("25–50%", 25, Some(50)), ("50–75%", 50, Some(75)), ("75–100%", 75, None)];

    let mut hours = [[0; 24]; 7];
    let mut engagement =
        ENGAGEMENT.map(|(label, min_seconds, max_seconds)| EngagementBin { label, min_seconds, max_seconds, views: 0 });
    let mut scroll = SCROLL.map(|(label, min_depth, max_depth)| ScrollBin { label, min_depth, max_depth, views: 0 });
    let mut reading = Reading::default();
    // The cities of each country.
    let mut places: BTreeMap<String, BTreeMap<String, Tally>> = BTreeMap::new();
    let mut browsers: BTreeMap<String, Tally> = BTreeMap::new();
    let mut systems: BTreeMap<String, Tally> = BTreeMap::new();
    let mut devices: BTreeMap<String, Tally> = BTreeMap::new();
    let offset = report.tz_offset;
    let sql = format!(
        "SELECT unixepoch(created_at), engaged_ms, scroll_depth, country, city, browser, os, device
      FROM {} WHERE {views}",
        scope.events
    );

    scope.each(false, &sql, |row| {
        let local = row.get::<_, i64>(0)?.div_euclid(60) + offset;
        let engaged_ms = row.get::<_, Option<i64>>(1)?.filter(|ms| *ms > 0);
        let depth: Option<i64> = row.get(2)?;
        let name = |column: usize| row.get_ref(column)?.as_str_or_null().map_err(rusqlite::Error::from);

        // 1 January 1970 was a Thursday, and Monday is 0.
        hours[(local.div_euclid(1440) + 3).rem_euclid(7) as usize][(local.rem_euclid(1440) / 60) as usize] += 1;

        if let Some(ms) = engaged_ms
            && let Some(bin) = engagement.iter_mut().find(|bin| bin.max_seconds.is_none_or(|max| ms < max * 1000))
        {
            bin.views += 1;
        }

        if let Some(depth) = depth
            && let Some(bin) = scroll.iter_mut().find(|bin| bin.max_depth.is_none_or(|max| depth < max))
        {
            bin.views += 1;
        }

        if let (Some(ms), Some(depth)) = (engaged_ms, depth) {
            reading.reading_views += 1;
            reading.completed_reads += i64::from(ms >= 10_000 && depth >= 90);
        }

        of_name(of_name(&mut places, name(3)?), name(4)?).add(engaged_ms);
        of_name(&mut browsers, name(5)?).add(engaged_ms);
        of_name(&mut systems, name(6)?).add(engaged_ms);
        of_name(&mut devices, name(7)?).add(engaged_ms);

        Ok(())
    })?;

    for (day, hours) in hours.into_iter().enumerate() {
        let hours = hours.into_iter().enumerate().filter(|(_, views)| *views > 0);

        report.hours.extend(hours.map(|(hour, views)| HourRow { day, hour, views }));
    }

    report.engagement = Bins { total: engagement.iter().map(|bin| bin.views).sum(), bins: engagement.into() };
    report.scroll = Bins { total: scroll.iter().map(|bin| bin.views).sum(), bins: scroll.into() };
    report.reader_totals.reading = reading;

    let countries = places
        .iter()
        .map(|(code, cities)| Country { code: code.clone(), views: cities.values().map(|tally| tally.views).sum() });

    report.countries = most_viewed(countries, |country| country.views, usize::MAX);

    let mut cities: Vec<City> = places
        .into_iter()
        .flat_map(|(country, cities)| {
            cities.into_iter().map(move |(city, tally)| City { city, country: country.clone(), views: tally.views })
        })
        .collect();

    cities.sort_by(|a, b| a.city.cmp(&b.city));
    report.cities = most_viewed(cities.into_iter(), |city| city.views, 50);

    let named = |names: BTreeMap<String, Tally>| {
        most_viewed(names.into_iter().map(|(name, tally)| Named { name, views: tally.views }), |row| row.views, 10)
    };

    report.browsers = named(browsers);
    report.operating_systems = named(systems);

    let devices = devices.into_iter().map(|(name, tally)| Device {
        name,
        views: tally.views,
        timed_views: tally.timed_views,
        avg_engaged_seconds: ratio(tally.engaged_ms, tally.timed_views).map(|ms| ms / 1000.0),
    });

    report.devices = most_viewed(devices, |device| device.views, 10);

    Ok(())
}

fn projects(scope: &Scope) -> rusqlite::Result<Vec<Project>> {
    let Scope { events, of_site, of_page, filter, .. } = scope;
    let views = format!("type = 'view'{of_page}{filter}");
    let sql = format!(
        "SELECT s.id, s.name, s.domain, COALESCE(cur.views, 0) AS views, COALESCE(cur.visitors, 0) AS visitors,
      COALESCE(prev.views, 0) AS previous_views
    FROM sites AS s
    LEFT JOIN (
      SELECT site, COUNT(*) AS views, COUNT(DISTINCT visitor_hash) AS visitors
      FROM {events} WHERE {of_site} AND created_at >= ?2 AND created_at < ?3 AND {views} GROUP BY site
    ) AS cur ON cur.site = s.id
    LEFT JOIN (
      SELECT site, COUNT(*) AS views FROM {events}
      WHERE {of_site} AND created_at >= ?4 AND created_at < ?5 AND {views} GROUP BY site
    ) AS prev ON prev.site = s.id
    WHERE s.removed_at IS NULL
    ORDER BY 4 DESC, s.domain ASC"
    );

    scope.rows(false, &sql, |row| {
        Ok(Project {
            id: row.get(0)?,
            name: row.get(1)?,
            domain: row.get(2)?,
            views: row.get(3)?,
            visitors: row.get(4)?,
            previous_views: row.get(5)?,
        })
    })
}

/// For the note about a page that loses readers. The report of one page has no such note.
fn previous_top_pages(scope: &Scope) -> rusqlite::Result<Vec<TopPage>> {
    if scope.has_page() {
        return Ok(Vec::new());
    }

    top_pages(scope, true, 20).map(|(pages, _)| pages)
}

/// The pages with the most views, and the views of all pages.
fn top_pages(scope: &Scope, previous: bool, limit: usize) -> rusqlite::Result<(Vec<TopPage>, i64)> {
    let Scope { events, of_site, of_page, filter, .. } = scope;
    let mut total = 0;
    let sql = format!(
        "SELECT slug, MAX(path) AS path, COUNT(*) AS views, SUM(COUNT(*)) OVER () AS total
      FROM {events} WHERE {of_site} AND created_at >= ?2 AND created_at < ?3 AND type = 'view'{of_page}{filter}
      GROUP BY slug ORDER BY views DESC, slug ASC LIMIT {limit}"
    );
    let pages = scope.rows(previous, &sql, |row| {
        total = row.get(3)?;

        Ok(TopPage { slug: row.get(0)?, path: row.get(1)?, views: row.get(2)? })
    })?;

    Ok((pages, total))
}

fn bucket_details(scope: &Scope) -> rusqlite::Result<BucketDetails> {
    let Scope { events, of_site, of_page, filter, listed, .. } = scope;
    let (pages, views) = top_pages(scope, false, 5)?;
    let rows = format!(
        "{events} WHERE {of_site} AND created_at >= ?2 AND created_at < ?3 AND type = 'view'{of_page}{filter}{listed}"
    );
    let sources = scope.rows(false, &top_sources_sql(&rows, 5, "NULL"), |row| {
        Ok(TopSource { name: row.get(1)?, channel: row.get(2)?, views: row.get(3)? })
    })?;

    Ok(BucketDetails { views, pages, sources })
}

/// How well the readers of each source read.
fn source_quality(scope: &Scope, group: QualityGroup) -> rusqlite::Result<Vec<SourceQuality>> {
    let Scope { events, of_site, of_page, filter, listed, .. } = scope;
    let tagged = format!(" AND {TAGGED_VIEW}");
    let (name, detail, rows, group_by, limit) = match group {
        QualityGroup::Channels => (CHANNEL_SQL, "NULL", *listed, "1", 10),
        QualityGroup::Referrers => {
            (LABEL_SQL, CHANNEL_SQL, " AND source_group NOT IN ('direct', 'internal')", "1, 2", 20)
        }
        QualityGroup::Campaigns => ("utm_source", "NULL", tagged.as_str(), "utm_source, utm_medium, utm_campaign", 10),
    };
    let is_campaigns = group == QualityGroup::Campaigns;
    let (tags, tag_order) =
        if is_campaigns { ("utm_medium AS medium, utm_campaign AS campaign,", ", medium, campaign") } else { ("", "") };
    // Counts the views of a visitor on the whole site before the filters, and then a visitor once for each source,
    // also when they came from several of its hosts.
    let sql = format!(
        "WITH traffic AS (
      SELECT type, slug, visitor_hash, engaged_ms, scroll_depth, referrer, source_group,
        utm_source, utm_medium, utm_campaign, country, city, device, browser, os,
        COUNT(*) OVER (PARTITION BY visitor_hash) AS site_views
      FROM {events} WHERE {of_site} AND created_at >= ?2 AND created_at < ?3 AND type = 'view'
    )
    SELECT {name} AS name, {detail} AS detail, COUNT(*) AS views, {tags}
      COUNT(DISTINCT visitor_hash) AS visitors,
      COUNT(DISTINCT CASE WHEN site_views = 1 THEN visitor_hash END) AS bounced,
      {READING_COUNTS}, COUNT(scroll_depth) AS scroll_views, AVG(scroll_depth) AS avg_scroll_depth
    FROM traffic WHERE 1{of_page}{filter}{rows}
    GROUP BY {group_by} ORDER BY views DESC, name, detail{tag_order} LIMIT {limit}"
    );

    scope.rows(false, &sql, |row| {
        let name = match group {
            QualityGroup::Channels => Some(row.get::<_, Channel>("name")?.label().to_string()),
            _ => row.get("name")?,
        };
        let tags = match group {
            QualityGroup::Campaigns => Some(Tags { medium: row.get("medium")?, campaign: row.get("campaign")? }),
            _ => None,
        };

        Ok(SourceQuality {
            name,
            detail: row.get::<_, Option<Channel>>("detail")?.map(Channel::label),
            views: row.get("views")?,
            visitors: row.get("visitors")?,
            bounced: row.get("bounced")?,
            reading: reading(row)?,
            scroll_views: row.get("scroll_views")?,
            avg_scroll_depth: row.get("avg_scroll_depth")?,
            tags,
        })
    })
}
