//! What the tests of the error tracking share.
#![allow(dead_code)]

use std::sync::atomic::Ordering;

use axum::body::Body;
use axum::http::Request;
use pagepatrol::mail::Mailer;
use serde_json::{Map, Value, json};

use crate::common::{Reply, TestApp};

pub const API: &str = "/dashboard/api/errors";
pub const FP: &str = "0123456789abcdef";
pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

pub struct Project {
    pub id: i64,
    pub key: String,
}

pub async fn project(test: &TestApp, fields: Value) -> Project {
    let reply = test.post(&format!("{API}/projects"), fields).await;

    assert_eq!(reply.status, 201, "{}", reply.text());

    let project = reply.json();

    Project { id: project["id"].as_i64().unwrap(), key: project["public_key"].as_str().unwrap().to_string() }
}

/// An owner and one project with the name "web".
pub async fn web() -> (TestApp, Project) {
    let test = crate::common::owner().await;
    let web = project(&test, json!({ "name": "web" })).await;

    (test, web)
}

pub fn merged(mut base: Value, changes: Value) -> Value {
    for (name, value) in changes.as_object().unwrap() {
        base[name] = value.clone();
    }

    base
}

pub fn item(fields: Value) -> Value {
    merged(json!({ "fp": FP, "level": "error", "type": "TypeError", "message": "x is undefined", "count": 1 }), fields)
}

pub async fn post_raw(test: &TestApp, key: &str, body: impl Into<Body>) -> Reply {
    let request = Request::post(format!("/api/ingest?key={key}")).header("content-type", "text/plain");

    test.send(request.body(body.into()).unwrap()).await
}

/// Sends a batch as the client does. `extra` changes the fields around the items.
pub async fn send(test: &TestApp, project: &Project, items: &[Value], extra: Value) -> Reply {
    let batch = json!({ "release": "1.0.0", "environment": "test", "items": items });

    post_raw(test, &project.key, merged(batch, extra).to_string()).await
}

/// Sends one event of the usual issue, with other fields.
pub async fn event(test: &TestApp, project: &Project, fields: Value, extra: Value) {
    let reply = send(test, project, &[item(fields)], extra).await;

    assert_eq!(reply.status, 202, "{}", reply.text());
}

/// The rows of a query, with their column names.
pub fn rows(test: &TestApp, sql: &str) -> Vec<Value> {
    test.app
        .db
        .get(|connection| {
            let mut statement = connection.prepare(sql)?;
            let names: Vec<String> = statement.column_names().map(String::from).collect();
            let rows = statement.query_map([], |row| {
                let mut object = Map::new();

                for (index, name) in names.iter().enumerate() {
                    let value = match row.get::<_, rusqlite::types::Value>(index)? {
                        rusqlite::types::Value::Integer(number) => number.into(),
                        rusqlite::types::Value::Text(text) => text.into(),
                        _ => Value::Null,
                    };

                    object.insert(name.clone(), value);
                }

                Ok(Value::Object(object))
            })?;

            rows.collect()
        })
        .unwrap()
}

pub fn change(test: &TestApp, sql: &str) {
    test.app.db.write(|tx| tx.execute_batch(sql)).unwrap();
}

/// The one issue with this fingerprint.
pub fn issue(test: &TestApp, fingerprint: &str) -> Value {
    rows(test, &format!("SELECT * FROM issues WHERE fingerprint = '{fingerprint}'")).remove(0)
}

/// Whether each named field has its value, with all that differ in the message.
#[track_caller]
pub fn assert_has(found: &Value, wanted: Value) {
    for (name, value) in wanted.as_object().unwrap() {
        assert_eq!(&found[name], value, "{name} in {found}");
    }
}

pub async fn patch_issue(test: &TestApp, fingerprint: &str, change: Value) -> Reply {
    test.patch(&format!("{API}/issues/{}", issue(test, fingerprint)["id"]), change).await
}

pub async fn tick(test: &TestApp) {
    pagepatrol::errors::every_five_minutes(&test.app).await;
}

pub fn break_mail(test: &TestApp, is_broken: bool) {
    match &test.app.mailer {
        Mailer::Fake { fail, .. } => fail.store(is_broken, Ordering::SeqCst),
        _ => unreachable!("the test mailer is a fake"),
    }
}

/// The subjects of the emails since the last call.
pub fn subjects(test: &TestApp) -> Vec<String> {
    test.emails().into_iter().map(|email| email.subject).collect()
}
