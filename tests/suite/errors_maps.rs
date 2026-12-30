use std::sync::atomic::{AtomicBool, Ordering};

use crate::common::{PASSWORD, Reply, START, TestApp};
use crate::errors_common::*;
use axum::body::{Body, Bytes};
use axum::http::Request;
use http_body_util::BodyExt;
use serde_json::{Value, json};

const PATH: &str = "/api/source-maps";
const MIB: i64 = 1 << 20;

fn map() -> Value {
    json!({ "version": 3, "sources": ["src/app.ts"], "names": [], "mappings": "AAAA", "file": "app.js" })
}

fn body() -> Value {
    json!({ "release": "abc", "asset": "/js/app.js", "map": map() })
}

async fn token(test: &TestApp, project: &Project) -> String {
    let path = format!("{API}/projects/{}", project.id);

    test.patch(&path, json!({ "rotate_upload_token": true })).await.json()["upload_token"].as_str().unwrap().into()
}

async fn put(test: &TestApp, token: &str, body: impl ToString) -> Reply {
    let request = Request::put(PATH).header("authorization", format!("Bearer {token}"));

    test.send(request.body(Body::from(body.to_string())).unwrap()).await
}

#[tokio::test]
async fn a_token_adds_maps_to_its_own_project_only() {
    let (test, web) = web().await;
    let token = token(&test, &web).await;
    let mut sent = merged(body(), json!({ "project_id": 999 }));

    sent["map"]["sourcesContent"] = json!(["private"]);
    sent["map"]["extension"] = json!("unused");

    let reply = put(&test, &token, &sent).await;

    assert_eq!((reply.status.as_u16(), reply.json()), (200, json!({ "ok": true })));
    assert_eq!(reply.headers["cache-control"], "private, no-store");
    assert!(!reply.headers.contains_key("access-control-allow-origin"));
    // Byte for byte what the old server stored, so that a repeated upload after a move is no conflict.
    assert_eq!(
        rows(&test, "SELECT project_id, release, asset, created_at, payload FROM source_maps"),
        [json!({
            "project_id": web.id, "release": "abc", "asset": "/js/app.js", "created_at": START,
            "payload": r#"{"version":3,"sources":["src/app.ts"],"names":[],"mappings":"AAAA","file":"app.js"}"#,
        })]
    );
    assert_eq!(put(&test, &token, body()).await.status, 200);

    let other = merged(body(), json!({ "map": merged(map(), json!({ "mappings": "CAAA" })) }));

    assert_eq!(put(&test, &token, other).await.status, 409);
    assert_eq!(test.sql("SELECT COUNT(*) FROM source_maps"), 1);
}

#[tokio::test]
async fn a_bad_token_gets_401_before_the_body_is_read() {
    let (test, web) = web().await;
    let old = token(&test, &web).await;
    let revoked = token(&test, &web).await;

    test.patch(&format!("{API}/projects/{}", web.id), json!({ "revoke_upload_token": true })).await;

    let unknown = format!("ooops_{}", "0".repeat(64));

    for header in [
        String::new(),
        "Bearer".into(),
        format!("Basic {unknown}"),
        unknown.clone(),
        format!("Bearer {unknown} x"),
        format!("Bearer {unknown}0"),
        format!("Bearer {}", unknown.to_uppercase()),
        format!("Bearer {}", web.key),
        format!("Bearer {unknown}"),
        format!("Bearer {old}"),
        format!("Bearer {revoked}"),
    ] {
        static WAS_READ: AtomicBool = AtomicBool::new(false);

        let content = http_body_util::Full::new(Bytes::from("{}")).map_frame(|frame| {
            WAS_READ.store(true, Ordering::SeqCst);

            frame
        });
        let request = Request::put(PATH).header("authorization", &header).body(Body::new(content)).unwrap();
        let reply = test.send(request).await;

        assert_eq!((reply.status.as_u16(), reply.json()), (401, json!({ "error": "unauthorized" })), "{header}");
        assert_eq!(reply.headers["cache-control"], "private, no-store");
        assert!(!WAS_READ.load(Ordering::SeqCst));
    }

    for method in ["GET", "POST", "OPTIONS", "DELETE"] {
        let reply = test.send(Request::builder().method(method).uri(PATH).body(Body::empty()).unwrap()).await;

        assert_eq!((reply.status.as_u16(), &reply.headers["allow"]), (405, &"PUT".parse().unwrap()), "{method}");
    }
}

#[tokio::test]
async fn a_token_that_is_revoked_during_the_upload_stores_nothing() {
    let (test, web) = web().await;
    let token = token(&test, &web).await;
    let app = test.app.clone();
    let content = http_body_util::Full::new(Bytes::from(body().to_string())).map_frame(move |frame| {
        app.db.write(|tx| tx.execute("UPDATE projects SET upload_token_hash = NULL", [])).unwrap();

        frame
    });
    let request = Request::put(PATH).header("authorization", format!("Bearer {token}"));

    assert_eq!(test.send(request.body(Body::new(content)).unwrap()).await.status, 401);
    assert_eq!(test.sql("SELECT COUNT(*) FROM source_maps"), 0);
}

#[tokio::test]
async fn refuses_broken_and_oversized_uploads() {
    let (test, web) = web().await;
    let token = token(&test, &web).await;
    let with = |fields: Value| merged(body(), fields).to_string();
    let bad_map = |fields: Value| with(json!({ "map": merged(map(), fields) }));

    for (body, status, error) in [
        ("{nope".to_string(), 400, "invalid json"),
        ("[]".to_string(), 400, "invalid project, release or asset"),
        (with(json!({ "release": "" })), 400, "invalid project, release or asset"),
        (with(json!({ "release": "r".repeat(201) })), 400, "invalid project, release or asset"),
        (with(json!({ "asset": "app.js" })), 400, "invalid project, release or asset"),
        (with(json!({ "asset": "//evil.test/app.js" })), 400, "invalid project, release or asset"),
        (with(json!({ "asset": "/js/other.js" })), 400, "invalid source map"),
        (with(json!({ "map": null })), 400, "invalid source map"),
        (bad_map(json!({ "mappings": "g" })), 400, "invalid source map"),
        (bad_map(json!({ "sources": [] })), 400, "invalid source map"),
        (bad_map(json!({ "mappings": "AAAAA" })), 400, "invalid source map"),
        (bad_map(json!({ "mappings": "x".repeat(1_510_000) })), 413, "map request too large"),
    ] {
        let reply = put(&test, &token, body).await;

        assert_eq!((reply.status.as_u16(), reply.json()), (status, json!({ "error": error })));
    }

    assert_eq!(put(&test, &token, "x".repeat(3 << 20)).await.status, 413);
    assert_eq!(test.sql("SELECT COUNT(*) FROM source_maps"), 0);
}

#[tokio::test]
async fn the_owner_stores_and_reads_maps_of_any_project() {
    let (test, web) = web().await;
    let path = format!("{API}/source-maps");
    let scope = json!({ "project_id": web.id, "release": "abc", "asset": "/js/app.js" });

    assert_eq!(test.post(&path, scope.clone()).await.json(), json!({ "map": null }));
    assert_eq!(test.call("PUT", &path, Some(merged(scope.clone(), json!({ "map": map() })))).await.status, 200);

    let stored = test.post(&path, scope.clone()).await.json();

    assert_eq!(serde_json::from_str::<Value>(stored["map"].as_str().unwrap()).unwrap(), map());

    for other in [json!({ "project_id": 999 }), json!({ "release": "new" }), json!({ "asset": "/app.js" })] {
        assert_eq!(test.post(&path, merged(scope.clone(), other)).await.json(), json!({ "map": null }));
    }

    let unknown = merged(scope.clone(), json!({ "project_id": 999, "map": map() }));

    assert_eq!(test.call("PUT", &path, Some(unknown)).await.json(), json!({ "error": "unknown project" }));

    let junk = merged(scope, json!({ "project_id": "1", "map": map() }));

    assert_eq!(test.call("PUT", &path, Some(junk)).await.status, 400);
}

#[tokio::test]
async fn creates_rotates_and_revokes_a_token() {
    let (test, web) = web().await;
    let path = format!("{API}/projects/{}", web.id);
    let created = test.patch(&path, json!({ "create_upload_token": true })).await.json();
    let first = created["upload_token"].as_str().unwrap();

    assert!(first.starts_with("ooops_") && first.len() == 70);
    assert_eq!(created["has_upload_token"], true);

    // An old tab must not replace a token that works.
    let second = test.patch(&path, json!({ "create_upload_token": true, "max_issues": 7 })).await;

    assert_eq!(second.status, 409);
    assert_eq!(test.sql("SELECT max_issues FROM projects"), 2000);
    assert_eq!(put(&test, first, body()).await.status, 200);

    let both = json!({ "create_upload_token": true, "revoke_upload_token": true });

    assert_eq!(test.patch(&path, both).await.status, 400);

    let rotated = token(&test, &web).await;

    assert_eq!(put(&test, first, body()).await.status, 401);
    assert_eq!(put(&test, &rotated, body()).await.status, 200);

    // Neither the token nor its hash is in any other answer.
    let hash = test.sql("SELECT upload_token_hash FROM projects").as_str().unwrap().to_string();
    let list = test.get(&format!("{API}/projects")).await.text();

    assert!(!list.contains(&hash) && !list.contains(&rotated) && !list.contains("upload_token_hash"));

    let revoked = test.patch(&path, json!({ "revoke_upload_token": true })).await.json();

    assert_eq!((&revoked["has_upload_token"], revoked.get("upload_token")), (&json!(false), None));
    assert_eq!(put(&test, &rotated, body()).await.status, 401);
}

/// `files` maps, the first at `at` and each next one a second later.
fn add_release(test: &TestApp, project: &Project, release: &str, at: i64, files: i64, bytes: i64) {
    change(
        test,
        &format!(
            "WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i + 1 < {files})
             INSERT INTO source_maps SELECT {}, '{release}', '/' || i || '.js', {at} + i * 1000, {bytes}, '{{}}' FROM n",
            project.id
        ),
    );
}

fn releases(test: &TestApp, project: &Project) -> Vec<String> {
    let sql = format!("SELECT DISTINCT release FROM source_maps WHERE project_id = {} ORDER BY release", project.id);

    rows(test, &sql).iter().map(|row| row["release"].as_str().unwrap().to_string()).collect()
}

#[tokio::test]
async fn one_release_cannot_take_the_store() {
    let (test, web) = web().await;
    let token = token(&test, &web).await;

    add_release(&test, &web, "files", 0, 300, 100);
    add_release(&test, &web, "bytes", 0, 1, 6 * MIB - 10);

    for (release, status) in [("files", 429), ("bytes", 429), ("next", 200)] {
        let reply = put(&test, &token, merged(body(), json!({ "release": release }))).await;

        assert_eq!(reply.status, status, "{release}");
    }
}

#[tokio::test]
async fn a_full_store_has_room_again_after_the_next_check() {
    for (count, files, bytes) in [(8, 1, 12 * MIB), (6, 750, 100)] {
        let (test, web) = web().await;
        let token = token(&test, &web).await;

        // The cleanup of today is done.
        tick(&test).await;

        for index in 1..=count {
            add_release(&test, &web, &format!("old{index}"), index, files, bytes);
        }

        let refused = put(&test, &token, body()).await;

        assert_eq!(refused.json(), json!({ "error": "map quota reached or project removed" }));
        test.advance(5 * MINUTE);
        tick(&test).await;
        assert_eq!(releases(&test, &web), [count - 2, count - 1, count].map(|index| format!("old{index}")));
        assert_eq!(put(&test, &token, body()).await.status, 200);
    }
}

#[tokio::test]
async fn no_map_is_stored_over_the_storage_limit() {
    let mut test = TestApp::with(|config| config.max_db_bytes = 1).await;

    test.log_in(PASSWORD).await;

    let web = project(&test, json!({ "name": "web" })).await;
    let token = token(&test, &web).await;
    let reply = put(&test, &token, body()).await;

    assert_eq!((reply.status.as_u16(), reply.json()), (429, json!({ "error": "storage reserved for ingest" })));
}

#[tokio::test]
async fn the_storage_limit_holds_between_two_uploads() {
    let mut test = TestApp::with(|config| config.max_db_bytes = 1 << 20).await;

    test.log_in(PASSWORD).await;

    let web = project(&test, json!({ "name": "web" })).await;
    let token = token(&test, &web).await;
    let large = |release: &str| {
        let map = merged(map(), json!({ "names": ["n".repeat(500_000)] }));

        merged(body(), json!({ "release": release, "map": map }))
    };

    event(&test, &web, json!({}), json!({})).await;
    assert_eq!(put(&test, &token, large("1")).await.status, 200);
    assert_eq!(put(&test, &token, large("2")).await.json(), json!({ "error": "storage reserved for ingest" }));
    assert!(test.app.db.used_bytes().unwrap() < 1 << 20);

    // Errors see it at once too.
    change(&test, "INSERT INTO state VALUES ('x', hex(zeroblob(400000)))");
    event(&test, &web, json!({ "fp": "aaaaaaaa" }), json!({})).await;
    assert_eq!(test.sql("SELECT COUNT(*) FROM issues"), 1);
}

#[tokio::test]
async fn the_cleanup_never_leaves_a_part_of_a_release() {
    let (test, web) = web().await;

    // 3,390 files, a little over the target of 3,375.
    for (index, files) in [(1, 300), (2, 1500), (3, 1590)] {
        add_release(&test, &web, &format!("r{index}"), index, files, 1);
    }

    tick(&test).await;
    assert_eq!(releases(&test, &web), ["r2", "r3"]);
    assert_eq!(test.sql("SELECT COUNT(*) FROM source_maps"), 3090);
}

#[tokio::test]
async fn the_cleanup_keeps_the_newest_releases_of_each_project() {
    let (test, web) = web().await;
    let quiet = project(&test, json!({ "name": "quiet" })).await;
    let gone = project(&test, json!({ "name": "gone" })).await;

    add_release(&test, &quiet, "only", START - 300 * DAY, 1, 24 * MIB);

    for (index, release) in ["r1", "r2", "r3", "r4"].iter().enumerate() {
        add_release(&test, &web, release, START - (9 - index as i64) * DAY, 2, 12 * MIB);
    }

    add_release(&test, &gone, "gone", START, 60, 1);
    change(&test, &format!("DELETE FROM projects WHERE id = {}", gone.id));
    // A map that arrives late does not make its release newer.
    change(&test, &format!("INSERT INTO source_maps VALUES ({}, 'r1', '/late.js', {START}, 1, '{{}}')", web.id));
    tick(&test).await;

    // r1 is the fourth. Without r2, exactly 72 MiB stay. The old one is the newest of its project.
    assert_eq!(releases(&test, &web), ["r3", "r4"]);
    assert_eq!(releases(&test, &quiet), ["only"]);
    assert!(releases(&test, &gone).is_empty());
}

#[tokio::test]
async fn the_cleanup_deletes_what_is_past_its_time_once_a_day() {
    let (test, web) = web().await;
    let today = START / DAY;
    let add = |fp: &str, last_seen: i64, ignore_until: i64| {
        change(
            &test,
            &format!(
                "INSERT INTO issues (project_id, fingerprint, level, message, count, first_seen, last_seen, ignore_until)
                 VALUES ({}, '{fp}', 'error', 'm', 1, 1, {last_seen}, {ignore_until});
                 INSERT INTO issue_daily SELECT issues.id, {today} - n.value, 1 FROM issues, json_each('[0, 89, 90]') n
                   WHERE fingerprint = '{fp}';
                 INSERT INTO samples SELECT id, 0, 1, NULL, NULL, '{{}}' FROM issues WHERE fingerprint = '{fp}';
                 UPDATE projects SET issue_count = issue_count + 1",
                web.id
            ),
        );
    };
    let left = || rows(&test, "SELECT fingerprint FROM issues ORDER BY fingerprint").len();

    add("old", START - 91 * DAY, 0);
    add("ignored", START - 91 * DAY, START + DAY);
    add("recent", START - 89 * DAY, 0);
    change(&test, &format!("INSERT INTO usage_daily (day, project_id) VALUES ({0} - 30, 1), ({0} - 29, 1)", today));
    tick(&test).await;

    assert_eq!(left(), 2);
    assert_eq!(test.sql("SELECT issue_count FROM projects"), 2);
    assert_eq!(test.sql("SELECT COUNT(*) FROM samples"), 2);
    assert_eq!(rows(&test, "SELECT DISTINCT day FROM issue_daily ORDER BY day").len(), 2);
    assert_eq!(test.sql("SELECT COUNT(*) FROM usage_daily"), 1);

    // Again at 03:00 UTC, and not before.
    add("old", START - 91 * DAY, 0);
    test.set_now(START + 15 * HOUR - 1);
    tick(&test).await;
    assert_eq!(left(), 3);
    test.advance(1);
    tick(&test).await;
    assert_eq!(left(), 2);
}

#[tokio::test]
async fn the_cleanup_finishes_a_project_delete_that_stopped() {
    let (test, web) = web().await;

    tick(&test).await;
    event(&test, &web, json!({ "sample": { "n": 1 } }), json!({})).await;
    // As the first step of a delete leaves it, and a cleanup that stopped too.
    change(&test, "DELETE FROM projects; UPDATE state SET value = '1' WHERE key = 'errors.cleanup_at'");
    test.advance(5 * MINUTE);
    tick(&test).await;
    assert_eq!(test.sql("SELECT (SELECT COUNT(*) FROM issues) + (SELECT COUNT(*) FROM samples)"), 0);
}

/// The samples as an assistant gets them.
async fn details(test: &TestApp, project: &Project) -> Vec<Value> {
    let answer = pagepatrol::errors::issues::get(&test.app, issue(test, FP)["id"].as_i64().unwrap()).unwrap();
    let samples = answer["samples"].as_array().unwrap();

    pagepatrol::errors::trace::sample_details(&test.app, project.id, samples).await.unwrap()
}

async fn sample(test: &TestApp, project: &Project, release: Value, data: Value) {
    event(test, project, json!({ "sample": data }), json!({ "release": release })).await;
    test.advance(HOUR);
}

#[tokio::test]
async fn an_assistant_reads_the_original_places_of_a_stack() {
    let (test, web) = web().await;
    let token = token(&test, &web).await;
    let map = json!({ "version": 3, "sources": ["src/cart.ts"], "names": ["render"], "mappings": "AAAAA,KAEG;AACA" });

    put(&test, &token, json!({ "release": "one", "asset": "/js/app.js", "map": map })).await;

    let stack = "Error: failed\n    at fn (https://untrusted.test/js/app.js:1:1)\n    at native\nCaused by: x\nb@/js/app.js:1:9\n    at /js/app.js:7:1\n    at /js/other.js:1:1";
    let data = json!({
        "stack": stack, "url": "https://user:password@site.test/shop?secret#fragment", "user_agent": "bingbot",
        "tags": { "key": "private" },
    });

    sample(&test, &web, json!("one"), data).await;
    sample(&test, &web, json!("two"), json!({ "stack": "at /js/app.js:1:1" })).await;
    sample(&test, &web, json!(null), json!({ "n": 1 })).await;

    let details = details(&test, &web).await;

    assert_eq!(
        details[2],
        json!({
            "ts": START, "release": "one", "environment": "test", "stack": stack, "context": { "bot": "bingbot" },
            "url": "https://site.test/shop",
            "mapped_stack": "Error: failed\n    at fn (src/cart.ts:1:1) [render]\n    at native\nCaused by: x\nb@src/cart.ts:3:4\n    at /js/app.js:7:1\n    at /js/other.js:1:1",
            "map_lookup_failed": false,
        })
    );
    // A release without this map keeps its raw stack, which is not a failure.
    assert_has(&details[1], json!({ "mapped_stack": null, "map_lookup_failed": false }));
    assert_eq!(details[0], json!({ "ts": START + 2 * HOUR, "release": null, "environment": "test", "stack": null }));
}

#[tokio::test]
async fn an_unreadable_map_or_too_many_keep_the_raw_stack() {
    let (test, web) = web().await;
    let add = |asset: &str, payload: Value| {
        let sql = "INSERT INTO source_maps VALUES (?, 'one', ?, 0, 1, ?)";

        test.app.db.write(|tx| tx.execute(sql, (web.id, asset, payload.to_string()))).unwrap();
    };
    let map = |mappings: &str| json!({ "version": 3, "sources": ["a.ts"], "names": ["n".repeat(2000)], "mappings": mappings });

    add("/broken.js", map("AAAAA,g"));
    add("/long.js", map("AAAAA"));

    for index in 0..7 {
        add(&format!("/{index}.js"), map("AAAA"));
    }

    let long = vec!["at /long.js:1:1"; 100].join("\n");
    let many = Vec::from_iter((0..7).map(|index| format!("at /{index}.js:1:1"))).join("\n");

    sample(&test, &web, json!("one"), json!({ "stack": "at /broken.js:1:1" })).await;
    assert_has(&details(&test, &web).await[0], json!({ "mapped_stack": null, "map_lookup_failed": true }));
    sample(&test, &web, json!("one"), json!({ "stack": long })).await;
    assert_has(&details(&test, &web).await[0], json!({ "mapped_stack": null, "map_lookup_failed": true }));
    // Six scripts are mapped, the seventh stays raw.
    sample(&test, &web, json!("one"), json!({ "stack": many })).await;
    change(&test, "DELETE FROM samples WHERE slot < 2");

    let details = details(&test, &web).await.remove(0);

    assert_eq!(details["map_lookup_failed"], true);
    assert!(details["mapped_stack"].as_str().unwrap().ends_with("at a.ts:1:1\nat /6.js:1:1"));
}

#[tokio::test]
async fn a_stack_made_to_be_slow_is_mapped_in_part() {
    let (test, web) = web().await;
    let token = token(&test, &web).await;

    put(&test, &token, body()).await;

    let stack = Vec::from_iter((1..=250).map(|column| format!("at /js/app.js:1:{column}"))).join("\n");

    sample(&test, &web, json!("abc"), json!({ "stack": stack })).await;

    let details = details(&test, &web).await.remove(0);
    let mapped = Vec::from_iter(details["mapped_stack"].as_str().unwrap().lines());

    assert_eq!(mapped.iter().filter(|line| line.starts_with("at src/app.ts:1:")).count(), 200);
    assert_eq!(mapped[249], "at /js/app.js:1:250");
    assert_eq!(details["map_lookup_failed"], true);
}
