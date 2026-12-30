//! How fast the pages were for their visitors: the report of the page **Speed**, and the pages that became slower.

use std::collections::BTreeMap;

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

    /// Rounded up, as on the dashboard, so that a value above a limit never looks like the limit.
    pub fn text(self, value: f64) -> String {
        let (step, steps_in_unit, digits, unit) = match self {
            Metric::Content => (100_000.0, 10.0, 1, " s"),
            Metric::Response => (1000.0, 1.0, 0, " ms"),
            Metric::Jumps => (10.0, 100.0, 2, ""),
        };
        let steps = (thousandths(value) as f64 / step).ceil();

        format!("{:.digits$}{unit}", steps / steps_in_unit)
    }
}

/// In thousandths, the numbers are whole ones.
fn thousandths(value: f64) -> i64 {
    (value * 1000.0).round() as i64
}

/// `p75(value, minimum)`: three of four values are this or lower. NULL with fewer values than the minimum.
struct P75;

/// How often each value came. The accepted ranges bound its size, however many views there are.
type Counts = BTreeMap<u32, u32>;

impl Aggregate<(Counts, i64), Option<f64>> for P75 {
    fn init(&self, _: &mut Context<'_>) -> rusqlite::Result<(Counts, i64)> {
        Ok((Counts::new(), 0))
    }

    fn step(&self, context: &mut Context<'_>, (counts, minimum): &mut (Counts, i64)) -> rusqlite::Result<()> {
        *minimum = context.get(1)?;

        if let Some(value) = context.get::<Option<f64>>(0)? {
            *counts.entry(thousandths(value) as u32).or_default() += 1;
        }

        Ok(())
    }

    fn finalize(&self, _: &mut Context<'_>, state: Option<(Counts, i64)>) -> rusqlite::Result<Option<f64>> {
        let (counts, minimum) = state.unwrap_or_default();
        let total: i64 = counts.values().copied().map(i64::from).sum();

        if total < minimum {
            return Ok(None);
        }

        let mut reached = 0;

        for (value, count) in counts {
            reached += i64::from(count);

            if reached * 4 >= total * 3 {
                return Ok(Some(f64::from(value) / 1000.0));
            }
        }

        Ok(None)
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
    let counts = Metric::ALL.map(|metric| {
        let column = metric.column();
        let (good, poor) = metric.limits();

        format!(
            "COUNT({column}), COUNT(CASE WHEN {column} <= {good} THEN 1 END), COUNT(CASE WHEN {column} > {poor} THEN 1 END)"
        )
    });
    let previous: [Option<f64>; 3] = if has_previous {
        let sql = format!("SELECT {} FROM {rows}", Metric::ALL.map(p75).join(", "));

        scope.one(true, &sql, |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?]))?
    } else {
        [None; 3]
    };
    let sql = format!("SELECT {}, {} FROM {rows}", Metric::ALL.map(p75).join(", "), counts.join(", "));
    let [lcp, inp, cls] = scope.one(false, &sql, |row| {
        let summary = |index: usize| -> rusqlite::Result<Summary> {
            Ok(Summary {
                value: row.get(index)?,
                previous: previous[index],
                views: row.get(3 + index * 3)?,
                good: row.get(4 + index * 3)?,
                poor: row.get(5 + index * 3)?,
            })
        };

        Ok([summary(0)?, summary(1)?, summary(2)?])
    })?;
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
        ) WHERE (lcp IS NOT NULL AND by_lcp <= {PAGE_LIST_LIMIT}) OR (inp IS NOT NULL AND by_inp <= {PAGE_LIST_LIMIT})
          OR (cls IS NOT NULL AND by_cls <= {PAGE_LIST_LIMIT})
        ORDER BY by_lcp"
    );

    Ok(Speed {
        lcp,
        inp,
        cls,
        devices: scope
            .rows(false, &devices_sql, |row| Ok(DeviceSpeed { name: row.get("name")?, values: values(row)? }))?,
        pages: scope.rows(false, &pages_sql, |row| {
            Ok(PageSpeed { slug: row.get("slug")?, path: row.get("path")?, values: values(row)? })
        })?,
    })
}

/// A page with numbers that are not good, and at least a quarter worse than in the week before.
pub struct SlowerPage {
    pub path: String,
    pub changes: Vec<Change>,
}

pub struct Change {
    pub metric: Metric,
    pub before: f64,
    pub now: f64,
}

impl SlowerPage {
    /// How many times worse. Without an end when it was 0, such as for a page that never jumped.
    fn worst(&self) -> f64 {
        self.changes.iter().map(|change| change.now / change.before).fold(0.0, f64::max)
    }
}

/// The pages of a site that changed the most between two weeks: from the first time to the second one, and to the third.
pub fn slower_pages(connection: &Connection, site: &str, times: [i64; 3]) -> rusqlite::Result<Vec<SlowerPage>> {
    let values = Metric::ALL.map(|metric| {
        let column = metric.column();

        format!(
            "p75(CASE WHEN created_at < ?3 THEN {column} END, {MIN_EMAIL_VIEWS}),
              p75(CASE WHEN created_at >= ?3 THEN {column} END, {MIN_EMAIL_VIEWS})"
        )
    });
    // With one MAX, SQLite takes the path of that same row, so a page that moved has its new address.
    let sql = format!(
        "SELECT path, MAX(created_at), {} FROM events
        WHERE site = ?1 AND created_at >= ?2 AND created_at < ?4 AND type = 'view' AND {MEASURED} GROUP BY slug",
        values.join(", ")
    );
    let [previous_from, from, end] = times.map(sql_time);
    let mut statement = connection.prepare(&sql)?;
    let mut rows = statement.query(params![site, previous_from, from, end])?;
    let mut found: Vec<SlowerPage> = Vec::new();

    while let Some(row) = rows.next()? {
        let mut changes = Vec::new();

        for (index, metric) in Metric::ALL.into_iter().enumerate() {
            let (before, now): (Option<f64>, Option<f64>) = (row.get(2 + index * 2)?, row.get(3 + index * 2)?);
            let (Some(before), Some(now)) = (before, now) else {
                continue;
            };

            if now > metric.limits().0 && thousandths(now) * 4 >= thousandths(before) * 5 {
                changes.push(Change { metric, before, now });
            }
        }

        if !changes.is_empty() {
            found.push(SlowerPage { path: row.get(0)?, changes });
            found.sort_by(|a, b| b.worst().total_cmp(&a.worst()));
            found.truncate(MAX_SLOWER_PAGES);
        }
    }

    Ok(found)
}
