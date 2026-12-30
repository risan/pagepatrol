//! What a report reads: one site or all of them, and the filters of the dashboard.

use rusqlite::{Connection, OptionalExtension, Row, params_from_iter};

use super::sources::{CHANNEL_SQL, Channel, parse_referrer, referrer_predicate};
use super::text::{PageParam, has_control, length, page_param, short_text, site_page_param, utm};
use super::time::{Window, sql_time};
use super::{Problem, sites};
use crate::app::App;
use crate::http::Query;

/// The `site` of a report over all sites together. The ID of a new site is its domain, which has a dot.
const ALL_SITES: &str = "all";
const TAGS: [&str; 3] = ["utm_source", "utm_medium", "utm_campaign"];

/// Only the rows with this value, or all others.
struct Rule {
    exclude: bool,
    test: Test,
}

enum Test {
    Channel(Channel),
    Referrer(String),
    Source(Channel, String),
    Tag(&'static str, String),
    Column(&'static str, String),
    City { country: String, city: String },
}

#[derive(Default)]
pub struct Filters {
    rules: Vec<Rule>,
    exclude_page: Option<String>,
}

/// Without control characters, and not too long.
fn plain(raw: &str, max: usize) -> Option<String> {
    (length(raw) <= max && !has_control(raw)).then(|| raw.to_string())
}

/// As a row stores it, or `Unknown`. T1 is the Tor network.
fn country(raw: &str) -> Option<String> {
    let is_code = raw.len() == 2 && raw.bytes().all(|byte| byte.is_ascii_uppercase());

    (is_code || raw == "Unknown" || raw == "T1").then(|| raw.to_string())
}

/// `ID:Jakarta`
fn city(raw: &str) -> Option<Test> {
    let (code, city) = raw.split_once(':')?;

    if city.is_empty() {
        return None;
    }

    Some(Test::City { country: country(code)?, city: plain(city, 128)? })
}

/// `search:Google`
fn source(raw: &str) -> Option<Test> {
    let (channel, name) = raw.split_once(':')?;

    if length(raw) > 262 {
        return None;
    }

    let channel = Channel::parse(channel)?;

    Some(Test::Source(channel, parse_referrer(name, Some(channel))?))
}

impl Filters {
    pub fn parse(query: &Query, all_sites: bool) -> Result<Filters, Problem> {
        let mut filters = Filters::default();
        // The `name` is for the error text.
        let mut add = |exclude: bool, key: &str, name: &str, parse: &dyn Fn(&str) -> Option<Test>| {
            if let Some(raw) = query.get(key).filter(|raw| !raw.is_empty()) {
                let test = parse(raw).ok_or_else(|| Problem::wrong(format!("Unknown {name}")))?;

                filters.rules.push(Rule { exclude, test });
            }

            Ok::<_, Problem>(())
        };
        let channel = |raw: &str| Channel::parse(raw).map(Test::Channel);
        let with_channel = query.get("channel").and_then(Channel::parse);
        let column = |name: &'static str| move |raw: &str| Some(Test::Column(name, plain(raw, 128)?));
        let country = |raw: &str| Some(Test::Column("country", country(raw)?));

        add(false, "channel", "channel", &channel)?;
        add(false, "referrer", "referrer", &|raw| Some(Test::Referrer(parse_referrer(raw, with_channel)?)))?;
        add(false, "device", "device", &column("device"))?;
        add(false, "browser", "browser", &column("browser"))?;
        add(false, "os", "operating system", &column("os"))?;
        add(false, "country", "country", &country)?;
        add(false, "city", "city", &city)?;

        // Over all sites, the name of a page starts with its site.
        let page_length = if all_sites { 382 } else { 128 };
        let page = query.get("excludePage").filter(|raw| !raw.is_empty());

        if page.is_some_and(|raw| plain(raw, page_length).is_none()) {
            return Err(Problem::wrong("Unknown page exclusion"));
        }

        add(true, "excludeChannel", "channel exclusion", &channel)?;
        add(true, "excludeReferrer", "referrer exclusion", &source)?;
        add(true, "excludeDevice", "device exclusion", &column("device"))?;
        add(true, "excludeBrowser", "browser exclusion", &column("browser"))?;
        add(true, "excludeOs", "operating system exclusion", &column("os"))?;
        add(true, "excludeCountry", "country exclusion", &country)?;
        add(true, "excludeCity", "city exclusion", &city)?;

        filters.exclude_page = page.map(String::from);

        for tag in TAGS {
            if let Some(raw) = query.get(tag).filter(|raw| !raw.is_empty()) {
                let value = utm(raw).filter(|_| plain(raw, 64).is_some());
                let test = Test::Tag(tag, value.ok_or_else(|| Problem::wrong("Invalid campaign filter"))?);

                filters.rules.push(Rule { exclude: false, test });
            }
        }

        Ok(filters)
    }

    pub fn has_tag(&self) -> bool {
        self.rules.iter().any(|rule| matches!(rule.test, Test::Tag(..)))
    }

    /// Likes have no source, so a report about a source is without them.
    fn has_source(&self) -> bool {
        self.has_tag()
            || self
                .rules
                .iter()
                .any(|rule| matches!(rule.test, Test::Channel(_) | Test::Referrer(_) | Test::Source(..)))
    }

    fn sql(&self, bind: &mut dyn FnMut(&str) -> String) -> String {
        let known = |column: &str| format!("COALESCE({column}, 'Unknown')");
        let mut sql = String::new();

        if self.exclude_page.is_some() {
            sql.push_str(" AND slug <> ?7");
        }

        for Rule { exclude, test } in &self.rules {
            let predicate = match test {
                Test::Channel(channel) => format!("{CHANNEL_SQL} = {}", bind(channel.name())),
                Test::Referrer(name) => referrer_predicate(name, bind),
                Test::Source(channel, name) => {
                    format!("{CHANNEL_SQL} = {} AND {}", bind(channel.name()), referrer_predicate(name, bind))
                }
                Test::Tag(tag, value) => format!("{tag} = {}", bind(value)),
                Test::Column(column, value) => format!("{} = {}", known(column), bind(value)),
                Test::City { country, city } => {
                    format!("{} = {} AND {} = {}", known("country"), bind(country), known("city"), bind(city))
                }
            };

            sql.push_str(if *exclude { " AND NOT (" } else { " AND (" });
            sql.push_str(&predicate);
            sql.push(')');
        }

        sql
    }
}

/// The site and the page that a request names.
pub struct Subject {
    /// The ID of a site, or `all`.
    pub site: String,
    pub is_all: bool,
    page: Option<PageParam>,
}

impl Subject {
    pub fn is_all(query: &Query) -> bool {
        short_text(query.get("site").unwrap_or_default(), 253) == ALL_SITES
    }

    pub fn find(app: &App, query: &Query) -> Result<Subject, Problem> {
        let name = short_text(query.get("site").unwrap_or_default(), 253);
        let page = query.get("page").unwrap_or_default();

        if name == ALL_SITES {
            let any = "SELECT EXISTS (SELECT 1 FROM sites WHERE removed_at IS NULL)";

            if !app.db.get(|connection| connection.query_row(any, [], |row| row.get(0)))? {
                return Err(Problem::unknown_site());
            }

            return Ok(Subject { site: name, is_all: true, page: site_page_param(page) });
        }

        let site = app.db.get(|connection| sites::find(connection, &name))?.ok_or_else(Problem::unknown_site)?;

        Ok(Subject { site: site.id, is_all: false, page: page_param(page) })
    }

    /// The rows to read, and the condition for the site.
    pub fn tables(&self) -> (&'static str, &'static str) {
        // Over all sites, a page is named by its site and its slug or path, such as `example.com/blog/hello`:
        // otherwise the homepages of two sites would be one page. SQLite merges the inner query into the outer one, so
        // each site still uses its index on time. A row added by hand can hold the domain with "www." or capitals.
        macro_rules! name {
            () => {
                "CASE WHEN s.domain LIKE 'www.%' THEN lower(substr(s.domain, 5)) ELSE lower(s.domain) END"
            };
        }

        const ALL_EVENTS: &str = concat!(
            "(
      SELECT e.id, e.site, e.type, e.created_at, e.value, e.visitor_hash, e.engaged_ms, e.scroll_depth, e.source_group,
        e.lcp_ms, e.inp_ms, e.cls, e.country, e.city, e.browser, e.os, e.device, e.utm_source, e.utm_medium, e.utm_campaign,
        ",
            name!(),
            " || '/' || e.slug AS slug,
        CASE WHEN e.type IN ('outbound', 'click') THEN e.path ELSE ",
            name!(),
            " || e.path END AS path,
        CASE WHEN e.type = 'missing' AND e.referrer LIKE '/%' THEN ",
            name!(),
            " || e.referrer ELSE e.referrer END AS referrer
      FROM sites AS s CROSS JOIN events AS e ON e.site = s.id
      WHERE s.removed_at IS NULL
    )"
        );

        if self.is_all { (ALL_EVENTS, "1") } else { ("events", "site = ?1") }
    }

    /// The ID of the page. A pasted path means the ID it was last stored with, because a page can set its own.
    pub fn page(&self, connection: &Connection, window: &Window) -> rusqlite::Result<Option<String>> {
        let Some(PageParam { slug, path }) = &self.page else {
            return Ok(None);
        };
        let Some(path) = path else {
            return Ok(Some(slug.clone()));
        };
        let other = match path.strip_suffix('/') {
            Some("") => path.clone(),
            Some(without) => without.to_string(),
            None => format!("{path}/"),
        };
        let (events, of_site) = self.tables();
        let sql = format!(
            "SELECT slug FROM {events}
            WHERE {of_site} AND created_at >= min(?2, ?4) AND created_at < max(?3, ?5)
              AND ((created_at >= ?2 AND created_at < ?3) OR (created_at >= ?4 AND created_at < ?5))
              AND type = 'view' AND path IN (?6, ?7)
            ORDER BY created_at DESC LIMIT 1"
        );
        let [from, end, previous_from, previous_end] =
            [window.from, window.current_limit, window.previous_from, window.previous_limit].map(sql_time);
        let values = [&self.site, &from, &end, &previous_from, &previous_end, path, &other];
        let stored = connection.query_row(&sql, values, |row| row.get(0)).optional()?;

        Ok(stored.or_else(|| Some(slug.clone())))
    }
}

/// Runs the statements of one report. All use the same numbers for their values: ?1 is the site, ?2 and ?3 the start
/// and the end, ?4 and ?5 those of the period before, ?6 the page, ?7 the excluded page, ?8 is free for the caller,
/// and the filters follow.
pub struct Scope<'a> {
    connection: &'a Connection,
    pub events: &'static str,
    pub of_site: &'static str,
    /// The conditions of the filters, each with a leading AND.
    pub filter: String,
    /// ` AND slug = ?6`, or nothing without a page.
    pub of_page: &'static str,
    /// The types that count in the totals.
    pub of_type: &'static str,
    /// Leaves the moves within a site out of lists of sources, unless the report is about them.
    pub listed: &'static str,
    values: Vec<Option<String>>,
    previous_values: Vec<Option<String>>,
}

impl<'a> Scope<'a> {
    pub fn new(
        connection: &'a Connection,
        subject: &Subject,
        filters: &Filters,
        page: Option<String>,
        times: [i64; 2],
        previous: [i64; 2],
    ) -> Scope<'a> {
        let (events, of_site) = subject.tables();
        let [from, end] = times.map(|at| Some(sql_time(at)));
        let [previous_from, previous_end] = previous.map(|at| Some(sql_time(at)));
        let has_page = page.is_some();
        let mut values = vec![
            Some(subject.site.clone()),
            from,
            end,
            previous_from.clone(),
            previous_end.clone(),
            page,
            filters.exclude_page.clone(),
            None,
        ];
        let filter = filters.sql(&mut |value| {
            values.push(Some(value.to_string()));

            format!("?{}", values.len())
        });
        let is_internal = |rule: &Rule| !rule.exclude && matches!(rule.test, Test::Channel(Channel::Internal));
        let mut previous_values = values.clone();

        previous_values[1] = previous_from;
        previous_values[2] = previous_end;

        Scope {
            connection,
            events,
            of_site,
            filter,
            of_page: if has_page { " AND slug = ?6" } else { "" },
            of_type: if filters.has_source() { " AND type = 'view'" } else { " AND type IN ('view', 'like')" },
            listed: if filters.rules.iter().any(is_internal) { "" } else { " AND source_group <> 'internal'" },
            values,
            previous_values,
        }
    }

    pub fn has_page(&self) -> bool {
        !self.of_page.is_empty()
    }

    /// Sets ?8.
    pub fn set_extra(&mut self, value: String) {
        self.values[7] = Some(value);
    }

    /// Calls `read` with every row.
    pub fn each(
        &self,
        previous: bool,
        sql: &str,
        mut read: impl FnMut(&Row) -> rusqlite::Result<()>,
    ) -> rusqlite::Result<()> {
        let mut statement = self.connection.prepare(sql)?;
        let values = if previous { &self.previous_values } else { &self.values };
        // Up to the last one that this statement uses.
        let used = statement.parameter_count();
        let mut rows = statement.query(params_from_iter(&values[..used]))?;

        while let Some(row) = rows.next()? {
            read(row)?;
        }

        Ok(())
    }

    pub fn rows<T>(
        &self,
        previous: bool,
        sql: &str,
        mut read: impl FnMut(&Row) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<Vec<T>> {
        let mut result = Vec::new();

        self.each(previous, sql, |row| {
            result.push(read(row)?);

            Ok(())
        })?;

        Ok(result)
    }

    pub fn one<T>(
        &self,
        previous: bool,
        sql: &str,
        read: impl FnMut(&Row) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        self.rows(previous, sql, read)?.pop().ok_or(rusqlite::Error::QueryReturnedNoRows)
    }
}
