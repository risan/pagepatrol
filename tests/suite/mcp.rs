use crate::common::{Reply, TestApp};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use mcp_starter::test_support::store_bearer;
use serde_json::{Value, json};

const TOKEN: &str = "test-token";

async fn rpc(test: &TestApp, token: Option<&str>, method: &str, params: Value) -> Reply {
    let mut request = Request::post("/mcp")
        .header("host", "stats.example.com")
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream");

    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }

    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });

    test.send(request.body(Body::from(body.to_string())).unwrap()).await
}

async fn connected() -> TestApp {
    let test = TestApp::new().await;

    store_bearer(test.app.auth.store(), TOKEN).await;

    test
}

/// What the tool says, and whether it is an error.
async fn tool(test: &TestApp, name: &str, arguments: Value) -> (String, bool) {
    let reply = rpc(test, Some(TOKEN), "tools/call", json!({ "name": name, "arguments": arguments })).await.json();
    let result = &reply["result"];

    (result["content"][0]["text"].as_str().unwrap_or_default().to_string(), result["isError"] == true)
}

#[tokio::test]
async fn assistants_need_a_token() {
    let test = connected().await;

    for token in [None, Some("wrong")] {
        let reply = rpc(&test, token, "tools/list", json!({})).await;

        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
        assert!(reply.headers["www-authenticate"].to_str().unwrap().contains("resource_metadata"));
    }

    assert_eq!(rpc(&test, Some(TOKEN), "tools/list", json!({})).await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_new_password_disconnects_assistants() {
    let test = connected().await;

    mcp_starter::oauth::set_password(test.app.auth.store(), "another long password").await.unwrap();
    assert_eq!(rpc(&test, Some(TOKEN), "tools/list", json!({})).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn reading_tools_are_marked_as_such() {
    let test = connected().await;
    let list = rpc(&test, Some(TOKEN), "tools/list", json!({})).await.json();
    let mut writing: Vec<&str> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|tool| tool["annotations"]["readOnlyHint"] == false)
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();

    writing.sort();
    assert_eq!(writing, ["add_site", "create_project", "ignore_issue", "link_fix", "resolve_issue"]);
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 20);
}

#[tokio::test]
async fn bad_input_is_an_error_the_assistant_can_read() {
    let test = connected().await;

    for (name, arguments, part) in [
        ("get_report", json!({ "site": "all", "time_zone": "Mars/Base" }), "Unknown time zone"),
        ("get_report", json!({ "site": "all", "from": "2026-01-01" }), "Set both"),
        ("get_report", json!({ "site": "all", "sections": ["nothing"] }), "nothing"),
        ("get_issue", json!({}), "issue_id"),
    ] {
        let (text, failed) = tool(&test, name, arguments).await;

        assert!(failed && text.contains(part), "{name}: {text}");
    }
}

#[tokio::test]
async fn an_assistant_reads_and_resolves_an_issue() {
    let test = connected().await;
    let (created, _) = tool(&test, "create_project", json!({ "name": "Shop" })).await;
    let project: Value = serde_json::from_str(&created).unwrap();

    assert_eq!(project["endpoint"], "https://stats.example.com/api/ingest");

    let event = json!({
        "release": "v1",
        "items": [{
            "fp": "00000000deadbeef",
            "level": "error",
            "message": "It broke",
            "count": 2,
            "sample": { "stack": "at /app.js:1:1", "url": "https://shop.example/cart?token=secret" },
        }],
    });
    let path = format!("/api/ingest?key={}", project["key"].as_str().unwrap());

    assert_eq!(test.post(&path, event).await.status, StatusCode::ACCEPTED);

    let (issues, _) = tool(&test, "list_issues", json!({ "q": "broke" })).await;
    let issues: Value = serde_json::from_str(&issues).unwrap();
    let id = issues["issues"][0]["id"].clone();
    let (issue, _) = tool(&test, "get_issue", json!({ "issue_id": id })).await;

    assert!(issue.contains("https://shop.example/cart") && !issue.contains("secret"), "{issue}");

    let (trend, _) = tool(&test, "get_issue_trend", json!({ "issue_id": id, "days": 2 })).await;

    assert_eq!(trend, r#"[{"date":"2026-06-09","count":0},{"date":"2026-06-10","count":2}]"#);

    let (_, failed) = tool(&test, "resolve_issue", json!({ "issue_id": id })).await;

    assert!(!failed);
    assert_eq!(test.sql("SELECT status FROM issues"), "resolved");
}

#[tokio::test]
async fn a_section_that_is_asked_for_twice_is_there() {
    let test = connected().await;

    test.app
        .db
        .write(|tx| {
            tx.execute("INSERT INTO sites (id, name, domain, created_at) VALUES ('a.com', 'A', 'a.com', '')", [])
        })
        .unwrap();

    let (text, is_error) =
        tool(&test, "get_report", json!({ "site": "a.com", "period": "7d", "sections": ["pages", "pages"] })).await;
    let report: Value = serde_json::from_str(&text).unwrap();

    assert!(!is_error);
    assert_eq!(report["pages"], json!([]));
}

#[tokio::test]
async fn get_uptime_tells_when_a_website_went_down() {
    let test = connected().await;

    test.app
        .db
        .write(|tx| {
            tx.execute_batch(
                "INSERT INTO sites (id, name, domain, created_at, uptime, uptime_address)
                   VALUES ('a.com', 'A', 'a.com', '', 1, '/up?key=secret');
                 INSERT INTO monitors (site, checked_at, good_at, ms, failures, reason)
                   VALUES ('a.com', 1781092800000, 1781092000000, 80, 3, 'Answered with error 503');
                 INSERT INTO outages (site, started_at, reason) VALUES ('a.com', 1781092680000, 'Answered with error 503');",
            )
        })
        .unwrap();

    let (text, is_error) = tool(&test, "get_uptime", json!({})).await;
    let answer: Value = serde_json::from_str(&text).unwrap();

    assert!(!is_error && !text.contains("secret"), "{text}");
    assert_eq!(answer["sites"][0]["status"], "down");
    assert_eq!(answer["sites"][0]["down_since"], "2026-06-10T11:58:00Z");
    assert_eq!(answer["outages"][0]["ended_at"], Value::Null);
    assert!(!tool(&test, "list_sites", json!({})).await.0.contains("secret"));

    // A website that comes back has its old settings.
    test.app.db.write(|tx| tx.execute("UPDATE sites SET removed_at = '2026-01-01 00:00:00'", [])).unwrap();

    let (text, is_error) = tool(&test, "add_site", json!({ "domain": "a.com" })).await;

    assert!(!is_error && text.contains("a.com") && !text.contains("secret"), "{text}");
    assert_eq!(test.sql("SELECT COUNT(*) FROM sites WHERE uptime_address LIKE '%secret%' AND removed_at IS NULL"), 1);
}
