//! Websites and stored events for the tests of the traffic part.

use axum::body::Body;
use axum::http::{HeaderValue, Request};
use pagepatrol::app::App;
use serde_json::{Value, json};

use crate::common::{PASSWORD, Reply, TestApp};

pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;
pub const CHROME: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) Chrome/126.0.0.0 Safari/537.36";
pub const FIREFOX: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:127.0) Gecko/20100101 Firefox/127.0";

pub fn millis(time: &str) -> i64 {
    time.parse::<jiff::Timestamp>().unwrap().as_millisecond()
}

/// The owner at this time, with the site `example.com`.
pub async fn owner_at(time: &str) -> TestApp {
    let mut test = TestApp::new().await;

    test.set_now(millis(time));
    test.log_in(PASSWORD).await;
    add_site(&test.app, "example.com", "Example");

    test
}

pub fn add_site(app: &App, id: &str, name: &str) {
    run(
        app,
        &format!("INSERT INTO sites (id, name, domain, created_at) VALUES ('{id}', '{name}', '{id}', '2020-01-01')"),
    );
}

pub fn run(app: &App, sql: &str) {
    app.db.write(|tx| tx.execute_batch(sql)).unwrap();
}

/// Stores events. Each row changes only what matters from a direct view of `/home/` by the visitor `h1`. The time is
/// `at`, or `ago` milliseconds before now.
pub fn seed(app: &App, rows: &[Value]) {
    let sql = "INSERT INTO events (site, type, slug, path, referrer, source_group, country, city, browser, os, device,
          visitor_hash, value, engaged_ms, scroll_depth, lcp_ms, inp_ms, cls, utm_source, utm_medium, utm_campaign,
          created_at)
        SELECT ?1 ->> 'site', ?1 ->> 'type', ?1 ->> 'slug', coalesce(?1 ->> 'path', '/' || (?1 ->> 'slug') || '/'),
          ?1 ->> 'referrer', ?1 ->> 'group', ?1 ->> 'country', ?1 ->> 'city', ?1 ->> 'browser', ?1 ->> 'os',
          ?1 ->> 'device', ?1 ->> 'hash', ?1 ->> 'value', ?1 ->> 'engaged', ?1 ->> 'scroll', ?1 ->> 'lcp',
          ?1 ->> 'inp', ?1 ->> 'cls', ?1 ->> '$.utm[0]', ?1 ->> '$.utm[1]', ?1 ->> '$.utm[2]',
          coalesce(?1 ->> 'at', datetime((?2 - coalesce(?1 ->> 'ago', 0)) / 1000, 'unixepoch'))";

    app.db
        .write(|tx| {
            let mut insert = tx.prepare(sql)?;

            for row in rows {
                let mut event = json!({
                    "site": "example.com", "type": "view", "slug": "home", "referrer": "direct", "group": "direct",
                    "country": "ID", "browser": "Chrome", "os": "Windows", "device": "desktop", "hash": "h1", "value": 1,
                });

                event.as_object_mut().unwrap().extend(row.as_object().unwrap().clone());
                insert.execute(rusqlite::params![event.to_string(), app.now()])?;
            }

            Ok(())
        })
        .unwrap();
}

/// A request as the tracker sends it from example.com. `headers` replace the usual ones.
pub async fn send(test: &TestApp, path: &str, body: Value, headers: &[(&str, &str)]) -> Reply {
    let mut request = Request::post(path);

    for (name, value) in [
        ("content-type", "text/plain;charset=UTF-8"),
        ("origin", "https://example.com"),
        ("user-agent", CHROME),
        ("cf-connecting-ip", "198.51.100.7"),
    ] {
        if !headers.iter().any(|(own, _)| *own == name) {
            request = request.header(name, value);
        }
    }

    for (name, value) in headers {
        request = request.header(*name, HeaderValue::from_bytes(value.as_bytes()).unwrap());
    }

    let body = match body {
        Value::String(raw) => raw,
        body => body.to_string(),
    };

    test.send(request.body(Body::from(body)).unwrap()).await
}

/// All rows of a query, each as a JSON list. The query selects one `json_array(…)`.
pub fn rows(app: &App, sql: &str) -> Value {
    let rows = app.db.get(|connection| {
        let mut statement = connection.prepare(sql)?;
        let rows = statement.query_map([], |row| row.get::<_, String>(0))?;

        rows.map(|row| Ok(serde_json::from_str(&row?).unwrap())).collect::<rusqlite::Result<Vec<Value>>>()
    });

    Value::Array(rows.unwrap())
}

/// Checks that `actual` has everything of `expected`. Objects may have more names, but lists have the same length.
#[track_caller]
pub fn assert_has(actual: &Value, expected: Value) {
    fn differs(actual: &Value, expected: &Value) -> bool {
        match (actual, expected) {
            (Value::Object(actual), Value::Object(expected)) => {
                expected.iter().any(|(name, value)| actual.get(name).is_none_or(|own| differs(own, value)))
            }
            (Value::Array(actual), Value::Array(expected)) => {
                actual.len() != expected.len() || actual.iter().zip(expected).any(|(own, value)| differs(own, value))
            }
            (Value::Number(actual), Value::Number(expected)) => {
                (actual.as_f64().unwrap() - expected.as_f64().unwrap()).abs() > 1e-9
            }
            _ => actual != expected,
        }
    }

    assert!(!differs(actual, &expected), "expected {expected:#}\nin {actual:#}");
}
