//! What websites send, the counters they read, the list of websites and the public page.

use crate::common::TestApp;
use crate::traffic_seed::*;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};

const NOW: &str = "2026-12-20T12:00:00Z";

async fn post(test: &TestApp, path: &str, body: Value) -> (u16, Value) {
    let reply = send(test, path, body, &[]).await;

    (reply.status.as_u16(), if reply.bytes.is_empty() { Value::Null } else { reply.json() })
}

fn counter(test: &TestApp, slug: &str) -> Value {
    rows(&test.app, &format!("SELECT json_array(views, likes) FROM page_stats WHERE slug = '{slug}'"))
}

#[tokio::test]
async fn a_view_is_stored_with_its_place_and_browser() {
    let test = owner_at(NOW).await;
    let headers = [("cf-ipcountry", "BR"), ("cf-ipcity", "São Paulo")];
    let body = json!({ "site": "example.com", "path": "/Blog/Post?utm=x#top" });
    let reply = send(&test, "/api/v1/views", body.clone(), &headers).await;

    assert_eq!(reply.status, 200);
    assert_eq!(reply.headers["access-control-allow-origin"], "*");
    assert_eq!(reply.json(), json!({ "ok": true, "id": 1, "views": 1, "likes": 0 }));
    assert_eq!(
        rows(
            &test.app,
            "SELECT json_array(site, type, slug, path, referrer, source_group, country, city, browser, os, device,
              value, created_at, visitor_hash GLOB '[0-9a-f]*' AND length(visitor_hash) = 16) FROM events"
        ),
        json!([[
            "example.com",
            "view",
            "blog/post",
            "/Blog/Post",
            "direct",
            "direct",
            "BR",
            "São Paulo",
            "Chrome",
            "Windows",
            "desktop",
            1,
            "2026-12-20 12:00:00",
            1
        ]])
    );

    // Cloudflare says XX when it does not know the country. The older name of the route does the same.
    send(&test, "/api/v1/event", body.clone(), &[("cf-ipcountry", "XX")]).await;
    // Without Cloudflare in front, there is no place at all.
    assert_eq!(send(&test, "/api/v1/views", body.clone(), &[]).await.status, 200);
    assert_eq!(send(&test, "/api/v1/likes", body, &[]).await.status, 200);
    assert_eq!(
        rows(&test.app, "SELECT json_array(type, country, city) FROM events WHERE id > 1 ORDER BY id"),
        json!([["view", null, null], ["view", null, null], ["like", null, null]])
    );
    assert_has(
        &test.get("/dashboard/api/breakdown?site=example.com").await.json()["countries"],
        json!([{ "code": "Unknown", "views": 2 }, { "code": "BR", "views": 1 }]),
    );
}

#[tokio::test]
async fn a_visitor_adds_one_view_a_day_to_the_counter_of_a_page() {
    let test = owner_at(NOW).await;
    let view = async |path: &str, ip: &str, agent: &str| {
        let headers = [("cf-connecting-ip", ip), ("user-agent", agent)];

        send(&test, "/api/v1/views", json!({ "site": "example.com", "path": path }), &headers).await.json()["views"]
            .clone()
    };

    assert_eq!(view("/post/", "2001:db8::1", CHROME).await, 1);
    assert_eq!(view("/post/", "2001:db8::1", CHROME).await, 1);
    assert_eq!(view("/other/", "2001:db8::1", CHROME).await, 1);
    assert_eq!(view("/post/", "2001:db8::2", CHROME).await, 2);
    assert_eq!(view("/post/", "2001:db8::1", FIREFOX).await, 3);

    test.set_now(millis("2026-12-21T00:00:01Z"));

    assert_eq!(view("/post/", "2001:db8::1", CHROME).await, 4);
    assert_eq!(test.sql("SELECT COUNT(*) FROM events"), 6);
    // Yesterday's salt is gone, so nobody can make its hashes again.
    assert_eq!(rows(&test.app, "SELECT json_array(day) FROM salts"), json!([["2026-12-21"]]));

    test.set_now(millis("2026-12-22T03:00:00Z"));
    assert!(pagepatrol::traffic::daily(&test.app));

    assert_eq!(test.sql("SELECT COUNT(*) FROM salts"), 0);
}

#[tokio::test]
async fn sources_and_tags_of_a_view() {
    let test = owner_at(NOW).await;

    for body in [
        json!({ "utm_source": " Newsletter ", "utm_medium": "Email", "utm_campaign": "Launch" }),
        json!({ "ref": "producthunt" }),
        json!({ "referrer": "https://www.google.com/", "utm_source": "ads" }),
        json!({ "referrer": "https://example.com/a", "utm_source": "" }),
        json!({ "utm_source": "chatgpt.com" }),
    ] {
        let mut body = body;

        body["site"] = json!("example.com");
        body["path"] = json!("/a");
        assert_eq!(post(&test, "/api/v1/views", body).await.0, 200);
    }

    assert_eq!(
        rows(
            &test.app,
            "SELECT json_array(referrer, source_group, utm_source, utm_medium, utm_campaign) FROM events ORDER BY id"
        ),
        json!([
            ["newsletter", "campaign", "newsletter", "email", "launch"],
            ["producthunt", "campaign", "producthunt", null, null],
            ["google.com", "search", "ads", null, null],
            ["internal", "internal", null, null, null],
            ["chatgpt.com", "ai", "chatgpt.com", null, null],
        ])
    );
}

#[tokio::test]
async fn wrong_requests_store_nothing() {
    let test = owner_at(NOW).await;
    let page = json!({ "site": "example.com", "path": "/a" });

    for (body, status, error) in [
        (json!("{oops"), 400, "Invalid JSON body"),
        (json!("[]"), 400, "Invalid JSON body"),
        (json!({ "path": "/a" }), 400, "Missing site"),
        (json!({ "site": "nope.com", "path": "/a" }), 400, "Unknown site"),
        (json!({ "site": "example.com", "path": "no-slash" }), 400, "Invalid or missing path"),
        (json!({ "site": "example.com", "path": "/?a" }), 200, ""),
        (json!({ "site": "example.com", "path": "/???", "referrer": "x".repeat(9000) }), 413, "Body too large"),
    ] {
        let (own, answer) = post(&test, "/api/v1/views", body.clone()).await;

        assert_eq!((own, answer["error"].as_str().unwrap_or_default()), (status, error), "{body}");
    }

    for origin in ["", "null", "https://evil.com", "https://evil-example.com", "https://blog.example.com"] {
        let reply = send(&test, "/api/v1/views", page.clone(), &[("origin", origin)]).await;

        assert_eq!((reply.status.as_u16(), reply.json()), (403, json!({ "error": "Origin not allowed" })), "{origin}");
        assert_eq!(reply.headers["access-control-allow-origin"], "*");
    }

    assert_eq!(test.sql("SELECT COUNT(*) FROM events"), 1);
    assert_eq!(send(&test, "/api/v1/views", page, &[("origin", "https://www.example.com")]).await.status, 200);
}

#[tokio::test]
async fn programs_get_the_counters_but_do_not_count() {
    let test = owner_at(NOW).await;
    let page = json!({ "site": "example.com", "path": "/a/" });

    post(&test, "/api/v1/views", page.clone()).await;

    for header in [("user-agent", "Googlebot/2.1"), ("sec-purpose", "prefetch;prerender"), ("purpose", "prefetch")] {
        let reply = send(&test, "/api/v1/views", page.clone(), &[header]).await;

        assert_eq!(reply.json(), json!({ "ok": true, "id": null, "views": 1, "likes": 0, "ignored": "bot" }));
        assert_eq!(send(&test, "/api/v1/missing", page.clone(), &[header]).await.status, 204);
    }

    assert_eq!(test.sql("SELECT COUNT(*) FROM events"), 1);
}

#[tokio::test]
async fn a_visitor_has_ten_likes_a_day_for_each_page() {
    let test = owner_at(NOW).await;
    let like = async |path: &str, count: Value| {
        let (_, answer) =
            post(&test, "/api/v1/likes", json!({ "site": "example.com", "path": path, "count": count })).await;

        (answer["views"].as_i64().unwrap(), answer["likes"].as_i64().unwrap())
    };

    // A view has the same visitor hash and must not use up likes.
    post(&test, "/api/v1/views", json!({ "site": "example.com", "path": "/post/" })).await;

    assert_eq!(like("/post/", json!(7)).await, (1, 7));
    assert_eq!(like("/post/", json!(7)).await, (1, 10));
    assert_eq!(like("/post/", json!(1)).await, (1, 10));
    assert_eq!(like("/other/", json!("2")).await, (0, 2));
    assert_eq!(like("/other/", json!("many")).await, (0, 3));
    assert_eq!(like("/other/", json!(-3)).await, (0, 4));

    test.set_now(millis("2026-12-21T00:00:01Z"));

    assert_eq!(like("/post/", json!(50)).await, (1, 20));
    assert_eq!(
        rows(&test.app, "SELECT json_array(slug, value) FROM events WHERE type = 'like' ORDER BY id"),
        json!([["post", 7], ["post", 3], ["other", 2], ["other", 1], ["other", 1], ["post", 10]])
    );
    assert_eq!(counter(&test, "post"), json!([[1, 20]]));
    assert_eq!(post(&test, "/api/v1/likes", json!({ "site": "example.com" })).await.0, 400);
}

#[tokio::test]
async fn only_the_visitor_of_a_view_can_add_to_it() {
    let test = owner_at(NOW).await;
    let site = "example.com";
    let view = json!({ "site": site, "path": "/post/", "utm_campaign": "december", "referrer": "https://t.co/" });
    let id = post(&test, "/api/v1/views", view).await.1["id"].clone();
    let requests = [
        ("/api/v1/engagement", json!({ "site": site, "id": id, "engaged_ms": 5000, "scroll_depth": 40.5 })),
        ("/api/v1/clicks", json!({ "site": site, "id": id, "name": "  Sign\n   up\u{0} " })),
        ("/api/v1/outbound", json!({ "site": site, "id": id, "destination": "github.com/risan/demo" })),
    ];

    for (path, body) in &requests {
        // The answer does not say whose view it is.
        for header in [("user-agent", FIREFOX), ("cf-connecting-ip", "192.0.2.99")] {
            assert_eq!(send(&test, path, body.clone(), &[header]).await.status, 204);
        }
    }

    assert_eq!(rows(&test.app, "SELECT json_array(type, engaged_ms) FROM events"), json!([["view", null]]));

    test.advance(MINUTE);

    for (path, body) in &requests {
        assert_eq!(post(&test, path, body.clone()).await, (204, Value::Null));
    }

    // An outbound click says nothing about the visitor. A click on a button keeps the time and the tags of the view.
    assert_eq!(
        rows(
            &test.app,
            "SELECT json_array(type, slug, path, referrer, visitor_hash IS NULL, utm_campaign, created_at) FROM events
            ORDER BY id"
        ),
        json!([
            ["view", "post", "/post/", "t.co", 0, "december", "2026-12-20 12:00:00"],
            ["click", "post", "Sign up", "t.co", 0, "december", "2026-12-20 12:00:00"],
            ["outbound", "post", "github.com/risan/demo", "t.co", 1, null, "2026-12-20 12:01:00"],
        ])
    );
    assert_eq!(counter(&test, "post"), json!([[1, 0]]));

    // The longest time and the deepest scroll stay, up to 30 minutes and 100%.
    for (engaged_ms, scroll_depth, stored) in [
        (json!(3000), json!(20), json!([[5000, 41]])),
        (json!("6000"), json!("90"), json!([[6000, 41]])),
        (json!({}), json!(-5), json!([[6000, 41]])),
        (json!(99_999_999), json!(400), json!([[1_800_000, 100]])),
    ] {
        let body = json!({ "site": site, "id": id, "engaged_ms": engaged_ms, "scroll_depth": scroll_depth });

        post(&test, "/api/v1/engagement", body).await;
        assert_eq!(rows(&test.app, "SELECT json_array(engaged_ms, scroll_depth) FROM events WHERE id = 1"), stored);
    }

    for id in [json!(null), json!(true), json!("x"), json!(0), json!(1.5)] {
        let body = json!({ "site": site, "id": id, "name": "a" });

        assert_eq!(post(&test, "/api/v1/clicks", body).await, (400, json!({ "error": "Invalid id" })));
    }

    for name in [json!(null), json!(5), json!(" \n ")] {
        let body = json!({ "site": site, "id": id, "name": name });

        assert_eq!(post(&test, "/api/v1/clicks", body).await, (400, json!({ "error": "Invalid name" })));
    }

    for destination in
        ["example.com", "www.example.com", "docs.example/private", "https://a.co", "github.com/org/repo/issues"]
    {
        let body = json!({ "site": site, "id": id, "destination": destination });

        assert_eq!(post(&test, "/api/v1/outbound", body).await, (400, json!({ "error": "Invalid destination" })));
    }
}

#[tokio::test]
async fn a_reader_who_leaves_early_names_the_path() {
    let test = owner_at(NOW).await;
    let view = |path: &str| json!({ "site": "example.com", "path": path });
    let leave = |path: &str, ms: i64| json!({ "site": "example.com", "path": path, "engaged_ms": ms, "lcp": 900 });
    let stored = "SELECT json_array(path, engaged_ms, lcp_ms) FROM events ORDER BY id";

    for path in ["/a/", "/a/", "/b/"] {
        post(&test, "/api/v1/views", view(path)).await;
    }

    // The newest view of the page, and none when there is none.
    assert_eq!(post(&test, "/api/v1/engagement", leave("/a/", 300)).await.0, 204);
    assert_eq!(post(&test, "/api/v1/engagement", leave("/c/", 400)).await.0, 204);

    let expected = json!([["/a/", null, null], ["/a/", 300, 900], ["/b/", null, null]]);

    assert_eq!(rows(&test.app, stored), expected);

    // An id says more than the path.
    let mut both = leave("/a/", 350);

    both["id"] = json!(3);
    assert_eq!(post(&test, "/api/v1/engagement", both).await.0, 204);

    let expected = json!([["/a/", null, null], ["/a/", 300, 900], ["/b/", 350, 900]]);

    assert_eq!(rows(&test.app, stored), expected);

    // A wrong id is an error, also with a path.
    for id in [json!(null), json!(0), json!(1.5), json!("x")] {
        let mut wrong = leave("/a/", 360);

        wrong["id"] = id;
        assert_eq!(post(&test, "/api/v1/engagement", wrong).await.0, 400);
    }

    assert_eq!(rows(&test.app, stored), expected);
}

#[tokio::test]
async fn a_path_finds_only_the_own_view_of_the_last_minute() {
    let test = owner_at(NOW).await;
    let stored = "SELECT json_array(path, engaged_ms) FROM events ORDER BY id";
    let from = async |ip: &str, path: &str, body: Value| {
        send(&test, path, body, &[("cf-connecting-ip", ip), ("user-agent", CHROME)]).await.status
    };
    let view = json!({ "site": "example.com", "path": "/a/" });
    let leave = |ms: i64| json!({ "site": "example.com", "path": "/a/", "engaged_ms": ms });

    for ip in ["192.0.2.1", "192.0.2.2"] {
        assert_eq!(from(ip, "/api/v1/views", view.clone()).await, 200);
    }

    // The newer view of the other visitor is not in the way, and somebody without a view changes nothing.
    assert_eq!(from("192.0.2.1", "/api/v1/engagement", leave(300)).await, 204);
    assert_eq!(from("192.0.2.3", "/api/v1/engagement", leave(400)).await, 204);
    // This view has its time already, so the message is about one that did not come yet.
    assert_eq!(from("192.0.2.1", "/api/v1/engagement", leave(900)).await, 204);
    assert_eq!(rows(&test.app, stored), json!([["/a/", 300], ["/a/", null]]));

    // Later it could be another visit.
    test.advance(61_000);
    assert_eq!(from("192.0.2.2", "/api/v1/engagement", leave(500)).await, 204);
    assert_eq!(rows(&test.app, stored), json!([["/a/", 300], ["/a/", null]]));
}

#[tokio::test]
async fn the_speed_of_a_page_comes_with_the_reading_time() {
    let test = owner_at(NOW).await;
    let view = json!({ "site": "example.com", "path": "/post/" });
    let id = post(&test, "/api/v1/views", view).await.1["id"].clone();
    let stored = "SELECT json_array(lcp_ms, inp_ms, cls) FROM events";

    // A browser leaves out what it cannot measure, and a number that makes no sense counts as that.
    for (message, expected) in [
        (json!({}), json!([[null, null, null]])),
        (json!({ "lcp": -1, "inp": "x", "cls": 11 }), json!([[null, null, null]])),
        (json!({ "lcp": 1800.4, "cls": 0 }), json!([[1800, null, 0.0]])),
        (json!({ "inp": 96, "cls": 0.12345 }), json!([[1800, 96, 0.123]])),
        // An older message can come later. It only fills in what is missing.
        (json!({ "engaged_ms": 4000, "lcp": 900, "inp": 700, "cls": 0.1 }), json!([[1800, 96, 0.123]])),
        (json!({ "engaged_ms": 6000, "lcp": 120_001, "inp": 40 }), json!([[1800, 40, 0.123]])),
    ] {
        let mut body = json!({ "site": "example.com", "id": id, "engaged_ms": 5000 });

        body.as_object_mut().unwrap().extend(message.as_object().unwrap().clone());
        assert_eq!(post(&test, "/api/v1/engagement", body).await.0, 204);
        assert_eq!(rows(&test.app, stored), expected);
    }
}

#[tokio::test]
async fn a_missing_page_keeps_what_linked_to_it() {
    let test = owner_at(NOW).await;

    for referrer in
        [json!("https://www.example.com/blog/a/?x=1#top"), json!("https://news.ycombinator.com/item?id=1"), json!(null)]
    {
        let body = json!({ "site": "example.com", "path": "/gone/?q=1", "referrer": referrer });

        assert_eq!(post(&test, "/api/v1/missing", body).await.0, 204);
    }

    assert_eq!(
        rows(
            &test.app,
            "SELECT json_array(type, slug, path, referrer, source_group, visitor_hash, created_at) FROM events
            ORDER BY id"
        ),
        json!([
            ["missing", "missing", "/gone/", "/blog/a/", "internal", null, "2026-12-20 12:00:00"],
            ["missing", "missing", "/gone/", "news.ycombinator.com", "social", null, "2026-12-20 12:00:00"],
            ["missing", "missing", "/gone/", "direct", "direct", null, "2026-12-20 12:00:00"],
        ])
    );
    assert_eq!(counter(&test, "missing"), json!([]));
}

#[tokio::test]
async fn each_kind_of_request_has_its_own_limit() {
    let test = owner_at(NOW).await;
    let status = async |path: &str| post(&test, path, json!("{")).await.0;

    // The limit is checked before the body.
    for (path, limit) in [("/api/v1/likes", 30), ("/api/v1/clicks", 120), ("/api/v1/views", 120)] {
        for _ in 0..limit {
            assert_eq!(status(path).await, 400);
        }

        assert_eq!(status(path).await, 429, "{path}");
    }

    // These share the one of the views.
    for path in ["/api/v1/engagement", "/api/v1/outbound", "/api/v1/missing", "/api/views"] {
        assert_eq!(status(path).await, 429, "{path}");
    }

    test.advance(MINUTE);
    assert_eq!(status("/api/v1/views").await, 400);
}

#[tokio::test]
async fn public_addresses_answer_other_websites() {
    let test = owner_at(NOW).await;
    let preflight = Request::options("/api/v1/views").body(Body::empty()).unwrap();
    let reply = test.send(preflight).await;

    assert_eq!(reply.status, 204);
    assert_eq!(reply.headers["access-control-allow-origin"], "*");
    assert_eq!(reply.headers["access-control-allow-methods"], "GET, POST, OPTIONS");
    assert_eq!(reply.headers["access-control-allow-headers"], "Content-Type");

    for path in ["/api/v1/nothing", "/api/v1/views"] {
        let reply = test.get(path).await;

        assert_eq!((reply.status.as_u16(), reply.text()), (404, "Not Found".to_string()));
        assert_eq!(reply.headers["access-control-allow-origin"], "*");
    }

    for (method, status) in [("OPTIONS", 204), ("POST", 404), ("GET", 200)] {
        let request = Request::builder().method(method).uri("/script.js").body(Body::empty()).unwrap();
        let reply = test.send(request).await;

        assert_eq!(reply.status, status, "{method}");
        assert_eq!(reply.headers["access-control-allow-origin"], "*", "{method}");
    }

    assert_eq!(test.get("/api/v1/health").await.json(), json!({ "status": "ok", "time": "2026-12-20T12:00:00.000Z" }));

    run(&test.app, "ALTER TABLE page_stats RENAME TO broken");

    let reply = test.get("/api/v1/stats?site=example.com&slug=a").await;

    assert_eq!((reply.status.as_u16(), reply.json()), (500, json!({ "error": "Internal error" })));
    assert_eq!(reply.headers["access-control-allow-origin"], "*");
    assert_eq!(reply.headers["cache-control"], "no-store");
}

#[tokio::test]
async fn websites_read_their_counters() {
    let mut test = TestApp::with(|config| config.default_site = "example.com".to_string()).await;

    test.log_in(crate::common::PASSWORD).await;
    add_site(&test.app, "example.com", "Example");
    run(
        &test.app,
        "INSERT INTO page_stats (site, slug, views, likes, updated_at) VALUES ('example.com', 'blog/a', 5, 1, ''),
          ('example.com', '/blog/b', 7, 0, ''), ('example.com', 'blogs', 9, 2, ''), ('other.com', 'blog/c', 99, 0, '')",
    );

    let get = async |path: &str| test.get(path).await.json();

    assert_eq!(
        get("/api/v1/stats?site=example.com&slug=Blog/A").await,
        json!({ "site": "example.com", "slug": "blog/a", "views": 5, "likes": 1 })
    );
    assert_eq!(get("/api/v1/stats?slug=blog/a").await, json!({ "error": "Missing site" }));
    // The older route may leave the site out.
    assert_eq!(get("/api/stats?slug=blog/a").await["views"], 5);
    assert_eq!(
        get("/api/v1/stats/batch?site=example.com&slugs=blog/a,,nope,blogs").await,
        json!({ "site": "example.com", "stats": {
            "blog/a": { "views": 5, "likes": 1 }, "blogs": { "views": 9, "likes": 2 },
        } })
    );

    assert_eq!(test.get("/api/v1/popular?site=example.com").await.status, StatusCode::FORBIDDEN);
    run(&test.app, "UPDATE sites SET popular = 1");
    assert_eq!(
        get("/api/v1/popular?site=example.com&prefix=/blog/").await,
        json!({ "site": "example.com", "pages": [
            { "slug": "/blog/b", "views": 7, "likes": 0 }, { "slug": "blog/a", "views": 5, "likes": 1 },
        ] })
    );

    run(
        &test.app,
        "INSERT INTO page_stats (site, slug, views, updated_at)
        WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 110)
        SELECT (SELECT id FROM sites), 'page-' || i, 1, '' FROM n",
    );

    for (limit, pages) in [("1", 1), ("0", 1), ("2.9", 2), ("1000", 100), ("many", 10)] {
        let list = get(&format!("/api/v1/popular?site=example.com&limit={limit}")).await;

        assert_eq!(list["pages"].as_array().unwrap().len(), pages, "{limit}");
        assert_eq!(list["pages"][0]["slug"], "blogs");
    }

    assert_eq!(test.get("/api/v1/popular?site=example.com").await.headers["cache-control"], "no-store");
}

#[tokio::test]
async fn one_address_cannot_ask_too_often() {
    let test = owner_at(NOW).await;

    run(&test.app, "UPDATE sites SET popular = 1, public_stats = 1");

    for path in ["/api/v1/popular?site=example.com", "/public/example.com"] {
        for _ in 0..120 {
            assert_eq!(test.get(path).await.status, 200, "{path}");
        }

        assert_eq!(test.get(path).await.status, 429, "{path}");
    }

    test.advance(MINUTE);
    assert_eq!(test.get("/public/example.com").await.status, 200);
}

#[tokio::test]
async fn the_owner_adds_changes_and_removes_sites() {
    let test = owner_at(NOW).await;
    let path = "/dashboard/api/sites";
    let added = test.post(path, json!({ "domain": "https://www.New.com/x", "name": " " })).await;

    assert_eq!(added.status, 201);

    let site = json!({
        "id": "new.com", "name": "new.com", "domain": "new.com", "created_at": "2026-12-20 12:00:00", "popular": 0,
        "public_stats": 0, "uptime": 0, "uptime_address": "",
    });

    assert_eq!(added.json(), json!({ "site": site }));
    assert_eq!(test.get(path).await.json()["sites"][1], site);

    // The website can send its errors at once.
    let projects = test.get("/dashboard/api/errors/projects").await.json();
    let project = projects["projects"].as_array().unwrap().iter().find(|project| project["site_id"] == "new.com");

    assert_has(project.unwrap(), json!({ "name": "new.com", "address": "new.com" }));

    for (body, status, error) in [
        (json!({ "domain": "new.com" }), 409, "new.com is already added"),
        (json!({ "domain": "not a domain" }), 400, "Enter a domain like example.com"),
    ] {
        let reply = test.post(path, body).await;

        assert_eq!((reply.status.as_u16(), reply.json()), (status, json!({ "error": error })));
    }

    for (body, status, error) in [
        (json!({ "id": "new.com", "name": " " }), 400, "Enter a name for this site"),
        (json!({ "id": "new.com" }), 400, "Nothing to change"),
        (json!({ "id": "new.com", "popular": 1 }), 400, "Invalid public list setting"),
        (json!({ "id": "new.com", "public_stats": null }), 400, "Invalid public page setting"),
        (json!({ "id": "nope.com", "name": "A" }), 404, "Unknown site"),
    ] {
        let reply = test.patch(path, body).await;

        assert_eq!((reply.status.as_u16(), reply.json()), (status, json!({ "error": error })));
    }

    test.patch(path, json!({ "id": "new.com", "name": "New", "popular": true })).await;

    let changed = test.patch(path, json!({ "id": "new.com", "public_stats": true })).await.json();

    assert_has(&changed["site"], json!({ "name": "New", "popular": 1, "public_stats": 1 }));

    post(&test, "/api/v1/views", json!({ "site": "example.com", "path": "/" })).await;

    let delete =
        async |domain: &str| test.call("DELETE", path, Some(json!({ "id": "new.com", "domain": domain }))).await;

    assert_eq!(delete("new").await.json(), json!({ "error": "Type new.com to remove this site" }));
    assert_eq!(delete(" NEW.com ").await.json(), json!({ "ok": true }));
    assert_eq!(delete("new.com").await.status, 404);
    // Removed only by a mark. Added again, it is the same site with its public pages off.
    assert_eq!(test.get("/public/new.com").await.status, 404);

    let restored = test.post(path, json!({ "domain": "new.com" })).await.json();

    assert_has(&restored["site"], json!({ "id": "new.com", "name": "New", "popular": 0, "public_stats": 0 }));
    assert_eq!(
        test.get("/dashboard/api/sites/activity").await.json(),
        json!({ "activity": [
            { "id": "example.com", "last_view": "2026-12-20 12:00:00", "views_24h": 1 },
            { "id": "new.com", "last_view": null, "views_24h": 0 },
        ] })
    );
    assert_eq!(test.call("PUT", path, None).await.status, 404);
}

#[tokio::test]
async fn the_public_page_shows_no_secrets() {
    let test = owner_at(NOW).await;
    let view = |count: usize, change: Value| {
        let mut row = change;

        row["ago"] = json!(DAY);
        vec![row; count]
    };

    run(&test.app, "UPDATE sites SET name = 'Example <b>'");
    seed(
        &test.app,
        &[
            view(6, json!({ "slug": "index", "path": "/", "hash": "a", "country": "TR" })),
            view(4, json!({ "slug": "secret", "path": "/secret-link/", "hash": "b", "country": "NO" })),
            view(5, json!({ "slug": "two", "path": "/two/", "referrer": "wiki.corp.example", "group": "other" })),
            view(1, json!({ "slug": "two", "path": "/two-secret/", "referrer": "t.co", "group": "social" })),
            view(5, json!({ "slug": "old", "path": "/old/?token=abc", "hash": null })),
        ]
        .concat(),
    );

    let get = async |path: &str| test.get(path).await;
    let off = get("/public/example.com").await;

    assert_eq!(off.status, 404);
    // The same answer for a site that does not exist.
    assert_eq!(off.text(), get("/public/nope.com").await.text());
    run(&test.app, "UPDATE sites SET public_stats = 1");
    // Another request is making the first numbers.
    run(
        &test.app,
        "INSERT INTO public_reports (site, period, refresh_at) VALUES ('example.com', '7d', '2026-12-20 12:01:00')",
    );
    assert_eq!(get("/public/example.com/?period=7d").await.status, 503);
    run(&test.app, "DELETE FROM public_reports");

    let page = get("/public/example.com/?period=7d").await;
    let html = page.text();

    assert_eq!(page.status, 200);
    assert_eq!(page.headers["cache-control"], "no-store");
    assert_eq!(page.headers["x-robots-tag"], "noindex");
    assert!(page.headers["content-security-policy"].to_str().unwrap().starts_with("default-src 'none'"));

    for text in [
        "<h1>Example &lt;b&gt; statistics</h1>",
        "<dt>Page views</dt><dd>21</dd>",
        r#"<dd>3</dd><dd class="note">or more</dd>"#,
        r#"<a href="https://example.com/" title="/">/</a>"#,
        r#"<span class="name">two</span><span class="count">6</span>"#,
        r#"<span class="name">Other pages</span><span class="count">9</span>"#,
        "Türkiye",
        "Other websites",
        r#"<a href="?period=7d" aria-current="page">7 days</a>"#,
        "Updated Dec 20, 2026, 12:00 UTC",
    ] {
        assert!(html.contains(text), "{text}\n{html}");
    }

    for text in ["secret", "token", "wiki", "Norway"] {
        assert!(!html.contains(text), "{text}");
    }

    // The numbers are made again after an hour, and the old ones stay when that fails.
    seed(&test.app, &[json!({ "ago": DAY })]);
    test.advance(HOUR - 1000);
    assert_eq!(get("/public/example.com?period=7d").await.text(), html);
    test.advance(1000);

    let next = get("/public/example.com?period=7d").await.text();

    assert!(next.contains("<dt>Page views</dt><dd>22</dd>"));
    test.advance(2 * HOUR);
    run(&test.app, "ALTER TABLE events RENAME TO broken");
    assert_eq!(get("/public/example.com?period=7d").await.text(), next);
}

#[tokio::test]
async fn the_older_routes_know_their_website_without_its_name() {
    let test = TestApp::new().await;

    add_site(&test.app, "risanb.com", "Blog");

    let call = async |method: &str, path: &str, body: &str| {
        let request = Request::builder().method(method).uri(path).header("origin", "https://risanb.com");

        test.send(request.body(Body::from(body.to_string())).unwrap()).await
    };

    for (path, answer) in [
        ("/api/views", json!({ "ok": true, "views": 1, "likes": 0 })),
        ("/api/likes", json!({ "ok": true, "views": 1, "likes": 2 })),
    ] {
        let reply = call("POST", path, r#"{"slug":"a","count":2}"#).await.json();

        assert_has(&reply, answer);
    }

    assert_eq!(call("GET", "/api/stats?slug=a", "").await.json()["views"], 1);
}

#[tokio::test]
async fn a_huge_body_is_refused_as_any_other() {
    let test = TestApp::new().await;
    let huge = "x".repeat(200 << 10);
    let post = async |path: &str| {
        test.send(
            Request::post(path)
                .header("host", "a.com")
                .header("origin", "https://a.com")
                .body(Body::from(huge.clone()))
                .unwrap(),
        )
        .await
    };

    for (path, status, error) in [
        ("/api/v1/views", 413, "Body too large"),
        ("/api/ingest?key=0123456789abcdef0123456789abcdef", 413, "body too large"),
        ("/api/ingest?key=wrong", 401, "unknown key"),
    ] {
        let reply = post(path).await;

        assert_eq!((reply.status.as_u16(), reply.json()), (status, json!({ "error": error })), "{path}");
        assert_eq!(reply.headers["access-control-allow-origin"], "*", "{path}");
    }

    assert_eq!(post("/dashboard/api/login").await.json(), json!({ "error": "Wrong password" }));
}
