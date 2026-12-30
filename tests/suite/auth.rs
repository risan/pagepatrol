use crate::common::{PASSWORD, TestApp, owner};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::json;

const ME: &str = "/dashboard/api/me";
const DAY: i64 = 86_400_000;

#[tokio::test]
async fn the_api_needs_a_session() {
    let mut test = TestApp::new().await;

    for path in [ME, "/dashboard/api/unknown", "/dashboard/api/errors/projects"] {
        assert_eq!(test.get(path).await.status, StatusCode::UNAUTHORIZED, "{path}");
    }

    assert_eq!(test.log_in("wrong").await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(test.get(ME).await.status, StatusCode::UNAUTHORIZED);

    let login = test.log_in(PASSWORD).await;
    let cookie = login.headers["set-cookie"].to_str().unwrap();

    assert_eq!(login.status, StatusCode::OK);
    assert!(cookie.contains("; HttpOnly; SameSite=Strict"), "{cookie}");

    let me = test.get(ME).await;

    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.headers["cache-control"], "no-store");
}

#[tokio::test]
async fn a_session_ends_after_thirty_days() {
    let test = owner().await;

    test.advance(30 * DAY - 1);
    assert_eq!(test.get(ME).await.status, StatusCode::OK);
    test.advance(1);
    assert_eq!(test.get(ME).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_changed_cookie_is_refused() {
    let test = owner().await;
    let ask = |cookie: String| {
        test.send(Request::get(ME).header("host", "a").header("cookie", cookie).body(Body::empty()).unwrap())
    };
    let far = crate::common::START + 90 * DAY;

    for cookie in [
        "pagepatrol_session=".to_string(),
        format!("pagepatrol_session={far}"),
        format!("pagepatrol_session={far}.{}", "0".repeat(64)),
        format!("pagepatrol_session={far}.{}", "z".repeat(64)),
    ] {
        assert_eq!(ask(cookie).await.status, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn a_new_password_ends_every_session() {
    let test = owner().await;

    mcp_starter::oauth::set_password(test.app.auth.store(), "another long password").await.unwrap();
    assert_eq!(test.get(ME).await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_page_of_another_website_can_neither_log_in_nor_change_anything() {
    let test = TestApp::new().await;
    let login = |origin: &'static str| {
        test.send(
            Request::post("/dashboard/api/login")
                .header("host", "stats.example.com")
                .header("origin", origin)
                .body(Body::from(json!({ "password": PASSWORD }).to_string()))
                .unwrap(),
        )
    };

    assert_eq!(login("https://evil.example").await.status, StatusCode::FORBIDDEN);

    let reply = login("https://stats.example.com").await;
    let cookie = reply.headers["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_string();
    let change = Request::post("/dashboard/api/sites")
        .header("host", "stats.example.com")
        .header("origin", "https://evil.example")
        .header("cookie", cookie)
        .body(Body::from("{}"))
        .unwrap();

    assert_eq!(test.send(change).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn guessing_is_slowed_down() {
    let mut test = TestApp::new().await;

    for _ in 0..5 {
        assert_eq!(test.log_in("wrong").await.status, StatusCode::UNAUTHORIZED);
    }

    assert_eq!(test.log_in(PASSWORD).await.status, StatusCode::TOO_MANY_REQUESTS);
    test.advance(60_000);
    assert_eq!(test.log_in(PASSWORD).await.status, StatusCode::OK);
}

#[tokio::test]
async fn logging_out_removes_the_cookie() {
    let reply = owner().await.post("/dashboard/api/logout", json!({})).await;

    assert!(reply.headers["set-cookie"].to_str().unwrap().contains("Max-Age=0"));
}
