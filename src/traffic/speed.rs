//! How fast the pages were for their visitors: the report of the page **Speed**, and the pages that became slower.

use rusqlite::functions::{Aggregate, Context, FunctionFlags};
use rusqlite::{Connection, Row, params};
use serde::Serialize;

use super::filters::Scope;
use super::report::PAGE_LIST_LIMIT;
use super::time::sql_time;

/// Fewer numbers say too little about a page.
const MIN_VIEWS: i64 = 5;
/// An email needs more, so that one slow phone sends none.
const MIN_EMAIL_VIEWS: i64 = 20;
/// How much slower a page must be for the email.
const SLOWER: f64 = 1.25;
const MAX_SLOWER_PAGES: usize = 3;
const MEASURED: &str = "(lcp_ms IS NOT NULL OR inp_ms IS NOT NULL OR cls IS NOT NULL)";

/// The three numbers that Google calls Core Web Vitals.
#[derive(Clone, Copy)]
pub enum Metric {
    /// LCP: when the largest text or picture showed.
    Content,
    /// INP: how long the page took to answer a click, a tap or a key.
    Response,
    /// CLS: how much the page jumped.
    Jumps,
}

impl Metric {
    const ALL: [Metric; 3] = [Metric::Content, Metric::Response, Metric::Jumps];

    fn column(self) -> &'static str {
        match self {
            Metric::Content => "lcp_ms",
            Metric::Response => "inp_ms",
            Metric::Jumps => "cls",
        }
    }

    /// Up to where it is good, and above which it is poor. These are the limits of Google.
    fn limits(self) -> (f64, f64) {
        match self {
            Metric::Content => (2500.0, 4000.0),
            Metric::Response => (200.0, 500.0),
            Metric::Jumps => (0.1, 0.25),
        }
    }
}

/// `p75(value, minimum)`: three of four values are this or lower. NULL with fewer values than the minimum.
struct P75;

impl Aggregate<(Vec<f64>, i64), Option<f64>> for P75 {
    fn init(&self, _: &mut Context<'_>) -> rusqlite::Result<(Vec<f64>, i64)> {
        Ok((Vec::new(), 0))
    }

    fn step(&self, context: &mut Context<'_>, (values, minimum): &mut (Vec<f64>, i64)) -> rusqlite::Result<()> {
        *minimum = context.get(1)?;
        values.extend(context.get::<Option<f64>>(0)?);

        Ok(())
    }

    fn finalize(&self, _: &mut Context<'_>, state: Option<(Vec<f64>, i64)>) -> rusqlite::Result<Option<f64>> {
        let (mut values, minimum) = state.unwrap_or_default();

        if values.is_empty() || (values.len() as i64) < minimum {
            return Ok(None);
        }

        let rank = (values.len() * 3).div_ceil(4) - 1;

        Ok(Some(*values.select_nth_unstable_by(rank, f64::total_cmp).1))
    }
}

pub fn add_functions(connection: &Connection) -> rusqlite::Result<()> {
    connection.create_aggregate_function(
        "p75",
        2,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        P75,
    )
}

#[derive(Debug, Serialize)]
pub struct Speed {
    pub lcp: Summary,
    pub inp: Summary,
    pub cls: Summary,
    pub devices: Vec<DeviceSpeed>,
    /// The slowest ones by each of the three numbers, together.
    pub pages: Vec<PageSpeed>,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub value: Option<f64>,
    pub previous: Option<f64>,
    /// The views that measured it, and how many of them were good and poor.
    pub views: i64,
    pub good: i64,
    pub poor: i64,
}

#[derive(Debug, Serialize)]
pub struct Values {
    pub lcp: Option<f64>,
    pub inp: Option<f64>,
    pub cls: Option<f64>,
    pub measured: i64,
}

#[derive(Debug, Serialize)]
pub struct DeviceSpeed {
    pub name: String,
    #[serde(flatten)]
    pub values: Values,
}

#[derive(Debug, Serialize)]
pub struct PageSpeed {
    pub slug: String,
    pub path: String,
    #[serde(flatten)]
    pub values: Values,
}

fn p75(metric: Metric) -> String {
    format!("p75({}, {MIN_VIEWS})", metric.column())
}

fn values_sql() -> String {
    let [lcp, inp, cls] = Metric::ALL.map(p75);

    format!("{lcp} AS lcp, {inp} AS inp, {cls} AS cls, COUNT(*) AS measured")
}

fn values(row: &Row) -> rusqlite::Result<Values> {
    Ok(Values { lcp: row.get("lcp")?, inp: row.get("inp")?, cls: row.get("cls")?, measured: row.get("measured")? })
}

pub fn speed(scope: &Scope, has_previous: bool) -> rusqlite::Result<Speed> {
    let Scope { events, of_site, of_page, filter, .. } = scope;
    let rows = format!(
        "{events} WHERE {of_site} AND created_at >= ?2 AND created_at < ?3 AND type = 'view' AND {MEASURED}{of_page}{filter}"
    );
    let summary = |metric: Metric| {
        let column = metric.column();
        let (good, poor) = metric.limits();
        let sql = format!(
            "SELECT {}, COUNT({column}), COUNT(CASE WHEN {column} <= {good} THEN 1 END),
              COUNT(CASE WHEN {column} > {poor} THEN 1 END) FROM {rows}",
            p75(metric)
        );
        let previous = if has_previous {
            scope.one(true, &format!("SELECT {} FROM {rows}", p75(metric)), |row| row.get(0))?
        } else {
            None
        };

        scope.one(false, &sql, |row| {
            Ok(Summary { value: row.get(0)?, previous, views: row.get(1)?, good: row.get(2)?, poor: row.get(3)? })
        })
    };
    let values_sql = values_sql();
    let devices_sql = format!(
        "SELECT COALESCE(device, 'Unknown') AS name, {values_sql} FROM {rows} GROUP BY 1 ORDER BY measured DESC, 1"
    );
    // One list for all three orders: the page sorts it.
    let pages_sql = format!(
        "SELECT * FROM (
          SELECT *, ROW_NUMBER() OVER (ORDER BY lcp DESC, slug) AS by_lcp,
            ROW_NUMBER() OVER (ORDER BY inp DESC, slug) AS by_inp, ROW_NUMBER() OVER (ORDER BY cls DESC, slug) AS by_cls
          FROM (SELECT slug, MAX(path) AS path, {values_sql} FROM {rows} GROUP BY slug)
          WHERE lcp IS NOT NULL OR inp IS NOT NULL OR cls IS NOT NULL
        ) WHERE min(by_lcp, by_inp, by_cls) <= {PAGE_LIST_LIMIT} ORDER BY by_lcp"
    );

    Ok(Speed {
        lcp: summary(Metric::Content)?,
        inp: summary(Metric::Response)?,
        cls: summary(Metric::Jumps)?,
        devices: scope
            .rows(false, &devices_sql, |row| Ok(DeviceSpeed { name: row.get("name")?, values: values(row)? }))?,
        pages: scope.rows(false, &pages_sql, |row| {
            Ok(PageSpeed { slug: row.get("slug")?, path: row.get("path")?, values: values(row)? })
        })?,
    })
}

/// A page that is no longer good, and clearly worse than in the week before.
pub struct SlowerPage {
    pub path: String,
    pub metric: Metric,
    pub before: f64,
    pub now: f64,
}

/// The pages of a site that changed the most between two weeks: from the first time to the second one, and to the third.
pub fn slower_pages(connection: &Connection, site: &str, times: [i64; 3]) -> rusqlite::Result<Vec<SlowerPage>> {
    let mut found = Vec::new();

    for metric in Metric::ALL {
        let column = metric.column();
        let sql = format!(
            "SELECT * FROM (
              SELECT MAX(path) AS path,
                p75(CASE WHEN created_at < ?3 THEN {column} END, {MIN_EMAIL_VIEWS}) AS before,
                p75(CASE WHEN created_at >= ?3 THEN {column} END, {MIN_EMAIL_VIEWS}) AS now
              FROM events WHERE site = ?1 AND created_at >= ?2 AND created_at < ?4 AND type = 'view'
                AND {column} IS NOT NULL
              GROUP BY slug
            ) WHERE now > ?5 AND now >= before * ?6"
        );
        let [previous_from, from, end] = times.map(sql_time);
        let mut statement = connection.prepare(&sql)?;
        let pages = statement.query_map(params![site, previous_from, from, end, metric.limits().0, SLOWER], |row| {
            Ok(SlowerPage { path: row.get(0)?, metric, before: row.get(1)?, now: row.get(2)? })
        })?;

        for page in pages {
            found.push(page?);
        }
    }

    // Before can be 0, such as for a page that never jumped.
    found.sort_by(|a, b| (b.now * a.before).total_cmp(&(a.now * b.before)));
    found.truncate(MAX_SLOWER_PAGES);

    Ok(found)
}
