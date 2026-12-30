//! The numbers of the reports, on the data and with the results of the old worker's tests.

use crate::common::TestApp;
use crate::traffic_seed::*;
use serde_json::{Value, json};

/// A Sunday.
const NOW: &str = "2026-12-20T12:00:00Z";

async fn api(test: &TestApp, path: &str) -> Value {
    let reply = test.get(&format!("/dashboard/api/{path}")).await;

    assert_eq!(reply.status, 200, "{path}: {}", reply.text());

    reply.json()
}

/// A report of example.com.
async fn report(test: &TestApp, query: &str) -> Value {
    api(test, &format!("breakdown?site=example.com&{query}")).await
}

async fn status(test: &TestApp, path: &str) -> u16 {
    test.get(&format!("/dashboard/api/{path}")).await.status.as_u16()
}

/// One value of each row of a list.
fn each(list: &Value, name: &str) -> Vec<Value> {
    list.as_array().unwrap().iter().map(|row| row[name].clone()).collect()
}

fn repeat(count: usize, row: Value) -> Vec<Value> {
    vec![row; count]
}

#[tokio::test]
async fn totals_of_a_period_and_of_the_one_before() {
    let test = owner_at(NOW).await;

    seed(
        &test.app,
        &[
            json!({ "ago": 2 * HOUR, "hash": "a", "engaged": 30_000 }),
            json!({ "ago": 2 * HOUR, "hash": "a", "slug": "post", "engaged": 0 }),
            json!({ "ago": 3 * HOUR, "hash": "b", "engaged": 10_000 }),
            json!({ "ago": MINUTE, "hash": "c", "slug": "post" }),
            json!({ "ago": 10 * MINUTE, "hash": "d", "slug": "post" }),
            json!({ "ago": 4 * HOUR, "hash": null, "slug": "post" }),
            json!({ "ago": HOUR, "type": "like", "slug": "post", "value": 5 }),
            json!({ "ago": HOUR, "type": "like", "slug": "post", "value": 2 }),
            json!({ "ago": HOUR, "site": "other.com", "hash": "z" }),
            json!({ "ago": 9 * DAY, "hash": "p1" }),
            json!({ "ago": 9 * DAY, "hash": "p1", "slug": "post", "engaged": 4000 }),
            json!({ "ago": 10 * DAY, "hash": "p2" }),
            json!({ "ago": 10 * DAY, "hash": null }),
            json!({ "ago": 10 * DAY, "type": "like", "value": 3 }),
            json!({ "ago": 20 * DAY, "hash": "too-old" }),
            // Clocks can be wrong. A view from the future is in no report.
            json!({ "ago": -HOUR, "hash": "future" }),
        ],
    );

    let data = report(&test, "period=7d").await;

    assert_has(
        &data,
        json!({
            "site": "example.com", "period": "7d", "page": null, "back": 0, "ongoing": true, "tz_offset": 0,
            "range": { "from": "2026-12-14T00:00:00.000Z", "to": "2026-12-20T12:00:00.000Z" },
            "previous_range": { "from": "2026-12-07T00:00:00.000Z", "to": "2026-12-13T12:00:00.000Z" },
            "generated_at": "2026-12-20T12:00:00.000Z",
            // The view without a visitor hash counts as a view, but not in the views per visitor.
            "summary": { "visitors": 4, "views": 6, "likes": 7, "bounce_rate": 0.75, "avg_engaged_seconds": 20,
                "views_per_visitor": 1.25, "pages": 2, "external_views": 6 },
            "previous": { "visitors": 2, "views": 4, "likes": 3, "bounce_rate": 0.5, "avg_engaged_seconds": 4,
                "avg_scroll_depth": null, "views_per_visitor": 1.5, "external_views": 4 },
            "visitor_views": 5, "projects": null,
        }),
    );
    assert_eq!(api(&test, "live?site=example.com").await, json!({ "live": 1 }));

    // The page chooses the visitors, but a bounce is one view on the whole site.
    let page = report(&test, "period=7d&page=post").await;

    assert_has(&page, json!({ "page": "post", "summary": { "visitors": 3, "views": 4, "likes": 7, "pages": 1 } }));
    assert_eq!(page["summary"]["bounce_rate"], json!(2.0 / 3.0));
    assert_eq!(each(&page["pages"], "slug"), ["post"]);
}

#[tokio::test]
async fn a_new_site_has_zeros_and_every_point_of_the_chart() {
    let test = owner_at(NOW).await;
    let data = report(&test, "").await;

    assert_has(
        &data["summary"],
        json!({ "visitors": 0, "views": 0, "likes": 0, "bounce_rate": null, "avg_engaged_seconds": null,
            "avg_scroll_depth": null, "views_per_visitor": null, "external_views": 0, "pages": 0 }),
    );
    assert_eq!(data["series"]["points"].as_array().unwrap().len(), 7);
    assert_has(
        &data["series"]["points"][0],
        json!({ "bucket": "2026-12-14", "views": 0, "bounce_rate": null, "top_source": null, "top_page": null }),
    );
    assert_eq!(each(&data["engagement"]["bins"], "views"), [0, 0, 0, 0, 0, 0]);
    assert_eq!(data["insights"], json!([]));

    let all = report(&test, "period=all").await;

    assert_eq!(each(&all["series"]["points"], "bucket"), ["2026-12"]);
    assert_eq!((&all["previous_range"], &all["series"]["previous"]), (&json!(null), &json!([])));

    seed(&test.app, &[json!({ "at": "2025-03-15 10:00:00" })]);

    let months = each(&report(&test, "period=all").await["series"]["points"], "bucket");

    assert_eq!((months.len(), &months[0]), (22, &json!("2025-03")));
}

#[tokio::test]
async fn the_chart_gives_every_number_for_each_point() {
    let test = owner_at(NOW).await;

    seed(
        &test.app,
        &[
            json!({ "at": "2026-12-20 09:58:00", "hash": "a", "engaged": 30_000 }),
            json!({ "at": "2026-12-20 10:02:00", "hash": "a", "slug": "post" }),
            json!({ "at": "2026-12-20 10:15:00", "hash": "b", "engaged": 10_000, "referrer": "t.co", "group": "social" }),
            json!({ "at": "2026-12-20 10:30:00", "hash": null, "referrer": "twitter.com", "group": "social" }),
            json!({ "at": "2026-12-20 11:00:00", "type": "like", "value": 3 }),
            json!({ "at": "2026-12-19 10:15:00", "hash": "c", "referrer": "internal", "group": "internal" }),
        ],
    );

    let days = &report(&test, "period=7d").await["series"];

    assert_has(
        &days["points"][6],
        json!({ "bucket": "2026-12-20", "views": 4, "visitors": 2, "likes": 3, "bounce_rate": 0.5,
            "avg_engaged_seconds": 20, "views_per_visitor": 1.5,
            "top_source": { "name": "Direct", "channel": "direct", "views": 2 },
            "top_page": { "slug": "home", "path": "/home/", "views": 3 } }),
    );
    // Moves within the site are no source.
    assert_has(&days["points"][5], json!({ "views": 1, "top_source": null }));
    assert_eq!(days["previous"].as_array().unwrap().len(), 7);
    assert!(days["previous"][0].get("top_page").is_none());

    // The visit of "a" is in two hours, and a bounce in none of them.
    let hours = &report(&test, "period=24h").await["series"];
    let hour = |name: &str| {
        let points = hours["points"].as_array().unwrap();

        points.iter().find(|point| point["bucket"] == format!("2026-12-20 {name}:00")).unwrap()
    };

    assert_eq!(hours["granularity"], "hour");
    assert_eq!((&hour("09")["bounce_rate"], &hour("10")["bounce_rate"]), (&json!(0.0), &json!(1.0)));
    assert_has(&hour("10")["top_source"], json!({ "name": "X", "channel": "social", "views": 2 }));
    assert_has(&hours["previous"][22], json!({ "bucket": "2026-12-19 11:00", "views": 0 }));
    assert_has(&hours["previous"][21], json!({ "bucket": "2026-12-19 10:00", "views": 1 }));
}

#[tokio::test]
async fn days_follow_the_clock_of_the_reader() {
    let test = owner_at("2026-12-20T09:30:00Z").await;

    seed(
        &test.app,
        &[
            json!({ "at": "2026-12-20 09:29:59" }),
            json!({ "at": "2026-12-20 09:31:00" }),
            json!({ "at": "2026-12-19 09:29:59" }),
            json!({ "at": "2026-12-19 09:30:01" }),
            json!({ "at": "2026-12-19 10:45:00" }),
            json!({ "at": "2026-12-16 20:00:00" }),
        ],
    );

    let data = report(&test, "period=custom&from=2026-12-20&to=2026-12-20&tz=330").await;

    assert_has(&data, json!({ "summary": { "views": 1 }, "previous": { "views": 1 } }));
    assert_eq!(data["series"]["previous"].as_array().unwrap().len(), 16);
    assert_eq!(data["series"]["previous"][14]["views"], 1);
    assert_eq!((&data["pages"][0]["previous_views"], &data["channels"][0]["previous_views"]), (&json!(1), &json!(1)));

    let earlier = report(&test, "period=24h&tz=330&back=1").await;

    assert_has(
        &earlier,
        json!({ "ongoing": false, "range": { "to": "2026-12-19T10:30:00.000Z" }, "summary": { "views": 2 } }),
    );

    // Wednesday 20:00 UTC is Thursday 03:00 in Jakarta. Monday is 0.
    let hours = report(&test, "period=7d&tz=420").await["hours"].clone();

    assert_eq!(hours[0], json!({ "day": 3, "hour": 3, "views": 1 }));
}

#[tokio::test]
async fn details_of_a_point_use_the_time_of_the_report() {
    let test = owner_at(NOW).await;

    seed(
        &test.app,
        &[
            json!({ "at": "2024-04-13 23:55:00" }),
            json!({ "at": "2024-04-14 23:05:00" }),
            json!({ "at": "2024-04-14 23:05:01" }),
            json!({ "at": "2024-02-20 11:01:00", "slug": "one", "referrer": "google.com", "group": "search" }),
            json!({ "at": "2024-02-20 12:01:00", "slug": "two", "referrer": "google.co.uk", "group": "search" }),
            json!({ "at": "2024-02-20 12:02:00", "slug": "three", "referrer": "example.com", "group": "internal" }),
            json!({ "at": "2024-02-20 14:01:00", "slug": "four" }),
            json!({ "at": "2024-02-21 00:00:00", "slug": "tomorrow" }),
        ],
    );

    let base = "breakdown?site=example.com&period=24h";
    let as_of = "asOf=2024-04-14T23:05:00.000Z";
    let bucket = "bucket=2024-04-14%2023:00";

    assert_eq!(api(&test, &format!("{base}&{as_of}&{bucket}")).await["views"], 1);
    assert_has(&api(&test, &format!("{base}&{as_of}&quality=channels")).await, json!([{ "views": 1 }]));

    for wrong in [
        as_of.to_string(),
        format!("asOf=2024-04-14&{bucket}"),
        "asOf=2999-01-01T00:00:00.000Z&quality=channels".to_string(),
        format!("{as_of}&bucket=2024-04-14"),
        format!("{as_of}&bucket="),
        "quality=x".to_string(),
        format!("{as_of}&{bucket}&quality=channels"),
    ] {
        assert_eq!(status(&test, &format!("{base}&{wrong}")).await, 400, "{wrong}");
    }

    let day = "period=custom&from=2024-02-19&to=2024-02-21&bucket=2024-02-20";

    assert_eq!(
        report(&test, day).await,
        json!({
            "views": 4,
            "pages": [
                { "slug": "four", "path": "/four/", "views": 1 }, { "slug": "one", "path": "/one/", "views": 1 },
                { "slug": "three", "path": "/three/", "views": 1 }, { "slug": "two", "path": "/two/", "views": 1 },
            ],
            "sources": [
                { "name": "Google", "channel": "search", "views": 2 },
                { "name": "Direct", "channel": "direct", "views": 1 },
            ],
        })
    );
    assert_has(
        &report(&test, &format!("{day}&channel=internal")).await,
        json!({ "views": 1, "sources": [{ "channel": "internal" }] }),
    );
}

#[tokio::test]
async fn wrong_settings_are_refused() {
    let test = owner_at(NOW).await;

    for (query, error) in [
        ("period=7d", "Missing site"),
        ("site=example.com&period=2d", "Unknown period"),
        ("site=example.com&tz=841", "Unknown time zone"),
        ("site=example.com&back=-2", "Invalid period offset"),
        ("site=example.com&period=12mo&back=9999", "Invalid period offset"),
        ("site=example.com&period=all&back=1", "Invalid period offset"),
        ("site=example.com&period=custom&from=2024-01-01", "Choose valid start and end dates."),
        ("site=example.com&period=custom&from=2024-02-30&to=2024-03-01", "Choose valid start and end dates."),
        (
            "site=example.com&period=custom&from=2024-01-01&to=2023-12-31",
            "The end date must be on or after the start date.",
        ),
        ("site=example.com&period=custom&from=2024-01-01&to=2025-01-01", "Choose a range of up to 366 days."),
        ("site=example.com&period=custom&from=2026-12-21&to=2026-12-21", "Choose an end date no later than today."),
        ("site=example.com&period=custom&from=9999-12-31&to=9999-12-31", "Choose an end date no later than today."),
        ("site=example.com&browser=Chrome%00", "Unknown browser"),
        ("site=example.com&country=USA", "Unknown country"),
        ("site=example.com&city=US:", "Unknown city"),
        ("site=example.com&excludeReferrer=nope:Google", "Unknown referrer exclusion"),
        ("site=example.com&referrer=t.co", "Unknown referrer"),
        ("site=example.com&utm_medium=bad%00tag", "Invalid campaign filter"),
    ] {
        let reply = test.get(&format!("/dashboard/api/breakdown?{query}")).await;

        assert_eq!((reply.status.as_u16(), reply.json()), (400, json!({ "error": error })), "{query}");
    }

    let long = "x".repeat(129);

    assert_eq!(status(&test, &format!("breakdown?site=example.com&device={long}")).await, 400);

    for path in ["breakdown?site=nope.com", "live?site=nope.com", "pages?site=nope.com&q=a"] {
        assert_eq!(status(&test, path).await, 404, "{path}");
    }
}

#[tokio::test]
async fn pages_sources_and_devices_compare_with_the_period_before() {
    let test = owner_at(NOW).await;
    let google = json!({ "slug": "landing", "referrer": "google.com", "group": "search" });
    let with = |change: Value| {
        let mut row = google.clone();

        row.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());

        row
    };

    seed(
        &test.app,
        &[
            with(json!({ "at": "2026-12-20 11:59:00", "hash": "a", "engaged": 15_000, "scroll": 100 })),
            json!({ "at": "2026-12-20 11:58:00", "slug": "internal", "hash": "a", "group": "internal", "referrer": "example.com" }),
            with(json!({ "at": "2026-12-19 11:00:00", "hash": "a", "scroll": 70 })),
            with(json!({ "at": "2026-12-10 10:00:00", "hash": "b", "referrer": "google.co.id" })),
            json!({ "at": "2026-12-20 11:57:00", "slug": "social", "hash": "c", "group": "social", "referrer": "t.co" }),
            json!({ "at": "2026-12-20 11:56:00", "slug": "direct", "hash": "d" }),
            json!({ "at": "2026-12-20 11:55:00", "type": "like", "slug": "direct", "value": 4 }),
        ],
    );

    let data = report(&test, "period=7d&channel=search").await;

    // A like has no source, so it is not in a report about one.
    assert_has(
        &data["summary"],
        json!({ "views": 2, "likes": 0, "visitors": 1, "external_views": 2, "bounce_rate": 0 }),
    );
    assert_has(
        &data["pages"],
        json!([{ "slug": "landing", "path": "/landing/", "views": 2, "visitors": 1, "timed_views": 1,
            "avg_engaged_seconds": 15, "reading_views": 1, "completed_reads": 1, "scroll_views": 2,
            "avg_scroll_depth": 85, "likes": 0, "previous_views": 1 }]),
    );
    assert_has(
        &data["channels"],
        json!([{ "channel": "search", "views": 2, "visitors": 1, "timed_views": 1, "avg_engaged_seconds": 15,
            "previous_views": 1 }]),
    );
    assert_eq!(data["referrers"], json!([{ "name": "Google", "channel": "search", "views": 2, "previous_views": 1 }]));
    assert_has(
        &data["devices"],
        json!([{ "name": "desktop", "views": 2, "timed_views": 1, "avg_engaged_seconds": 15 }]),
    );
    assert_eq!(api(&test, "live?site=example.com&channel=search").await["live"], 1);

    let all = report(&test, "period=7d").await;

    assert_eq!(each(&all["entry_pages"], "slug"), ["landing", "direct", "social"]);
    assert!(all["entry_pages"][0].get("reading_views").is_none());
    assert_eq!(each(&all["channels"], "channel"), ["search", "direct", "social"]);
    assert_eq!(all["pages"][1]["likes"], 4);
}

#[tokio::test]
async fn old_rows_get_the_channel_of_today() {
    let test = owner_at(NOW).await;
    let rows = [
        // The first version matched "t.co" inside the name.
        ("chatgpt.com", "social", "ai", "ChatGPT"),
        ("gemini.google.com", "search", "ai", "Gemini"),
        ("mail.google.com", "search", "other", "Gmail"),
        ("com.google.android.youtube", "search", "social", "YouTube"),
        ("l.threads.com", "other", "social", "Threads"),
        ("ya.ru", "other", "search", "Yandex"),
        ("google.co.id", "search", "search", "Google"),
        ("WWW.GitHub.com", "other", "social", "GitHub"),
        ("notchatgpt.com", "other", "other", "notchatgpt.com"),
        ("reddit.com", "campaign", "campaign", "Reddit"),
        ("claude.ai", "campaign", "ai", "Claude"),
        ("promo..perplexity.ai", "campaign", "campaign", "Perplexity"),
        ("", "other", "other", "other"),
    ];

    seed(&test.app, &rows.map(|(referrer, stored, ..)| json!({ "ago": HOUR, "referrer": referrer, "group": stored })));

    let data = report(&test, "period=7d").await;
    let referrers = data["referrers"].as_array().unwrap();

    assert_eq!(referrers.len(), rows.len());

    for (referrer, _, channel, name) in rows {
        let row = json!({ "name": name, "channel": channel, "views": 1, "previous_views": 0 });

        assert!(referrers.contains(&row), "{referrer}");
        assert_eq!(report(&test, &format!("referrer={name}&channel={channel}")).await["summary"]["views"], 1);
    }

    for channel in ["ai", "search", "social", "campaign", "other"] {
        let views = rows.iter().filter(|row| row.2 == channel).count();

        assert_eq!(report(&test, &format!("channel={channel}")).await["summary"]["views"], views, "{channel}");
        assert_eq!(
            report(&test, &format!("excludeChannel={channel}")).await["summary"]["views"],
            rows.len() - views,
            "{channel}"
        );
    }
}

#[tokio::test]
async fn hosts_of_one_website_are_joined_before_a_list_is_cut() {
    let test = owner_at(NOW).await;
    let mut events = Vec::new();

    for index in 0..30 {
        let row =
            json!({ "at": "2026-12-17 09:00:00", "referrer": format!("site-{index}.example.org"), "group": "other" });

        events.extend(repeat(2, row));
    }

    for ending in ["com", "co.id", "de"] {
        let row = json!({ "at": "2026-12-17 09:00:00", "referrer": format!("google.{ending}"), "group": "search" });

        events.push(row);
    }

    seed(&test.app, &events);

    let data = report(&test, "period=7d").await;
    let google = json!({ "name": "Google", "channel": "search", "views": 3 });

    assert_eq!(data["referrers"].as_array().unwrap().len(), 20);
    assert_has(&data["referrers"][0], google.clone());
    assert_eq!(data["series"]["points"][3]["top_source"], google);
}

#[tokio::test]
async fn filters_exclude_and_combine() {
    let test = owner_at(NOW).await;
    let mut minute = 0;
    let mut event = |slug: &str, change: Value| {
        minute += 1;

        let mut row = json!({ "at": format!("2026-12-20 11:{minute:02}:00"), "slug": slug, "hash": slug,
            "group": "social", "referrer": "reddit.com", "country": "US", "city": "Boston" });

        row.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());

        row
    };

    seed(
        &test.app,
        &[
            event("keep-direct", json!({ "group": "direct", "referrer": "direct" })),
            event("blocked", json!({ "group": "search", "referrer": "google.com" })),
            event("internal", json!({ "group": "internal", "referrer": "example.com" })),
            event("search-google", json!({ "group": "search", "referrer": "google.com" })),
            event("campaign-google", json!({ "group": "campaign", "referrer": "Google" })),
            event("mobile", json!({ "device": "mobile" })),
            event("firefox", json!({ "browser": "Firefox" })),
            event("linux", json!({ "os": "Linux" })),
            event("canada", json!({ "country": "CA" })),
            event("seattle", json!({ "city": "Seattle" })),
            event("unknown", json!({ "country": null, "city": null, "device": "tablet", "browser": null })),
        ],
    );

    let data = report(
        &test,
        "excludePage=blocked&excludeChannel=internal&excludeReferrer=search:Google&excludeDevice=mobile\
        &excludeBrowser=Firefox&excludeOs=Linux&excludeCountry=CA&excludeCity=US:Seattle",
    )
    .await;

    assert_eq!(each(&data["pages"], "slug"), ["campaign-google", "keep-direct", "unknown"]);
    assert_eq!(data["countries"], json!([{ "code": "US", "views": 2 }, { "code": "Unknown", "views": 1 }]));
    assert_eq!(
        data["cities"],
        json!([
            { "city": "Boston", "country": "US", "views": 2 }, { "city": "Unknown", "country": "Unknown", "views": 1 },
        ])
    );
    assert_eq!(data["browsers"], json!([{ "name": "Chrome", "views": 2 }, { "name": "Unknown", "views": 1 }]));

    for (query, views) in [
        ("country=Unknown&city=Unknown:Unknown", 1),
        ("excludeCountry=Unknown", 10),
        ("device=mobile", 1),
        ("browser=Firefox&os=Windows", 1),
        ("os=Linux&browser=Firefox", 0),
        ("city=US:Seattle", 1),
        ("referrer=Google", 2),
    ] {
        assert_eq!(report(&test, query).await["summary"]["views"], views, "{query}");
    }
}

#[tokio::test]
async fn campaigns_filter_by_each_tag() {
    let test = owner_at(NOW).await;
    let at = "2024-05-22 09:00:00";

    seed(
        &test.app,
        &[
            json!({ "at": at, "utm": ["a", "email", "hello world"], "group": "campaign" }),
            json!({ "at": at, "utm": ["b", "email", "launch"], "group": "campaign" }),
            json!({ "at": at, "utm": [null, "email", null] }),
            json!({ "at": "2024-05-21 09:00:00", "utm": ["a", "email", "hello world"], "group": "campaign" }),
            json!({ "at": at, "type": "like" }),
            json!({ "at": at, "type": "outbound" }),
        ],
    );

    let day = "period=custom&from=2024-05-22&to=2024-05-22";
    let tagged = report(&test, &format!("{day}&utm_source=A&utm_medium=email&utm_campaign=hello+world")).await;

    assert_has(
        &tagged,
        json!({ "summary": { "views": 1, "likes": 0 }, "previous": { "views": 1 }, "outbound": [],
            "campaigns": [{ "source": "a", "medium": "email", "campaign": "hello world", "views": 1, "previous_views": 1 }] }),
    );
    assert_eq!(report(&test, &format!("{day}&utm_medium=email")).await["summary"]["views"], 3);
    assert_has(
        &report(&test, &format!("{day}&quality=campaigns")).await,
        json!([
            { "name": null, "medium": "email", "campaign": null, "views": 1, "avg_scroll_depth": null },
            { "name": "a", "medium": "email", "campaign": "hello world", "views": 1 },
            { "name": "b", "medium": "email", "campaign": "launch", "views": 1 },
        ]),
    );
}

#[tokio::test]
async fn the_quality_of_sources_counts_a_visitor_once() {
    let test = owner_at(NOW).await;
    let social = |change: Value| {
        let mut row = json!({ "at": "2024-04-14 13:10:00", "group": "social", "referrer": "x.com" });

        row.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());

        row
    };

    seed(
        &test.app,
        &[
            social(json!({ "hash": "a", "referrer": "t.co", "engaged": 10_000, "scroll": 90 })),
            social(json!({ "hash": "a", "referrer": "twitter.com", "engaged": 1, "scroll": 0 })),
            social(json!({ "hash": "b", "scroll": 60 })),
            social(json!({ "hash": "b", "group": "internal", "slug": "post" })),
            social(json!({ "hash": "c" })),
            social(json!({ "hash": null, "engaged": 30_000 })),
            social(json!({ "hash": "c", "site": "other.com" })),
        ],
    );

    let day = "period=custom&from=2024-04-14&to=2024-04-14&page=home&quality=";
    let numbers = |name: &str, detail: Value| {
        json!([{ "name": name, "detail": detail, "views": 5, "visitors": 3, "bounced": 1, "reading_views": 2,
            "completed_reads": 1, "scroll_views": 3, "avg_scroll_depth": 50.0 }])
    };

    assert_eq!(report(&test, &format!("{day}channels")).await, numbers("Social", json!(null)));
    assert_eq!(report(&test, &format!("{day}referrers")).await, numbers("X", json!("Social")));
    assert_eq!(report(&test, &format!("{day}referrers&excludeChannel=social")).await, json!([]));
}

#[tokio::test]
async fn journeys_and_exits_follow_all_views_of_a_visitor() {
    let test = owner_at(NOW).await;

    seed(
        &test.app,
        &[
            json!({ "at": "2026-12-19 23:50:00", "slug": "yesterday" }),
            json!({ "at": "2026-12-20 00:01:00", "slug": "first" }),
            json!({ "at": "2026-12-20 10:00:00", "slug": "article", "group": "search" }),
            json!({ "at": "2026-12-20 10:00:00", "slug": "article", "group": "search" }),
            json!({ "at": "2026-12-20 10:00:01", "slug": "other", "site": "other.com" }),
            json!({ "at": "2026-12-20 10:00:02", "slug": "legacy", "hash": null }),
            json!({ "at": "2026-12-20 10:00:03", "slug": "unrelated", "type": "like" }),
            json!({ "at": "2026-12-20 10:10:00", "slug": "middle", "group": "internal" }),
            json!({ "at": "2026-12-20 10:40:00", "slug": "last", "group": "search" }),
            json!({ "at": "2026-12-20 11:10:01", "slug": "alone", "hash": "b" }),
            // Too recent: the visitor can still go on.
            json!({ "at": "2026-12-20 11:30:01", "slug": "recent" }),
        ],
    );

    let all = report(&test, "period=7d").await;

    assert_eq!(
        all["journeys"],
        json!([
            { "path": "/article/", "next_path": "/middle/", "transitions": 1 },
            { "path": "/middle/", "next_path": "/last/", "transitions": 1 },
        ])
    );
    assert_eq!(
        all["exits"],
        json!([
            { "path": "/alone/", "exits": 1, "eligible_views": 1 },
            { "path": "/first/", "exits": 1, "eligible_views": 1 },
            { "path": "/last/", "exits": 1, "eligible_views": 1 },
        ])
    );
    assert_has(&all["reader_totals"], json!({ "transitions": 2, "exits": 3 }));

    let filtered = report(&test, "period=7d&page=article&channel=search").await;

    assert_eq!((&filtered["journeys"], &filtered["exits"]), (&json!([all["journeys"][0]]), &json!([])));

    // A page that is filtered out makes no step that nobody took.
    let excluded = report(&test, "period=7d&excludePage=middle").await;

    assert_eq!((&excluded["journeys"], &excluded["exits"]), (&json!([]), &all["exits"]));
}

#[tokio::test]
async fn clicks_and_missing_pages_are_counted_beyond_their_lists() {
    let test = owner_at(NOW).await;
    let mut events = vec![
        json!({ "ago": HOUR, "hash": "a", "referrer": "google.com", "group": "search" }),
        json!({ "ago": HOUR, "type": "click", "path": "Sign up", "hash": "a" }),
        json!({ "ago": HOUR, "type": "click", "path": "Sign up", "hash": "a" }),
        json!({ "ago": HOUR, "type": "click", "path": "Sign up", "hash": "b", "slug": "post" }),
        json!({ "ago": HOUR, "type": "outbound", "path": "docs.example", "hash": null }),
        json!({ "ago": HOUR, "type": "outbound", "path": "docs.example", "hash": null }),
    ];
    let missing = |path: &str, referrer: &str, group: &str| {
        json!({ "ago": HOUR, "type": "missing", "slug": "missing", "hash": null, "path": path, "referrer": referrer,
            "group": group })
    };

    events.extend((0..60).map(|index| missing(&format!("/a{index}/"), "t.co", "social")));
    events.extend([
        missing("/z/", "t.co", "social"),
        missing("/z/", "x.com", "social"),
        missing("/y/", "/docs.github.com", "internal"),
        missing("/y/", "/docs.github.com", "internal"),
        missing("/y/", "/docs.github.com", "internal"),
        missing("/y/", "direct", "direct"),
        missing("/y/", "other", "other"),
    ]);
    seed(&test.app, &events);

    let data = report(&test, "period=7d").await;

    assert_eq!(data["summary"]["views"], 1);
    assert_eq!(data["buttons"], json!([{ "name": "Sign up", "clicks": 3, "visitors": 2 }]));
    assert_eq!(data["outbound"], json!([{ "slug": "home", "destination": "docs.example", "clicks": 2 }]));
    assert_has(&data["reader_totals"], json!({ "clicks": 2, "button_clicks": 3 }));
    assert_eq!(
        data["missing"].as_array().unwrap()[..3],
        [
            json!({ "path": "/y/", "source": "/docs.github.com", "hits": 3 }),
            json!({ "path": "/y/", "source": null, "hits": 2 }),
            json!({ "path": "/z/", "source": "X", "hits": 2 }),
        ]
    );
    assert_eq!((data["missing"].as_array().unwrap().len(), &data["missing_hits"]), (50, &json!(67)));

    let page = report(&test, "period=7d&page=post").await;

    assert_eq!(page["buttons"], json!([{ "name": "Sign up", "clicks": 1, "visitors": 1 }]));
    assert_eq!((&page["missing"], &page["missing_hits"]), (&json!([]), &json!(null)));
}

#[tokio::test]
async fn reading_times_and_scroll_depths_fall_into_fixed_bins() {
    let test = owner_at(NOW).await;
    let times = [9999, 10_000, 29_999, 30_000, 59_999, 60_000, 179_999, 180_000, 599_999, 600_000, 0];
    let depths = [0, 24, 25, 49, 50, 74, 75, 100];
    let mut events: Vec<Value> = times.map(|time| json!({ "ago": HOUR, "engaged": time })).to_vec();

    events.extend(depths.map(|depth| json!({ "ago": HOUR, "scroll": depth })));
    seed(&test.app, &events);

    let data = report(&test, "period=7d").await;

    assert_eq!(each(&data["engagement"]["bins"], "views"), [1, 2, 2, 2, 2, 1]);
    assert_eq!(
        data["engagement"]["bins"][5],
        json!({ "label": "10m+", "min_seconds": 600, "max_seconds": null, "views": 1 })
    );
    assert_eq!(data["engagement"]["total"], 10);
    assert_eq!(each(&data["scroll"]["bins"], "views"), [2, 2, 2, 2]);
    assert_eq!(data["scroll"]["bins"][0], json!({ "label": "Under 25%", "min_depth": 0, "max_depth": 25, "views": 2 }));
    assert_eq!(data["summary"]["avg_scroll_depth"], json!(397.0 / 8.0));
}

#[tokio::test]
async fn a_page_is_found_by_its_id_its_path_or_its_address() {
    let test = owner_at(NOW).await;

    seed(
        &test.app,
        &[
            json!({ "ago": MINUTE, "slug": "post", "path": "/blog/post/", "hash": "a" }),
            json!({ "ago": MINUTE, "slug": "post", "path": "/post/", "hash": "b" }),
            json!({ "ago": 2 * MINUTE, "slug": "blog/post", "path": "/blog/post/", "hash": "c" }),
            json!({ "ago": MINUTE, "slug": "/article", "path": "/intro/", "hash": "d" }),
            json!({ "ago": MINUTE, "slug": "other", "path": "/article", "hash": "e" }),
        ],
    );

    for (page, slug, visitors) in [
        // A path means the ID it was last stored with.
        ("/blog/post", "post", 2),
        ("https://example.com/blog/post/?utm=1%23top", "post", 2),
        ("blog/post", "blog/post", 1),
        ("/article", "other", 1),
        ("slug:/article", "/article", 1),
        ("/missing/", "missing", 0),
    ] {
        let data = report(&test, &format!("period=24h&page={page}")).await;

        assert_has(&data, json!({ "page": slug, "summary": { "visitors": visitors } }));
        assert_eq!(api(&test, &format!("live?site=example.com&page={page}")).await["live"], visitors, "{page}");
    }
}

#[tokio::test]
async fn the_page_search_ranks_full_matches_first() {
    let test = owner_at(NOW).await;
    let mut events = vec![
        json!({ "slug": "fix", "path": "/fix/" }),
        json!({ "slug": "images", "path": "/posts/fixing-blurry-images/" }),
        json!({ "slug": "images", "path": "/posts/unrelated/" }),
        json!({ "slug": "blue", "path": "/fix/" }),
        json!({ "slug": "hidden", "path": "/fixing-blurry/", "site": "other.com" }),
        json!({ "slug": "later", "path": "/fix-blue/", "ago": -DAY }),
        json!({ "slug": "sign", "path": "/story_%/" }),
    ];

    events.extend(repeat(4, json!({ "slug": "misc", "path": "/flying-ix-blur/" })));
    events.extend((0..23).map(|index| json!({ "slug": format!("item-{index:02}") })));
    seed(&test.app, &events);

    let search = async |query: &str| api(&test, &format!("pages?site=example.com&q={query}")).await;
    let slugs = async |query: &str| each(&search(query).await["pages"], "slug");

    assert_eq!(slugs("FiX+++bl").await, ["blue", "images", "misc"]);
    assert_eq!(search("fxng+blrr").await["pages"][0]["path"], "/posts/fixing-blurry-images/");
    assert_eq!(slugs("fix").await[0], "fix");
    assert_eq!(slugs("fix+bl+missing").await, [json!(null); 0]);
    // A sign is no pattern.
    assert_eq!(slugs("_%25").await, ["sign"]);

    let last = search("item&offset=20").await;

    assert_eq!((last["pages"].as_array().unwrap().len(), &last["more"]), (3, &json!(false)));
    assert_eq!(search("item&offset=10").await["more"], true);

    for query in ["", "a&offset=-1", "a&offset=x"] {
        assert_eq!(status(&test, &format!("pages?site=example.com&q={query}")).await, 400);
    }
}

#[tokio::test]
async fn a_report_over_all_sites_keeps_their_pages_apart() {
    let test = owner_at(NOW).await;

    run(
        &test.app,
        // A row added by hand can have an ID of its own, "www." and capitals.
        "DELETE FROM sites;
        INSERT INTO sites (id, name, domain, created_at, removed_at) VALUES ('a.com', 'A', 'a.com', '', NULL),
          ('b', 'B', 'www.New-B.com', '', NULL), ('gone.com', 'Gone', 'gone.com', '', '2026-01-01 00:00:00')",
    );
    seed(
        &test.app,
        &[
            json!({ "site": "a.com", "slug": "index", "path": "/", "hash": "a1", "ago": 3 * MINUTE, "referrer": "t.co", "group": "social" }),
            json!({ "site": "a.com", "slug": "about", "hash": "a1", "ago": 2 * MINUTE, "referrer": "internal", "group": "internal" }),
            json!({ "site": "b", "slug": "index", "path": "/", "hash": "b1", "ago": MINUTE, "device": "mobile" }),
            json!({ "site": "b", "slug": "index", "path": "/", "hash": "b2", "ago": MINUTE }),
            json!({ "site": "b", "slug": "index", "type": "click", "path": "Buy", "hash": "b2", "ago": MINUTE }),
            json!({ "site": "a.com", "slug": "missing", "type": "missing", "path": "/old/", "hash": null, "referrer": "/about/", "group": "internal", "ago": MINUTE }),
            json!({ "site": "gone.com", "slug": "index", "path": "/", "hash": "g1", "ago": MINUTE }),
            json!({ "site": "a.com", "slug": "index", "path": "/", "hash": "a2", "ago": 9 * DAY }),
        ],
    );

    let data = api(&test, "breakdown?site=all&period=7d").await;

    assert_has(
        &data,
        json!({
            "site": "all", "summary": { "views": 4, "visitors": 3, "pages": 3 },
            "pages": [
                { "slug": "new-b.com/index", "path": "new-b.com/", "views": 2 },
                { "slug": "a.com/about", "path": "a.com/about/", "views": 1 },
                { "slug": "a.com/index", "path": "a.com/", "views": 1, "previous_views": 1 },
            ],
            "journeys": [{ "path": "a.com/", "next_path": "a.com/about/", "transitions": 1 }],
            "buttons": [{ "name": "Buy", "clicks": 1 }],
            "missing": [{ "path": "a.com/old/", "source": "a.com/about/", "hits": 1 }],
            "projects": [
                { "id": "a.com", "name": "A", "domain": "a.com", "views": 2, "visitors": 1, "previous_views": 1 },
                { "id": "b", "name": "B", "domain": "www.New-B.com", "views": 2, "visitors": 2, "previous_views": 0 },
            ],
        }),
    );
    assert_eq!(api(&test, "live?site=all").await["live"], 3);
    assert_eq!(
        api(&test, "pages?site=all&q=new-b").await,
        json!({ "pages": [{ "slug": "new-b.com/index", "path": "new-b.com/" }], "more": false })
    );

    for page in ["new-b.com/index", "new-b.com/", "slug:new-b.com/index", "https://www.new-b.com/"] {
        let data = api(&test, &format!("breakdown?site=all&period=7d&page={page}")).await;

        assert_has(&data, json!({ "page": "new-b.com/index", "summary": { "views": 2 } }));
    }

    assert_eq!(api(&test, "breakdown?site=all&period=7d&page=index").await["summary"]["views"], 0);
    assert_eq!(api(&test, "breakdown?site=all&period=7d&excludePage=new-b.com/index").await["summary"]["views"], 2);

    run(&test.app, "UPDATE sites SET removed_at = '2026-01-01 00:00:00'");
    assert_eq!(status(&test, "breakdown?site=all").await, 404);
}

#[tokio::test]
async fn a_report_has_notes_about_what_stands_out() {
    let test = owner_at(NOW).await;

    seed(&test.app, &repeat(12, json!({ "ago": HOUR, "hash": null, "referrer": "google.com", "group": "search" })));

    assert_eq!(
        report(&test, "period=7d").await["insights"][0],
        json!({
            "kind": "peak",
            "tone": "good",
            "label": "Busiest day",
            "name": "Sun, Dec 20",
            "figure": "12 views",
            "detail": "a typical day had none",
        })
    );
}

#[tokio::test]
async fn the_speed_report_uses_the_value_that_three_of_four_views_reach() {
    let test = owner_at(NOW).await;
    let fast = |ms: i64| json!({ "ago": HOUR, "slug": "fast", "lcp": ms, "cls": 0 });
    let slow = |ms: i64| json!({ "ago": HOUR, "slug": "slow", "device": "mobile", "lcp": ms, "inp": 600, "cls": 0.3 });

    add_site(&test.app, "other.com", "Other");
    seed(
        &test.app,
        &[
            [100, 200, 300, 2500].map(fast).to_vec(),
            // The order of the views does not matter.
            [5000, 1000, 4100, 4000, 3000, 2000, 6000, 2600].map(slow).to_vec(),
            // Too few to say something about this page, and views without numbers count nowhere.
            repeat(4, json!({ "ago": HOUR, "slug": "rare", "lcp": 60_000 })),
            repeat(9, json!({ "ago": HOUR, "slug": "old" })),
            repeat(5, json!({ "ago": 8 * DAY, "slug": "slow", "lcp": 1500 })),
            repeat(5, json!({ "ago": HOUR, "slug": "fast", "site": "other.com", "lcp": 9000 })),
        ]
        .concat(),
    );
    seed(&test.app, &[fast(400)]);

    let data = report(&test, "period=7d&speed=1").await;

    assert_has(
        &data,
        json!({
            "lcp": { "value": 6000, "previous": 1500, "views": 17, "good": 7, "poor": 7 },
            "inp": { "value": 600, "previous": null, "views": 8, "good": 0, "poor": 8 },
            "cls": { "value": 0.3, "previous": null, "views": 13, "good": 5, "poor": 8 },
            "devices": [
                { "name": "desktop", "lcp": 60_000, "inp": null, "cls": 0, "measured": 9 },
                { "name": "mobile", "lcp": 4100, "inp": 600, "cls": 0.3, "measured": 8 },
            ],
            "pages": [
                { "slug": "slow", "path": "/slow/", "lcp": 4100, "measured": 8 },
                { "slug": "fast", "path": "/fast/", "lcp": 400, "measured": 5 },
            ],
        }),
    );
    assert_eq!(each(&report(&test, "period=7d&speed=1&device=desktop").await["pages"], "slug"), ["fast"]);
    assert_eq!(report(&test, "period=all&speed=1").await["lcp"]["previous"], Value::Null);
    assert_eq!(
        each(&api(&test, "breakdown?site=all&period=7d&speed=1").await["pages"], "slug"),
        ["other.com/fast", "example.com/slow", "example.com/fast"]
    );
    assert_eq!(status(&test, "breakdown?site=example.com&speed=1&quality=channels").await, 400);

    // Only the 50 slowest pages. Without a number, a page is not one of the slowest by it.
    add_site(&test.app, "many.com", "Many");
    seed(
        &test.app,
        &(0..60)
            .flat_map(|page| {
                repeat(5, json!({ "ago": HOUR, "site": "many.com", "slug": format!("p{page:02}"), "lcp": 1000 + page }))
            })
            .collect::<Vec<_>>(),
    );

    let many = each(&api(&test, "breakdown?site=many.com&period=7d&speed=1").await["pages"], "slug");

    assert_eq!((many.len(), many[0].as_str(), many[49].as_str()), (50, Some("p59"), Some("p10")));
    assert_eq!(status(&test, "breakdown?site=example.com&speed=1&asOf=2026-12-20T11:30:00.000Z").await, 200);
}
