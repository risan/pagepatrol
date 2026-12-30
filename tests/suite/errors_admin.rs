use crate::common::{PASSWORD, START, TestApp, owner};
use crate::errors_common::*;
use pagepatrol::errors::client_version::LATEST;
use serde_json::{Value, json};

const TODAY: i64 = START / DAY;

async fn call(test: &TestApp, method: &str, path: &str, body: Value) -> (u16, Value) {
    let reply = test.call(method, &format!("{API}{path}"), Some(body)).await;

    (reply.status.as_u16(), reply.json())
}

async fn get(test: &TestApp, path: &str) -> (u16, Value) {
    let reply = test.get(&format!("{API}{path}")).await;

    (reply.status.as_u16(), reply.json())
}

fn error(message: &str) -> Value {
    json!({ "error": message })
}

#[tokio::test]
async fn creates_a_project_with_a_key_of_its_own() {
    let test = owner().await;
    let (status, web) = call(&test, "POST", "/projects", json!({ "name": " web " })).await;

    assert_eq!(status, 201);
    assert_has(
        &web,
        json!({
            "name": "web", "address": "", "site_id": null, "daily_item_cap": 5000, "daily_new_issue_cap": 200,
            "max_issues": 2000, "alert_environments": [], "has_upload_token": false, "created_at": START,
        }),
    );
    assert!(web["public_key"].as_str().unwrap().bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_eq!(web["public_key"].as_str().unwrap().len(), 32);

    let bad_name = error("name must be 1 to 100 characters");

    for (body, status, answer) in [
        (json!({ "name": "web" }), 409, error("a project with this name exists")),
        (json!({ "name": " " }), 400, bad_name.clone()),
        (json!({ "name": "x".repeat(101) }), 400, bad_name.clone()),
        (json!("nope"), 400, bad_name),
        (json!({ "name": "ok", "max_issues": 0 }), 400, error("max_issues must be an integer from 1 to 1000000")),
    ] {
        assert_eq!(call(&test, "POST", "/projects", body).await, (status, answer));
    }
}

#[tokio::test]
async fn keeps_only_the_host_of_an_address() {
    let (test, web) = web().await;
    let path = format!("/projects/{}", web.id);
    let long = format!("https://example.com/?q={}", "x".repeat(1000));

    for (address, stored) in [
        ("shop.example.com", "shop.example.com"),
        (" https://Shop.Example.com/cart?id=1 ", "shop.example.com"),
        ("http://user:secret@example.com/", "example.com"),
        ("localhost:3000", "localhost:3000"),
        ("shop.example.com/cart?back=https://example.com", "shop.example.com"),
        ("http://127.0.0.1:8080/", "127.0.0.1:8080"),
        (&long, "example.com"),
        ("münchen.example", "xn--mnchen-3ya.example"),
        ("", ""),
    ] {
        assert_eq!(call(&test, "PATCH", &path, json!({ "address": address })).await.1["address"], stored, "{address}");
    }

    let long_label = format!("{}.com", "a".repeat(64));
    let long_host = format!("{}com", "a.".repeat(127));

    for address in [
        json!("two words"),
        json!("https://"),
        json!("https:///shop"),
        json!("https://."),
        json!("https:/shop.example.com"),
        json!("/checkout"),
        json!("shop..example.com"),
        json!("-shop.example.com"),
        json!("ftp://files.example.com/a"),
        json!("javascript:alert(1)"),
        json!("javascript://abc"),
        json!("mailto:a@example.com"),
        json!(5),
        json!(null),
        json!(long_label),
        json!(long_host),
    ] {
        let answer = (400, error("address must be a host such as shop.example.com"));

        assert_eq!(call(&test, "PATCH", &path, json!({ "address": address })).await, answer, "{address}");
    }
}

#[tokio::test]
async fn changes_a_project() {
    let (test, web) = web().await;
    let path = format!("/projects/{}", web.id);

    project(&test, json!({ "name": "api" })).await;

    let change = json!({
        "name": " Web Shop ", "daily_item_cap": 9, "alert_environments": [" production ", "production", "qa eu"],
    });
    let (status, changed) = call(&test, "PATCH", &path, change).await;

    assert_eq!(status, 200);
    assert_has(
        &changed,
        json!({
            "name": "Web Shop", "public_key": web.key, "daily_item_cap": 9,
            "alert_environments": ["production", "qa eu"],
        }),
    );
    assert!(changed.get("upload_token").is_none());

    let many: Vec<String> = (0..11).map(|index| format!("e{index}")).collect();

    for body in [
        json!({}),
        json!([]),
        json!({ "daily_item_cap": -1 }),
        json!({ "alert_environments": "production" }),
        json!({ "alert_environments": [1] }),
        json!({ "alert_environments": [" "] }),
        json!({ "alert_environments": ["qa, eu"] }),
        json!({ "alert_environments": ["a".repeat(201)] }),
        json!({ "alert_environments": many }),
        json!({ "rotate_key": "yes" }),
    ] {
        assert_eq!(call(&test, "PATCH", &path, body.clone()).await.0, 400, "{body}");
    }

    // A refused change changes nothing.
    assert_eq!(call(&test, "PATCH", &path, json!({ "name": "api", "rotate_key": true })).await.0, 409);
    event(&test, &web, json!({}), json!({})).await;

    let key = call(&test, "PATCH", &path, json!({ "rotate_key": true })).await.1["public_key"].clone();
    let body = json!({ "items": [item(json!({}))] }).to_string();

    assert_eq!(post_raw(&test, &web.key, body.clone()).await.status, 401);
    assert_eq!(post_raw(&test, key.as_str().unwrap(), body).await.status, 202);
    assert_eq!(call(&test, "PATCH", "/projects/999", json!({ "max_issues": 5 })).await, (404, error("not found")));
}

#[tokio::test]
async fn deletes_a_project_with_all_that_belongs_to_it() {
    let (test, web) = web().await;
    let api = project(&test, json!({ "name": "api" })).await;

    event(&test, &api, json!({ "sample": { "n": 1 } }), json!({})).await;
    change(
        &test,
        &format!(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 250)
             INSERT INTO issues (project_id, fingerprint, level, message, count, first_seen, last_seen)
             SELECT {}, printf('%016x', i), 'error', 'm', 1, 1, {START} FROM n;
             INSERT INTO issue_daily SELECT id, {TODAY}, 1 FROM issues WHERE project_id = {0};
             INSERT INTO samples SELECT id, 0, 1, NULL, NULL, '{{}}' FROM issues WHERE project_id = {0};
             INSERT INTO jobs (project_id, name, every, last_at, due_at) VALUES ({0}, 'x', 5, 1, 1)",
            web.id
        ),
    );

    assert_eq!(
        call(&test, "DELETE", &format!("/projects/{}", web.id), json!({})).await,
        (200, json!({ "done": true }))
    );

    for table in ["projects", "issues", "samples", "issue_daily"] {
        assert_eq!(test.sql(&format!("SELECT COUNT(*) FROM {table}")), 1, "{table}");
    }

    assert_eq!(test.sql("SELECT COUNT(*) FROM jobs"), 0);
    assert_eq!(send(&test, &web, &[item(json!({}))], json!({})).await.status, 401);
    // Its usage must not move to a new project.
    change(&test, &format!("DELETE FROM projects WHERE id = {}", api.id));
    assert!(project(&test, json!({ "name": "new" })).await.id > api.id);
}

#[tokio::test]
async fn shows_todays_usage() {
    let (test, web) = web().await;

    send(&test, &web, &[item(json!({})), item(json!({ "fp": "aaaaaaaa" }))], json!({})).await;

    let (_, list) = get(&test, "/projects").await;

    assert_has(
        &list["projects"][0],
        json!({ "id": web.id, "today_items": 2, "today_dropped": 0, "has_releases": true }),
    );
    assert_eq!(list["latest_client"], LATEST);

    let (status, usage) = get(&test, "/usage").await;

    assert_eq!(status, 200);
    assert_has(
        &usage,
        json!({
            "day": TODAY, "max_db_bytes": 1024 << 20,
            "projects": [{ "id": web.id, "name": "web", "items": 2, "daily_item_cap": 5000, "dropped": 0 }],
        }),
    );
    assert!(usage["db_bytes"].as_u64().unwrap() > 4096);
}

/// Three issues, the last one a minute later.
async fn three_issues(test: &TestApp, web: &Project) {
    let batch = [
        item(json!({ "fp": "00000001", "message": "alpha failed", "count": 5, "visits": 1 })),
        item(
            json!({ "fp": "00000002", "level": "warning", "message": "beta 100% slow_path", "count": 1, "visits": 1 }),
        ),
    ];

    send(test, web, &batch, json!({ "environment": "production", "release": "v1" })).await;
    test.advance(MINUTE);

    let batch = [item(json!({ "fp": "00000003", "level": "info", "type": "Log", "message": "gamma", "count": 2 }))];

    send(test, web, &batch, json!({ "environment": "staging", "release": "v2" })).await;
}

async fn found(test: &TestApp, query: &str) -> Vec<String> {
    let (status, list) = get(test, &format!("/issues?project_id=all&{query}")).await;

    assert_eq!(status, 200, "{list}");
    list["issues"].as_array().unwrap().iter().map(|issue| issue["fingerprint"].as_str().unwrap()[7..].into()).collect()
}

#[tokio::test]
async fn filters_and_sorts_the_issues() {
    let (test, web) = web().await;

    three_issues(&test, &web).await;
    patch_issue(&test, "00000001", json!({ "status": "resolved" })).await;

    for (query, fingerprints) in [
        ("", "321"),
        ("sort=count", "132"),
        ("sort=visits", "213"),
        ("status=resolved", "1"),
        ("status=open", "32"),
        ("level=warning", "2"),
        ("q=ALPHA", "1"),
        ("q=log", "3"),
        ("q=100%25", "2"),
        ("q=%25", "2"),
        ("q=_", "2"),
        ("q=%5C", ""),
        ("release=v2", "3"),
        ("environment=production", "21"),
        ("environment=prod", ""),
        ("sort=count&limit=2", "13"),
        ("sort=count&limit=2&offset=2", "2"),
    ] {
        assert_eq!(found(&test, query).await.concat(), fingerprints, "{query}");
    }

    for query in [
        "",
        "project_id=x",
        "project_id=0",
        "project_id=all&status=nope",
        "project_id=all&level=fatal",
        "project_id=all&sort=name",
        "project_id=all&limit=101",
        "project_id=all&limit=0",
        "project_id=all&offset=-1",
        "project_id=all&bots=x",
    ] {
        assert_eq!(get(&test, &format!("/issues?{query}")).await.0, 400, "{query}");
    }
}

#[tokio::test]
async fn counts_all_statuses_before_the_page_and_names_the_filters() {
    let (test, web) = web().await;
    let app = project(&test, json!({ "name": "app" })).await;

    three_issues(&test, &web).await;
    event(&test, &app, json!({ "message": "alpha again", "count": 9 }), json!({ "environment": "staging" })).await;
    patch_issue(&test, "00000001", json!({ "status": "resolved" })).await;

    let (_, list) = get(&test, "/issues?project_id=all&sort=count&limit=1").await;

    assert_has(
        &list,
        json!({
            "total": 4, "counts": { "open": 3, "resolved": 1, "ignored": 0 },
            "environments": ["production", "staging"], "releases": ["1.0.0", "v2", "v1"],
        }),
    );
    assert_has(&list["issues"][0], json!({ "project_id": app.id, "project_name": "app", "environments": ["staging"] }));

    let (_, list) = get(&test, &format!("/issues?project_id={}&status=open&q=alpha", web.id)).await;

    assert_has(
        &list,
        json!({ "issues": [], "total": 0, "counts": { "open": 0, "resolved": 1, "ignored": 0 }, "releases": ["v2", "v1"] }),
    );
}

#[tokio::test]
async fn shows_one_issue_with_its_samples_and_days() {
    let (test, web) = web().await;
    let sample = json!({
        "url": "https://shop.example.com/cart",
        "user_agent": "Mozilla/5.0 (compatible; bingbot/2.0; +http://www.bing.com/bingbot.htm) Chrome/136.0.0.0",
        "display": { "viewport": [900, 500], "screen": [-1, 1] },
        "breadcrumbs": [{ "ts": START, "category": "click", "message": "button" }, null, { "ts": 0, "message": {} }],
        "extra": { "zebra": 1, "ant": 2 },
    });

    event(&test, &web, json!({ "sample": sample }), json!({})).await;

    let id = issue(&test, FP)["id"].clone();

    change(&test, &format!("INSERT INTO issue_daily VALUES ({id}, {}, 7), ({id}, {}, 9)", TODAY - 29, TODAY - 30));

    let reply = test.get(&format!("{API}/issues/{id}")).await;
    let answer = reply.json();

    assert_has(
        &answer["issue"],
        json!({
            "id": id, "project_id": web.id, "project_name": "web", "traffic": 1, "environments": ["test"],
            "has_releases": true, "resolved_after": null,
        }),
    );
    assert!(answer["issue"].get("alert").is_none() && answer["issue"].get("resolved_releases").is_none());
    assert_eq!(answer["daily"], json!([{ "day": TODAY - 29, "count": 7 }, { "day": TODAY, "count": 1 }]));
    assert_eq!(answer["today"], TODAY);
    assert_eq!(
        answer["samples"],
        json!([{
            "slot": 0, "ts": START, "release": "1.0.0", "environment": "test", "data": sample,
            "context": { "bot": "bingbot", "browser": "Chrome 136.0.0.0", "viewport": "900 × 500" },
            "breadcrumbs": [{ "ts": START, "category": "click", "message": "button" }],
        }])
    );
    // The dashboard shows the fields of a sample in the order of the app.
    assert!(reply.text().contains(r#"{"zebra":1,"ant":2}"#));

    let trend = pagepatrol::errors::issues::trend(&answer, 2);

    assert_eq!(trend, [json!({ "date": "2026-06-09", "count": 0 }), json!({ "date": "2026-06-10", "count": 1 })]);
    assert_eq!(get(&test, "/issues/999").await, (404, error("not found")));
    assert_eq!(get(&test, "/issues/abc").await, (404, error("not found")));
    assert_eq!(get(&test, "/nope").await, (404, error("not found")));
    assert_eq!(call(&test, "POST", "/usage", json!({})).await, (404, error("not found")));
}

#[tokio::test]
async fn tells_bots_from_mixed_traffic() {
    let (test, web) = web().await;

    event(&test, &web, json!({ "fp": "00000001", "sample": { "user_agent": "bingbot" } }), json!({})).await;
    event(&test, &web, json!({ "fp": "00000002" }), json!({})).await;
    assert_eq!(found(&test, "bots=only").await, ["1"]);
    assert_eq!(found(&test, "bots=hide").await, ["2"]);
    patch_issue(&test, "00000001", json!({ "status": "resolved" })).await;
    event(&test, &web, json!({ "fp": "00000001" }), json!({ "release": "next" })).await;
    assert_eq!(found(&test, "bots=hide&sort=count").await, ["1", "2"]);
    assert_eq!(found(&test, "regressions=1&release=next").await, ["1"]);
}

#[tokio::test]
async fn changes_the_status_of_one_or_many_issues() {
    let (test, web) = web().await;

    three_issues(&test, &web).await;

    let id = |fp: &str| issue(&test, fp)["id"].as_i64().unwrap();
    let ids = [id("00000001"), id("00000002"), 999, id("00000001")];
    let (status, one) = call(
        &test,
        "PATCH",
        &format!("/issues/{}", ids[0]),
        json!({ "status": "ignored", "ignore_events": 10, "ignore_days": 1 }),
    )
    .await;

    assert_eq!(status, 200);
    assert_eq!(
        one,
        json!({
            "ok": true, "id": ids[0], "status": "ignored", "count": 5, "visits": 1, "visits_since": START,
            "ignore_until": START + MINUTE + DAY, "ignore_count": 15, "resolved_after": null,
        })
    );

    let many = call(&test, "PATCH", "/issues", json!({ "ids": ids, "status": "resolved" })).await;

    assert_eq!(many, (200, json!({ "ok": true, "changed": 2 })));
    assert_has(
        &issue(&test, "00000001"),
        json!({ "status": "resolved", "resolved_at": START + MINUTE, "alert": null, "ignore_until": null }),
    );
    assert_eq!(issue(&test, "00000003")["status"], "open");

    let too_many: Vec<i64> = (1..102).collect();

    for body in [
        json!({ "status": "open" }),
        json!({ "ids": [], "status": "open" }),
        json!({ "ids": too_many, "status": "open" }),
        json!({ "ids": ["1"], "status": "open" }),
        json!({ "ids": [1], "status": "gone" }),
        json!({ "ids": [1], "fix_ref": "abc1234" }),
        json!({ "ids": [1], "status": "resolved", "fix_ref": "abc1234" }),
        json!({ "ids": [1], "status": "ignored", "ignore_days": null }),
        json!({ "ids": [1], "status": "resolved", "ignore_days": 1 }),
        json!({ "ids": [1], "status": "ignored", "ignore_days": 366 }),
        json!({ "ids": [1], "status": "ignored", "ignore_events": 1.5 }),
        json!({ "ids": [1], "status": "open", "next_release": true }),
        json!({ "ids": [1], "status": "resolved", "next_release": false }),
    ] {
        assert_eq!(call(&test, "PATCH", "/issues", body.clone()).await.0, 400, "{body}");
    }

    assert_eq!(call(&test, "PATCH", "/issues/999", json!({ "status": "open" })).await, (404, error("not found")));
}

#[tokio::test]
async fn the_next_release_needs_a_release_in_every_project() {
    let (test, web) = web().await;
    let shop = project(&test, json!({ "name": "shop" })).await;

    event(&test, &web, json!({}), json!({ "release": "r1" })).await;
    event(&test, &shop, json!({ "fp": "aaaaaaaa" }), json!({ "release": null })).await;

    let next = json!({ "status": "resolved", "next_release": true });
    let ids = [issue(&test, FP)["id"].clone(), issue(&test, "aaaaaaaa")["id"].clone()];
    let refused = (409, error("this needs a release: set one in the client first"));

    assert_eq!(call(&test, "PATCH", "/issues", merged(next.clone(), json!({ "ids": ids }))).await, refused);
    assert_eq!(patch_issue(&test, "aaaaaaaa", next.clone()).await.status, 409);
    assert_eq!(issue(&test, FP)["status"], "open");

    // A repeated one keeps its releases.
    patch_issue(&test, FP, next.clone()).await;
    event(&test, &web, json!({ "fp": "bbbbbbbb" }), json!({ "release": "r2" })).await;
    test.advance(MINUTE);
    patch_issue(&test, FP, next).await;
    assert_has(&issue(&test, FP), json!({ "resolved_releases": "[\"r1\"]", "resolved_at": START }));

    // A normal one starts again.
    patch_issue(&test, FP, json!({ "status": "resolved" })).await;
    assert_has(&issue(&test, FP), json!({ "resolved_releases": null, "resolved_at": START + MINUTE }));
}

#[tokio::test]
async fn links_the_fix_of_an_issue() {
    let (test, web) = web().await;

    event(&test, &web, json!({}), json!({})).await;

    for fix in [json!("owner/repo#12"), json!("owner/repo.js@0123abc"), json!("0123abc"), json!(null)] {
        let reply = patch_issue(&test, FP, json!({ "fix_ref": fix })).await;

        assert_eq!((reply.status.as_u16(), reply.json()), (200, json!({ "ok": true })));
        assert_eq!(issue(&test, FP)["fix_ref"], fix);
    }

    let long = format!("{}/b#1", "a".repeat(200));

    for fix in [
        json!(""),
        json!("owner/repo"),
        json!("owner/repo@main"),
        json!("javascript:alert(1)"),
        json!("owner/..#12"),
        json!("../repo#12"),
        json!("owner/repo#012"),
        json!("https://github.com/owner/repo/pull/1"),
        json!(5),
        json!(long),
    ] {
        assert_eq!(patch_issue(&test, FP, json!({ "fix_ref": fix })).await.status, 400, "{fix}");
    }

    assert_eq!(patch_issue(&test, FP, json!({ "fix_ref": "abc1234", "ignore_events": 10 })).await.status, 400);
    assert_eq!(call(&test, "PATCH", "/issues/999", json!({ "fix_ref": null })).await.0, 404);
}

#[tokio::test]
async fn deletes_an_issue() {
    let (test, web) = web().await;

    three_issues(&test, &web).await;

    let path = format!("/issues/{}", issue(&test, "00000001")["id"]);

    assert_eq!(call(&test, "DELETE", &path, json!({})).await, (200, json!({ "ok": true })));
    assert_eq!(call(&test, "DELETE", &path, json!({})).await.0, 404);
    assert_eq!(test.sql("SELECT COUNT(*) FROM issue_daily"), 2);
    assert_eq!(test.sql("SELECT issue_count FROM projects"), 2);
}

#[tokio::test]
async fn sums_the_events_of_a_week_or_a_month() {
    let (mut test, web) = web().await;
    let api = project(&test, json!({ "name": "api" })).await;
    let empty = get(&test, "/analytics?days=7").await.1;

    assert_eq!(empty["totals"], json!({ "events": 0, "active_issues": 0, "open_issues": 0, "new_issues": 0 }));
    assert_eq!(empty["daily"].as_array().unwrap().len(), 7);
    assert_eq!(empty["daily"][0], json!({ "day": TODAY - 6, "count": 0 }));
    assert_eq!(empty["project_id"], Value::Null);

    event(&test, &web, json!({ "count": 7 }), json!({})).await;
    test.advance(29 * DAY);
    test.log_in(PASSWORD).await;
    send(&test, &web, &[item(json!({ "count": 3 }))], json!({})).await;
    event(&test, &api, json!({ "fp": "aaaaaaaa", "level": "info", "count": 80 }), json!({})).await;

    let week = get(&test, "/analytics?days=7").await.1;

    assert_eq!(week["totals"], json!({ "events": 83, "active_issues": 2, "open_issues": 2, "new_issues": 1 }));
    assert_eq!(week["levels"], json!({ "error": 3, "warning": 0, "info": 80 }));
    assert_eq!(week["daily"][6], json!({ "day": TODAY + 29, "count": 83 }));
    assert_eq!(
        week["top_issues"][0],
        json!({
            "id": issue(&test, "aaaaaaaa")["id"], "project_id": api.id, "project_name": "api",
            "message": "x is undefined", "type": "TypeError", "level": "info", "status": "open", "events": 80,
        })
    );

    let month = get(&test, &format!("/analytics?days=30&project_id={}", web.id)).await.1;

    assert_has(&month, json!({ "days": 30, "project_id": web.id }));
    assert_eq!(month["totals"]["events"], 10);
    assert_eq!(month["daily"][0]["count"], 7);

    test.advance(60 * DAY);
    test.log_in(PASSWORD).await;

    let quarter = get(&test, &format!("/analytics?days=90&project_id={}", web.id)).await.1;

    assert_eq!(quarter["totals"]["events"], 10);
    assert_eq!(quarter["daily"][0], json!({ "day": TODAY, "count": 7 }));
    assert_eq!(quarter["daily"][89], json!({ "day": TODAY + 89, "count": 0 }));

    test.advance(DAY);
    test.log_in(PASSWORD).await;

    let next_day = get(&test, &format!("/analytics?days=90&project_id={}", web.id)).await.1;

    assert_eq!(next_day["totals"]["events"], 3);

    for query in ["days=1", "days=7.0", "project_id=", "project_id=0", "project_id=-1", "project_id=1%20OR%201"] {
        assert_eq!(get(&test, &format!("/analytics?{query}")).await.0, 400, "{query}");
    }
}

#[tokio::test]
async fn a_new_website_gets_its_project_or_the_one_that_is_there() {
    let test = owner().await;
    let shop = project(&test, json!({ "name": "Shop app", "address": "shop.example.com" })).await;

    project(&test, json!({ "name": "Blog" })).await;
    project(&test, json!({ "name": "Blog (blog.example.com)" })).await;

    let add = |id: &str, name: &str| {
        test.app
            .db
            .write(|tx| {
                tx.execute("INSERT INTO sites (id, name, domain, created_at) VALUES (?1, ?2, ?1, '')", [id, name])?;
                pagepatrol::errors::project_for_site(tx, id, name, START)?;
                // Again, as when a removed site comes back.
                pagepatrol::errors::project_for_site(tx, id, name, START)
            })
            .unwrap();

        rows(&test, &format!("SELECT id, name, address, daily_item_cap FROM projects WHERE site_id = '{id}'"))
    };

    assert_has(&add("shop.example.com", "Shop")[0], json!({ "id": shop.id, "name": "Shop app" }));
    assert_has(
        &add("news.example.com", "News")[0],
        json!({ "name": "News", "address": "news.example.com", "daily_item_cap": 5000 }),
    );
    assert_has(&add("blog.example.com", "Blog")[0], json!({ "name": "Blog (blog.example.com) 2" }));
    assert_has(&add("other.example.com", "Blog")[0], json!({ "name": "Blog (other.example.com)" }));
    assert_eq!(test.sql("SELECT COUNT(*) FROM projects"), 6);

    let (_, list) = get(&test, "/projects").await;

    assert!(list["projects"].as_array().unwrap().iter().any(|project| project["site_id"] == "news.example.com"));
}

#[tokio::test]
async fn a_new_project_can_belong_to_a_site() {
    let test = owner().await;

    change(
        &test,
        "INSERT INTO sites (id, name, domain, created_at, removed_at) VALUES
           ('shop', 'Shop', 'shop.example.com', '', NULL), ('gone', 'Gone', 'gone.example.com', '', '2026-06-01')",
    );

    // The address alone links nothing.
    let app = json!({ "name": "app", "address": "shop.example.com", "site_id": null });

    assert_eq!(call(&test, "POST", "/projects", app).await.1["site_id"], Value::Null);

    for (site, status, answer) in [
        (json!("nope"), 404, "unknown site"),
        (json!("gone"), 404, "unknown site"),
        (json!(5), 400, "site_id must be a text"),
    ] {
        let body = json!({ "name": "a", "site_id": site });

        assert_eq!(call(&test, "POST", "/projects", body).await, (status, error(answer)), "{site}");
    }

    let body = json!({ "name": "Shop", "address": "shop.example.com", "site_id": "shop" });
    let (status, shop) = call(&test, "POST", "/projects", body).await;

    assert_eq!(status, 201);
    assert_has(&shop, json!({ "name": "Shop", "site_id": "shop" }));

    let again = json!({ "name": "Shop 2", "site_id": "shop" });

    assert_eq!(call(&test, "POST", "/projects", again).await, (409, error("this site has a project already")));
    assert_eq!(test.sql("SELECT COUNT(*) FROM projects"), 2);
}

#[tokio::test]
async fn an_issue_id_is_never_used_again() {
    let (test, web) = web().await;

    event(&test, &web, json!({}), json!({})).await;

    let old = issue(&test, FP)["id"].as_i64().unwrap();

    assert_eq!(test.delete(&format!("{API}/issues/{old}")).await.status, 200);
    event(&test, &web, json!({ "fp": "aaaaaaaa" }), json!({})).await;
    assert!(issue(&test, "aaaaaaaa")["id"].as_i64().unwrap() > old);
}

#[tokio::test]
async fn a_website_gets_a_project_with_a_free_name() {
    let (test, _) = web().await;
    let long = "n".repeat(120);

    change(
        &test,
        &format!(
            "INSERT INTO sites (id, name, domain, created_at) VALUES ('a.com', 'web', 'a.com', ''), ('b.com', '{long}', 'b.com', '')"
        ),
    );

    let track = async |site: &str| test.post(&format!("{API}/projects"), json!({ "site_id": site })).await;
    let made = track("a.com").await;

    assert_eq!(made.status, 201);
    assert_has(&made.json(), json!({ "name": "web (a.com)", "site_id": "a.com", "address": "a.com" }));
    assert_eq!(track("a.com").await.status, 409);
    assert_eq!(track("gone.com").await.status, 404);
    assert_eq!(track("b.com").await.json()["name"].as_str().unwrap().len(), 100);
}
