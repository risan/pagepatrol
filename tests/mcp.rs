mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::{Reply, TestApp};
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
    assert_eq!(list["result"]["tools"].as_array().unwrap().len(), 19);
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
