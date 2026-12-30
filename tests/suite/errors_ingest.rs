use crate::common::{START, TestApp};
use crate::errors_common::*;
use axum::body::Body;
use axum::http::Request;
use pagepatrol::errors::client_version::LATEST;
use serde_json::{Value, json};

const OTHER: &str = "aaaaaaaaaaaaaaaa";

fn samples(test: &TestApp) -> Vec<(i64, Value)> {
    rows(test, "SELECT slot, data FROM samples ORDER BY slot")
        .into_iter()
        .map(|row| {
            (row["slot"].as_i64().unwrap(), serde_json::from_str::<Value>(row["data"].as_str().unwrap()).unwrap())
        })
        .collect()
}

#[tokio::test]
async fn any_website_can_send_and_read_the_answer() {
    let (test, web) = web().await;
    let reply = send(&test, &web, &[item(json!({}))], json!({})).await;

    assert_eq!((reply.status.as_u16(), reply.json()), (202, json!({ "accepted": 1 })));
    assert_eq!(reply.headers["access-control-allow-origin"], "*");
    assert_eq!(reply.headers["access-control-expose-headers"], "Retry-After");

    let options = Request::options("/api/ingest?key=x").body(Body::empty()).unwrap();
    let preflight = test.send(options).await;

    assert_eq!(preflight.status, 204);
    assert_eq!(preflight.headers["access-control-allow-origin"], "*");
    assert_eq!(preflight.headers["access-control-allow-methods"], "POST");
    assert_eq!(preflight.headers["access-control-allow-headers"], "Content-Type");
    assert_eq!(preflight.headers["access-control-max-age"], "86400");

    let read = test.send(Request::get("/api/ingest").body(Body::empty()).unwrap()).await;

    assert_eq!((read.status.as_u16(), read.json()), (405, json!({ "error": "method not allowed" })));

    let health = test.send(Request::get("/api/health").body(Body::empty()).unwrap()).await;

    assert_eq!((health.status.as_u16(), health.json()), (200, json!({ "ok": true })));
}

#[tokio::test]
async fn refuses_unknown_keys_and_broken_batches() {
    let (test, web) = web().await;
    let good = json!({ "items": [item(json!({}))] }).to_string();

    for key in ["", "abc", &"A".repeat(32), &"g".repeat(32), &"a".repeat(33), &"f".repeat(32)] {
        let reply = post_raw(&test, key, good.clone()).await;

        assert_eq!((reply.status.as_u16(), reply.json()), (401, json!({ "error": "unknown key" })), "{key}");
        assert_eq!(reply.headers["access-control-allow-origin"], "*");
    }

    let many: Vec<Value> = (0..51).map(|number| item(json!({ "fp": format!("{number:016x}") }))).collect();
    let with = |fields: Value| json!({ "items": [item(fields)] }).to_string();
    let bad = [
        ("{not json".to_string(), "bad json"),
        ("[]".to_string(), "body must be an object"),
        (json!({ "items": "nope" }).to_string(), "items must be an array of 1 to 50"),
        (json!({ "items": [] }).to_string(), "items must be an array of 1 to 50"),
        (json!({ "items": many }).to_string(), "items must be an array of 1 to 50"),
        (json!({ "items": [null] }).to_string(), "item must be an object"),
        (with(json!({ "fp": "XYZ" })), "bad fp"),
        (with(json!({ "fp": "abc" })), "bad fp"),
        (with(json!({ "fp": "a".repeat(65) })), "bad fp"),
        (with(json!({ "level": "fatal" })), "bad level"),
        (with(json!({ "count": 0 })), "bad count"),
        (with(json!({ "count": 1.5 })), "bad count"),
        (with(json!({ "count": 1_000_001 })), "bad count"),
        (with(json!({ "count": "3" })), "bad count"),
        (with(json!({ "message": 42 })), "bad message"),
        (with(json!({ "type": 42 })), "bad type"),
        (with(json!({ "visits": -1 })), "bad visits"),
        (with(json!({ "visits": 2 })), "bad visits"),
        (with(json!({ "visits": 0.5 })), "bad visits"),
        (with(json!({ "visits": true })), "bad visits"),
    ];

    for (body, error) in bad {
        let reply = post_raw(&test, &web.key, body.clone()).await;

        assert_eq!((reply.status.as_u16(), reply.json()), (400, json!({ "error": error })), "{body:.80}");
    }

    let large = post_raw(&test, &web.key, with(json!({ "message": "x".repeat(70_000) }))).await;

    assert_eq!((large.status.as_u16(), large.json()), (413, json!({ "error": "body too large" })));
    assert_eq!(large.headers["access-control-allow-origin"], "*");
    assert_eq!(test.sql("SELECT COUNT(*) FROM issues"), 0);
}

#[tokio::test]
async fn takes_text_that_javascript_cut_in_half_an_emoji() {
    let (test, web) = web().await;
    let body = json!({ "items": [item(json!({ "message": "HALF", "sample": { "stack": "HALF" } }))] });
    let reply = post_raw(&test, &web.key, body.to_string().replace("HALF", "a\\ud83d")).await;

    assert_eq!(reply.status, 202);
    assert_eq!(issue(&test, FP)["message"], "a\u{fffd}");
    assert_eq!(samples(&test), [(0, json!({ "stack": "a\u{fffd}" }))]);
}

#[tokio::test]
async fn cuts_long_text_and_drops_a_large_sample() {
    let (test, web) = web().await;
    let long = json!({ "message": "m".repeat(1500), "type": "T".repeat(300), "sample": { "stack": "s".repeat(9000) } });

    event(&test, &web, long, json!({ "release": "r".repeat(201), "environment": "e".repeat(201) })).await;

    let issue = issue(&test, FP);

    assert_eq!(issue["message"].as_str().unwrap().len(), 1000);
    assert_eq!(issue["type"].as_str().unwrap().len(), 200);
    assert_has(&issue, json!({ "sample_seq": 0, "last_release": null, "environments": "[]" }));
    assert!(samples(&test).is_empty());
}

#[tokio::test]
async fn adds_repeats_to_one_issue_for_each_project() {
    let (test, web) = web().await;
    let api = project(&test, json!({ "name": "api" })).await;
    let batch = [
        item(json!({ "count": 2, "first_ts": START - 1000, "last_ts": START - 500, "sample": { "stack": "first" } })),
        item(json!({ "count": 3, "first_ts": START - 2000, "last_ts": START, "sample": { "stack": "second" } })),
    ];

    assert_eq!(send(&test, &web, &batch, json!({})).await.json(), json!({ "accepted": 1 }));
    assert_has(&issue(&test, FP), json!({ "count": 5, "first_seen": START - 2000, "last_seen": START }));
    assert_eq!(samples(&test), [(0, json!({ "stack": "first" }))]);

    test.advance(MINUTE);
    event(&test, &web, json!({ "count": 2 }), json!({ "release": "1.0.1" })).await;
    assert_has(
        &issue(&test, FP),
        json!({
            "count": 7, "first_seen": START - 2000, "last_seen": START + MINUTE,
            "first_release": "1.0.0", "last_release": "1.0.1",
        }),
    );

    event(&test, &api, json!({}), json!({})).await;
    assert_eq!(rows(&test, "SELECT count FROM issues ORDER BY id"), [json!({ "count": 7 }), json!({ "count": 1 })]);

    // The clock of a client can be wrong by years.
    event(&test, &web, json!({ "fp": OTHER, "first_ts": 5, "last_ts": START + 10 * DAY }), json!({})).await;
    assert_has(&issue(&test, OTHER), json!({ "first_seen": START + MINUTE - DAY, "last_seen": START + MINUTE }));
}

#[tokio::test]
async fn keeps_three_samples_at_most_one_an_hour() {
    let (test, web) = web().await;

    event(&test, &web, json!({ "sample": { "n": 0 } }), json!({})).await;
    test.advance(HOUR - 1);
    event(&test, &web, json!({ "sample": { "n": 9 } }), json!({})).await;
    assert_eq!(samples(&test), [(0, json!({ "n": 0 }))]);
    test.advance(1);

    for n in 1..5 {
        event(&test, &web, json!({ "sample": { "n": n } }), json!({})).await;
        test.advance(HOUR);
    }

    assert_eq!(samples(&test), [(0, json!({ "n": 3 })), (1, json!({ "n": 4 })), (2, json!({ "n": 2 }))]);
}

#[tokio::test]
async fn counts_events_for_each_utc_day() {
    let (test, web) = web().await;

    event(&test, &web, json!({ "count": 2 }), json!({})).await;
    event(&test, &web, json!({ "count": 3 }), json!({})).await;
    test.advance(DAY);
    event(&test, &web, json!({ "count": 5 }), json!({})).await;

    let days = rows(&test, "SELECT day, count FROM issue_daily ORDER BY day");

    assert_eq!(days, [json!({ "day": START / DAY, "count": 5 }), json!({ "day": START / DAY + 1, "count": 5 })]);
}

#[tokio::test]
async fn a_batch_over_the_daily_items_is_refused_whole() {
    let test = crate::common::owner().await;
    let web = project(&test, json!({ "name": "web", "daily_item_cap": 3 })).await;
    let fps = ["00000001", "00000002", "00000003"].map(|fp| item(json!({ "fp": fp, "count": 500 })));

    assert_eq!(send(&test, &web, &fps[..2], json!({})).await.status, 202);

    let refused = send(&test, &web, &fps[1..], json!({})).await;

    assert_eq!(refused.status, 429);
    assert_eq!(refused.headers["retry-after"], (12 * 3600).to_string());
    assert_eq!(refused.headers["access-control-allow-origin"], "*");
    assert_eq!(refused.json(), json!({ "error": "project daily item cap reached", "retry_after": 12 * 3600 }));
    assert_eq!(test.sql("SELECT COUNT(*) FROM issues"), 2);

    // A smaller batch still fits, and other projects go on.
    assert_eq!(send(&test, &web, &fps[2..], json!({})).await.status, 202);
    assert_eq!(send(&test, &web, &fps[2..], json!({})).await.status, 429);

    let api = project(&test, json!({ "name": "api" })).await;

    assert_eq!(send(&test, &api, &fps, json!({})).await.status, 202);
    test.advance(DAY);
    assert_eq!(send(&test, &web, &fps, json!({})).await.status, 202);
}

#[tokio::test]
async fn new_issues_over_a_limit_are_dropped_and_counted() {
    let test = crate::common::owner().await;
    let caps = json!({ "name": "web", "daily_new_issue_cap": 2, "max_issues": 3, "daily_item_cap": 7 });
    let web = project(&test, caps).await;
    let fps = ["00000001", "00000002", "00000003", "00000004"].map(|fp| item(json!({ "fp": fp })));

    // An old event counts for the day it arrives.
    event(&test, &web, json!({ "fp": "00000001", "first_ts": 0, "last_ts": 0 }), json!({})).await;

    let reply = send(&test, &web, &fps[..3], json!({})).await;

    assert_eq!((reply.status.as_u16(), reply.json()), (202, json!({ "accepted": 2, "dropped": 1 })));
    assert_eq!(
        rows(&test, "SELECT items, dropped, new_issues FROM usage_daily"),
        [json!({ "items": 3, "dropped": 1, "new_issues": 2 })]
    );

    // Dropped ones count as items too: 4 and 4 more are over 7.
    assert_eq!(send(&test, &web, &fps, json!({})).await.status, 429);

    test.advance(DAY);
    assert_eq!(send(&test, &web, &fps, json!({})).await.json(), json!({ "accepted": 3, "dropped": 1 }));
    assert_eq!(test.sql("SELECT issue_count FROM projects"), 3);
}

#[tokio::test]
async fn over_the_storage_limit_known_issues_are_only_counted() {
    let mut test = TestApp::with(|config| config.max_db_bytes = 1).await;

    test.log_in(crate::common::PASSWORD).await;

    let web = project(&test, json!({ "name": "web" })).await;

    change(
        &test,
        &format!(
            "INSERT INTO issues (project_id, fingerprint, level, message, status, count, first_seen, last_seen)
             VALUES ({}, '{FP}', 'error', 'm', 'resolved', 1, 1, 1)",
            web.id
        ),
    );

    let batch = [item(json!({ "sample": { "n": 1 } })), item(json!({ "fp": OTHER }))];

    assert_eq!(send(&test, &web, &batch, json!({})).await.json(), json!({ "accepted": 1, "dropped": 1 }));
    assert_has(&issue(&test, FP), json!({ "count": 2, "status": "open", "sample_seq": 0, "last_sample_at": 0 }));
    assert_eq!(test.sql("SELECT (SELECT COUNT(*) FROM samples) + (SELECT COUNT(*) FROM issue_daily)"), 0);
}

#[tokio::test]
async fn an_old_tab_does_not_reopen_a_resolved_issue() {
    let (test, web) = web().await;

    event(&test, &web, json!({ "sample": { "n": 1 } }), json!({})).await;
    test.advance(10 * MINUTE);
    patch_issue(&test, FP, json!({ "status": "resolved" })).await;
    test.advance(10 * MINUTE);

    // Opened before the resolve, and at its very moment.
    for age in [15 * MINUTE, 10 * MINUTE] {
        event(&test, &web, json!({ "sample": { "n": 2 } }), json!({ "age": age })).await;
    }

    assert_has(
        &issue(&test, FP),
        json!({
            "status": "resolved", "count": 3, "regressed_at": null, "alert": null, "sample_seq": 1,
            "resolved_at": START + 10 * MINUTE,
        }),
    );

    // Resolved again: the first time stays, so a tab from in between brings it back.
    patch_issue(&test, FP, json!({ "status": "resolved" })).await;
    event(&test, &web, json!({ "sample": { "n": 3 } }), json!({ "age": 5 * MINUTE })).await;

    let returned = issue(&test, FP);

    assert_has(
        &returned,
        json!({ "status": "open", "regressed_at": START + 20 * MINUTE, "resolved_at": null, "sample_seq": 2 }),
    );
    assert_eq!(returned["alert"].as_str().unwrap().len(), 32);
}

#[tokio::test]
async fn an_event_without_a_usable_age_reopens() {
    for extra in [json!({}), json!({ "age": -1 }), json!({ "age": "900000" })] {
        let (test, web) = web().await;

        event(&test, &web, json!({}), json!({})).await;
        patch_issue(&test, FP, json!({ "status": "resolved" })).await;
        event(&test, &web, json!({}), extra.clone()).await;
        assert_eq!(issue(&test, FP)["status"], "open", "{extra}");
    }
}

#[tokio::test]
async fn an_ignored_issue_opens_at_its_limit() {
    let (test, web) = web().await;
    let ignored = json!({ "status": "ignored", "sample_seq": 1, "alert": null });
    let open = json!({ "status": "open", "ignore_until": null, "ignore_count": null, "regressed_at": null });

    event(&test, &web, json!({ "sample": { "n": 1 } }), json!({})).await;

    // Without a limit: never.
    patch_issue(&test, FP, json!({ "status": "ignored" })).await;
    test.advance(20 * DAY);
    event(&test, &web, json!({ "count": 1_000_000, "sample": { "n": 2 } }), json!({})).await;
    assert_has(&issue(&test, FP), ignored.clone());

    // With the event that reaches the number.
    patch_issue(&test, FP, json!({ "status": "ignored", "ignore_events": 100, "ignore_days": 7 })).await;
    event(&test, &web, json!({ "count": 99, "sample": { "n": 3 } }), json!({})).await;
    assert_has(&issue(&test, FP), ignored.clone());
    event(&test, &web, json!({ "sample": { "n": 4 } }), json!({})).await;
    assert_has(&issue(&test, FP), open.clone());
    assert_has(&issue(&test, FP), json!({ "sample_seq": 2, "ignore_ended_at": START + 20 * DAY }));
    assert!(issue(&test, FP)["alert"].is_string());

    // With the first event after the time.
    patch_issue(&test, FP, json!({ "status": "ignored", "ignore_days": 7 })).await;
    test.advance(7 * DAY - 1);
    event(&test, &web, json!({}), json!({})).await;
    assert_eq!(issue(&test, FP)["status"], "ignored");
    test.advance(1);
    event(&test, &web, json!({}), json!({})).await;
    assert_has(&issue(&test, FP), open);
}

#[tokio::test]
async fn adds_up_page_visits_and_says_since_when() {
    let (test, web) = web().await;

    event(&test, &web, json!({ "count": 500 }), json!({})).await;
    assert_has(&issue(&test, FP), json!({ "visits": null, "visits_since": null, "visit_events": 0 }));
    test.advance(MINUTE);
    event(&test, &web, json!({ "count": 40, "visits": 1 }), json!({})).await;
    test.advance(MINUTE);
    send(&test, &web, &[item(json!({ "visits": 1 })), item(json!({ "visits": 0 })), item(json!({}))], json!({})).await;
    assert_has(
        &issue(&test, FP),
        json!({ "count": 543, "visits": 2, "visits_since": START + MINUTE, "visit_events": 42 }),
    );

    // Its first visit may have been in an event that found no room.
    event(&test, &web, json!({ "fp": OTHER, "visits": 0 }), json!({})).await;
    assert_eq!(issue(&test, OTHER)["visits"], 1);
}

#[tokio::test]
async fn keeps_ten_environments_with_any_name() {
    let (test, web) = web().await;
    let odd = "a\",\"b' \\ \n é";
    let stored = || serde_json::from_str::<Vec<String>>(issue(&test, FP)["environments"].as_str().unwrap()).unwrap();

    for environment in [json!(odd), json!("staging"), json!(odd), json!(null), json!(""), json!(7)] {
        event(&test, &web, json!({}), json!({ "environment": environment })).await;
    }

    assert_eq!(stored(), [odd, "staging"]);

    for index in 0..12 {
        event(&test, &web, json!({}), json!({ "environment": format!("preview-{index}") })).await;
    }

    assert_eq!(stored().len(), 10);
}

#[tokio::test]
async fn an_issue_is_quiet_until_a_chosen_environment_has_it() {
    let (test, web) = web().await;
    let staging = json!({ "environment": "staging" });
    let production = json!({ "environment": "production" });
    let marked = |fp: &str| (issue(&test, fp)["alert"].is_string(), issue(&test, fp)["quiet"].as_i64().unwrap());

    test.patch(&format!("{API}/projects/{}", web.id), json!({ "alert_environments": ["production"] })).await;
    event(&test, &web, json!({ "sample": { "n": 1 } }), staging.clone()).await;
    assert_eq!(marked(FP), (false, 1));
    // With a sample of the event that causes the email.
    event(&test, &web, json!({ "sample": { "n": 2 } }), production.clone()).await;
    assert_eq!(marked(FP), (true, 0));
    assert_eq!(issue(&test, FP)["sample_seq"], 2);
    // Nothing says that this one should not.
    event(&test, &web, json!({ "fp": OTHER }), json!({ "environment": null })).await;
    assert_eq!(marked(OTHER), (true, 0));

    // It returns on staging without an email. An old tab in production does not make it speak, a new one does.
    test.advance(MINUTE);
    patch_issue(&test, FP, json!({ "status": "resolved" })).await;
    test.advance(MINUTE);
    event(&test, &web, json!({}), staging).await;
    assert_has(&issue(&test, FP), json!({ "status": "open", "resolved_at": START + MINUTE }));
    assert_eq!(marked(FP), (false, 1));
    event(&test, &web, json!({}), merged(production.clone(), json!({ "age": 90_000 }))).await;
    assert_eq!(marked(FP), (false, 1));
    event(&test, &web, json!({}), merged(production, json!({ "age": 10_000 }))).await;
    assert_eq!(marked(FP), (true, 0));
    assert_eq!(issue(&test, FP)["resolved_at"], Value::Null);
}

#[tokio::test]
async fn info_never_waits_for_an_email() {
    let (test, web) = web().await;

    event(&test, &web, json!({ "level": "info" }), json!({})).await;
    patch_issue(&test, FP, json!({ "status": "resolved" })).await;
    event(&test, &web, json!({ "level": "info" }), json!({})).await;
    assert_has(&issue(&test, FP), json!({ "status": "open", "alert": null }));
}

#[tokio::test]
async fn resolved_in_the_next_release_waits_for_an_unknown_release() {
    let (test, web) = web().await;
    let release = |release: &str, age: i64| json!({ "release": release, "age": age });
    let add_map = |release: &str, at: i64| {
        change(&test, &format!("INSERT INTO source_maps VALUES ({}, '{release}', '/a.js', {at}, 2, '{{}}')", web.id));
    };

    event(&test, &web, json!({}), release("r1", 0)).await;
    test.advance(HOUR);
    event(&test, &web, json!({ "fp": OTHER }), release("r3", 0)).await;
    // r2 is live without any error so far. r4 was uploaded a moment ago, so its deploy still runs.
    add_map("r2", START + 30 * MINUTE);
    add_map("r4", START + 55 * MINUTE);

    let answer = patch_issue(&test, FP, json!({ "status": "resolved", "next_release": true })).await.json();

    assert_has(&answer, json!({ "ok": true, "status": "resolved", "resolved_after": "r3" }));
    assert_eq!(issue(&test, FP)["resolved_releases"], r#"["r3","r2","r1"]"#);
    test.advance(HOUR);

    for (known, age) in [("r1", MINUTE), ("r2", MINUTE), ("r3", MINUTE)] {
        event(&test, &web, json!({}), release(known, age)).await;
    }

    // Without a release the start of the page tells.
    event(&test, &web, json!({}), json!({ "release": null, "age": 2 * HOUR })).await;
    assert_has(&issue(&test, FP), json!({ "status": "resolved", "count": 5 }));

    // Also from a page that was already open.
    event(&test, &web, json!({}), release("r4", 90 * MINUTE)).await;
    assert_has(&issue(&test, FP), json!({ "status": "open", "resolved_releases": null }));
}

#[tokio::test]
async fn remembers_the_100_newest_releases() {
    let (test, web) = web().await;
    let pairs = Value::from_iter((0..100).map(|number| json!([format!("o{number}"), number])));

    change(&test, &format!("UPDATE projects SET releases = '{pairs}'"));
    event(&test, &web, json!({}), json!({ "release": "r1" })).await;
    event(&test, &web, json!({}), json!({ "release": "r1" })).await;

    let releases: Value = serde_json::from_str(test.sql("SELECT releases FROM projects").as_str().unwrap()).unwrap();

    assert_eq!(releases.as_array().unwrap().len(), 100);
    assert_eq!((&releases[0], &releases[99]), (&json!(["o1", 1]), &json!(["r1", START])));
}

#[tokio::test]
async fn an_issue_grows_at_five_times_its_busiest_day() {
    let (test, web) = web().await;
    let grown = || (issue(&test, FP)["alert"].is_string(), issue(&test, FP)["grown_at"].clone());
    let clear = || change(&test, "UPDATE issues SET alert = NULL");

    event(&test, &web, json!({ "count": 9000 }), json!({})).await;
    clear();
    test.advance(5 * DAY);
    event(&test, &web, json!({ "count": 40 }), json!({})).await;
    test.advance(3 * DAY);
    // The 9,000 are more than 7 days ago now.
    event(&test, &web, json!({ "count": 199 }), json!({})).await;
    assert_eq!(grown(), (false, Value::Null));
    event(&test, &web, json!({}), json!({})).await;
    assert_eq!(grown(), (true, json!(START + 8 * DAY)));
    assert_eq!(issue(&test, FP)["grown_from"], 40);

    // Once a day, and the next day compares with this one.
    clear();
    event(&test, &web, json!({ "count": 9800 }), json!({})).await;
    assert!(!grown().0);
    test.advance(DAY);
    event(&test, &web, json!({ "count": 49_999 }), json!({})).await;
    assert!(!grown().0);
    event(&test, &web, json!({}), json!({})).await;
    assert!(grown().0);
}

#[tokio::test]
async fn growth_leaves_out_small_new_and_ignored_issues() {
    let (test, web) = web().await;

    // New since less than a day.
    event(&test, &web, json!({ "count": 5000 }), json!({})).await;
    assert_eq!(issue(&test, FP)["grown_at"], Value::Null);

    event(&test, &web, json!({ "fp": OTHER }), json!({})).await;
    test.advance(10 * DAY);
    event(&test, &web, json!({ "fp": OTHER, "count": 99 }), json!({})).await;
    assert_eq!(issue(&test, OTHER)["grown_at"], Value::Null);
    event(&test, &web, json!({ "fp": OTHER }), json!({})).await;
    assert_eq!(issue(&test, OTHER)["grown_at"], START + 10 * DAY);

    patch_issue(&test, FP, json!({ "status": "ignored" })).await;
    event(&test, &web, json!({ "count": 5000 }), json!({})).await;
    assert_eq!(issue(&test, FP)["grown_at"], Value::Null);
}

#[tokio::test]
async fn knows_the_newest_client_of_the_last_month() {
    let (mut test, web) = web().await;
    let client = async |test: &TestApp| {
        let list = test.get(&format!("{API}/projects")).await.json();

        (list["projects"][0]["client"].clone(), list["projects"][0]["client_outdated"].clone())
    };

    assert_eq!(client(&test).await, (Value::Null, json!(false)));

    for sdk in [
        json!("ooops-js/0.2.0"),
        json!("ooops-js/0.1.9"),
        json!("ooops-js/999.0.0"),
        json!("ooops-js/0.1"),
        json!("other/0.6.0"),
        json!(7),
    ] {
        event(&test, &web, json!({}), json!({ "sdk": sdk })).await;
    }

    assert_eq!(client(&test).await, (json!("0.2.0"), json!(true)));
    test.advance(DAY);
    event(&test, &web, json!({}), json!({ "sdk": format!("ooops-js/{LATEST}") })).await;
    assert_eq!(client(&test).await, (json!(LATEST), json!(false)));
    test.advance(30 * DAY);
    test.log_in(crate::common::PASSWORD).await;
    assert_eq!(client(&test).await, (Value::Null, json!(false)));
}

#[tokio::test]
async fn the_size_of_a_sample_is_that_of_its_content() {
    let (test, web) = web().await;
    let escaped = r"\u0061".repeat(1400);
    let body = format!(
        "\u{feff}{{\"items\": [{{\"fp\": \"{FP}\", \"level\": \"error\", \"message\": \"m\", \"count\": 1,
           \"sample\": {{ \"stack\": \"{escaped}\" }}}}]}}"
    );

    assert_eq!(post_raw(&test, &web.key, body).await.status, 202);
    assert_eq!(samples(&test), [(0, json!({ "stack": "a".repeat(1400) }))]);

    // Nobody could read it back.
    let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
    let body = format!(r#"{{"items":[{{"fp":"bbbbbbbb","level":"error","message":"m","count":1,"sample":{deep}}}]}}"#);

    assert_eq!(post_raw(&test, &web.key, body).await.status, 202);
    assert_eq!(samples(&test).len(), 1);
}
