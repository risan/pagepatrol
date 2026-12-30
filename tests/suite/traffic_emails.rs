//! The weekly email and the emails about much more traffic than usual.

use std::sync::atomic::Ordering;

use crate::common::TestApp;
use crate::traffic_seed::*;
use pagepatrol::config::Config;
use pagepatrol::mail::{Email, Mailer};
use serde_json::{Value, json};

/// Monday, 08:00 in Berlin.
const MONDAY: &str = "2026-06-15T06:00:00Z";

/// A server in Berlin with the site `example.com`.
async fn berlin(change: impl FnOnce(&mut Config)) -> TestApp {
    let test = TestApp::with(|config| {
        config.time_zone = jiff::tz::TimeZone::get("Europe/Berlin").unwrap();
        config.time_zone_name = "Europe/Berlin".to_string();
        change(config);
    })
    .await;

    add_site(&test.app, "example.com", "Example");
    test.set_now(millis(MONDAY));

    test
}

async fn hourly(test: &TestApp) -> Vec<Email> {
    pagepatrol::traffic::hourly(&test.app).await;

    test.emails()
}

fn fail(test: &TestApp, value: bool) {
    match &test.app.mailer {
        Mailer::Fake { fail, .. } => fail.store(value, Ordering::SeqCst),
        _ => unreachable!("the test mailer is a fake"),
    }
}

fn views(count: usize, change: Value) -> Vec<Value> {
    (0..count)
        .map(|index| {
            let mut row = change.clone();

            row["hash"] = json!(format!("v{index}"));

            row
        })
        .collect()
}

/// The weekly email of this week is done, so a test gets only the spikes.
fn skip_weekly(test: &TestApp) {
    run(&test.app, "INSERT INTO notifications (site, kind, sent_period) VALUES ('', 'weekly', '2999-01-01')");
}

#[tokio::test]
async fn the_weekly_email_compares_two_local_weeks() {
    let test = berlin(|_| {}).await;

    add_site(&test.app, "quiet.com", "Quiet <1>");
    seed(
        &test.app,
        &[
            // The week starts on Sunday at 22:00 UTC.
            views(
                1200,
                json!({ "at": "2026-06-07 22:00:00", "slug": "index", "path": "/", "referrer": "t.co", "group": "social" }),
            ),
            views(34, json!({ "at": "2026-06-14 21:59:59", "slug": "a", "path": "/a&b/" })),
            views(1000, json!({ "at": "2026-06-07 21:59:59" })),
            views(5, json!({ "at": "2026-06-14 22:00:00" })),
            vec![json!({ "at": "2026-06-10 10:00:00", "type": "like", "value": 3 })],
        ]
        .concat(),
    );

    // Until 08:00, only the week before is due.
    test.advance(-1000);
    assert_eq!(hourly(&test).await[0].subject, "Weekly report: 1,000 views, Jun 1 – Jun 7");
    test.advance(1000);

    let emails = hourly(&test).await;

    assert_eq!(emails.len(), 1);

    let Email { subject, text, html } = &emails[0];

    assert_eq!(subject, "Weekly report: 1,234 views, Jun 8 – Jun 14");
    assert_eq!(
        text,
        "Example
1,234 page views (+23%)
1,200 visitors (+20%)
3 likes (0 the week before)

Page views per day: Mon 1,200, Tue 0, Wed 0, Thu 0, Fri 0, Sat 0, Sun 34

Top pages:
- Home page: 1,200
- /a&b/: 34

Top sources:
- X: 1,200
- Direct: 34

Dashboard: https://stats.example.com/dashboard?site=example.com&period=custom&from=2026-06-08&to=2026-06-14

Quiet <1>
No page views or likes, as in the week before.

Dashboard: https://stats.example.com/dashboard?site=quiet.com&period=custom&from=2026-06-08&to=2026-06-14

Jun 8 – Jun 14 (Europe/Berlin time), compared with the week before. Sent by PagePatrol."
    );
    assert!(html.contains(r#"<a href="https://example.com/a&amp;b/" "#));
    assert!(html.contains("<b>No views or likes, as in the week before:</b>") && html.contains("Quiet &lt;1&gt;</a>"));

    // Once a week.
    test.advance(HOUR);
    assert_eq!(hourly(&test).await, []);
    test.advance(7 * DAY - HOUR);
    assert_eq!(hourly(&test).await[0].subject, "Weekly report: 5 views, Jun 15 – Jun 21");
}

#[tokio::test]
async fn the_weekly_email_names_pages_that_became_slower() {
    let test = berlin(|_| {}).await;
    let weeks = |slug: &str, count: usize, before: Value, now: Value| {
        [("2026-06-03 10:00:00", before), ("2026-06-10 10:00:00", now)]
            .into_iter()
            .flat_map(|(at, mut row)| {
                row["at"] = json!(at);
                row["slug"] = json!(slug);

                views(count, row)
            })
            .collect::<Vec<_>>()
    };

    seed(
        &test.app,
        &[
            weeks("slow", 20, json!({ "lcp": 2100 }), json!({ "lcp": 3440 })),
            // One line for a page, however much of it became slower, and with its newest address.
            weeks("jumpy", 20, json!({ "cls": 0, "inp": 150, "path": "/z-old/" }), json!({ "cls": 0.24, "inp": 320 })),
            // Exactly a quarter worse, and only the third one of these fits.
            weeks("exact", 20, json!({ "cls": 0.084 }), json!({ "cls": 0.105 })),
            weeks("poor", 20, json!({ "lcp": 4100 }), json!({ "lcp": 5400 })),
            // Still good, only a little slower, and too few views.
            weeks("good", 20, json!({ "lcp": 800 }), json!({ "lcp": 2500 })),
            weeks("same", 20, json!({ "lcp": 3000 }), json!({ "lcp": 3700 })),
            weeks("rare", 19, json!({ "lcp": 1000 }), json!({ "lcp": 9000 })),
        ]
        .concat(),
    );

    let Email { text, html, .. } = &hourly(&test).await[0];

    assert!(
        text.contains(
            "
Slower than the week before:
- /jumpy/: answers a click after 320 ms, was 150 ms; page jumps 0.24, was 0.00
- /slow/: main content after 3.5 s, was 2.1 s
- /poor/: main content after 5.4 s, was 4.1 s

Dashboard: "
        ),
        "{text}"
    );
    assert!(html.contains("<b>Slower than the week before</b><div>/jumpy/: answers a click"), "{html}");
}

#[tokio::test]
async fn a_failed_email_is_tried_again_an_hour_later() {
    let test = berlin(|_| {}).await;

    fail(&test, true);
    assert_eq!(hourly(&test).await, []);
    test.advance(HOUR);
    fail(&test, false);
    assert_eq!(hourly(&test).await.len(), 1);
    assert_eq!(hourly(&test).await, []);
}

#[tokio::test]
async fn nothing_is_sent_or_saved_without_a_site_or_a_mail_server() {
    let test = berlin(|_| {}).await;

    run(&test.app, "UPDATE sites SET removed_at = '2026-01-01 00:00:00'");
    assert_eq!(hourly(&test).await, []);
    assert_eq!(test.sql("SELECT COUNT(*) FROM notifications"), 0);

    // The week is still open when the first site comes.
    run(&test.app, "UPDATE sites SET removed_at = NULL");
    assert_eq!(hourly(&test).await.len(), 1);
}

#[tokio::test]
async fn without_a_public_address_the_emails_have_no_dashboard_links() {
    let test = berlin(|config| config.public_url = String::new()).await;
    let email = &hourly(&test).await[0];

    assert!(!email.text.contains("dashboard") && !email.html.contains("Open dashboard"));
}

#[tokio::test]
async fn names_from_visitors_cannot_change_the_email() {
    let test = berlin(|_| {}).await;
    let long = format!("/{}/the-end/", "x".repeat(200));
    let campaign =
        |referrer: &str, group: &str| json!({ "at": "2026-06-10 10:00:00", "referrer": referrer, "group": group });

    seed(
        &test.app,
        &[
            json!({ "at": "2026-06-10 10:00:00", "slug": "a", "path": "@evil.example/a.b", "hash": null }),
            json!({ "at": "2026-06-10 10:00:00", "slug": "b", "path": long, "hash": null }),
            campaign("reddit.com", "social"),
            campaign("Reddit", "campaign"),
            campaign("news\r\n\r\nletter", "campaign"),
        ],
    );

    let Email { text, html, .. } = &hourly(&test).await[0];

    for line in [
        "- @evil.example/a.b: 1".to_string(),
        format!("- /{}…{}/the-end/: 1", "x".repeat(49), "x".repeat(40)),
        "- Reddit (Social): 1".to_string(),
        "- Reddit (Campaigns): 1".to_string(),
        "- news letter: 1".to_string(),
        "At least 1 visitor".to_string(),
    ] {
        assert!(text.lines().any(|own| own == line), "{line}\n{text}");
    }

    assert!(
        html.contains("@evil&zwnj;.&zwnj;example/a&zwnj;.&zwnj;b") && !html.contains(r#"href="https://example.com@"#)
    );
}

#[tokio::test]
async fn an_email_with_many_sites_stays_small_enough_for_gmail() {
    let test = berlin(|_| {}).await;

    let mut events = Vec::new();

    for index in 0..60 {
        let site = format!("site-{index}.com");

        add_site(&test.app, &site, &format!("Site {index}"));

        for page in 0..5 {
            let path = format!("/{page}{}", "&".repeat(90));

            let view = json!({ "site": site, "at": "2026-06-10 10:00:00", "slug": page.to_string(), "path": path });

            events.extend(views(5, view));
        }
    }

    // Fewer views than the others, so it is the last one.
    for (at, lcp) in [("2026-06-03 10:00:00", 2000), ("2026-06-10 10:00:00", 3000)] {
        events.extend(views(20, json!({ "site": "last.com", "at": at, "slug": "slow", "lcp": lcp })));
    }

    add_site(&test.app, "last.com", "Last");
    seed(&test.app, &events);

    let html = &hourly(&test).await[0].html;

    assert!(html[html.find("<b>More sites</b>").unwrap()..].contains("/slow/: main content after 3"));
    assert!(html.len() < 100_000, "{}", html.len());
    assert!(html.contains("<b>More sites</b>"));

    for index in 0..60 {
        assert!(html.contains(&format!("Site {index}</")), "{index}");
    }
}

#[tokio::test]
async fn a_spike_is_three_times_the_usual_day() {
    let test = berlin(|_| {}).await;

    skip_weekly(&test);

    // A usual day has 20 views since the first view 20 days ago.
    for day in 1..=20 {
        seed(&test.app, &views(20, json!({ "ago": day * DAY + HOUR })));
    }

    seed(
        &test.app,
        &views(59, json!({ "ago": 90 * MINUTE, "slug": "hit", "referrer": "news.ycombinator.com", "group": "social" })),
    );
    assert_eq!(hourly(&test).await, []);
    seed(&test.app, &views(1, json!({ "ago": 30 * MINUTE, "slug": "hit" })));

    let emails = hourly(&test).await;

    assert_eq!(emails.len(), 1);

    let Email { subject, text, html } = &emails[0];

    assert_eq!(subject, "example.com: 60 views in 24 hours");
    assert_eq!(
        text,
        "Example
60 page views in 24 hours. A usual day has 20.
The busiest hour started at 06:00, with 59 page views.

Top pages:
- /hit/: 60

Top sources:
- Hacker News: 59
- Direct: 1

Dashboard: https://stats.example.com/dashboard?site=example.com&period=24h

Counted until Jun 15, 08:00 (Europe/Berlin time). You get at most one such email per site in 48 hours. Sent by PagePatrol."
    );
    assert!(html.contains(r#"title="06:00: 59""#));

    // Not again for 48 hours, also when it goes on.
    test.advance(48 * HOUR - 1000);
    seed(&test.app, &views(200, json!({})));
    test.advance(999);
    assert_eq!(hourly(&test).await, []);
    test.advance(1);
    assert_eq!(hourly(&test).await[0].subject, "example.com: 200 views in 24 hours");
}

#[tokio::test]
async fn a_spike_needs_50_views_and_a_site_of_14_days() {
    let test = berlin(|_| {}).await;

    skip_weekly(&test);
    seed(&test.app, &views(60, json!({ "ago": HOUR })));
    seed(&test.app, &[json!({ "ago": 14 * DAY - 1000 })]);
    assert_eq!(hourly(&test).await, []);

    // Days without views count as 0.
    seed(&test.app, &[json!({ "ago": 14 * DAY })]);
    fail(&test, true);
    assert_eq!(hourly(&test).await, []);
    fail(&test, false);
    test.advance(HOUR);
    assert_eq!(hourly(&test).await.len(), 1);

    add_site(&test.app, "small.com", "Small");
    seed(&test.app, &views(49, json!({ "site": "small.com", "ago": HOUR })));
    seed(&test.app, &[json!({ "site": "small.com", "ago": 20 * DAY })]);
    assert_eq!(hourly(&test).await, []);
}

#[tokio::test]
async fn what_changes_during_a_slow_email_counts_for_the_next_one() {
    let test = berlin(|_| {}).await;

    skip_weekly(&test);

    for (site, count) in [("example.com", 70), ("quiet.com", 60)] {
        if site != "example.com" {
            add_site(&test.app, site, site);
        }

        seed(&test.app, &views(count, json!({ "site": site, "ago": HOUR })));
        seed(&test.app, &[json!({ "site": site, "ago": 40 * DAY })]);
    }

    let (app, clock) = (test.app.clone(), test.clock.clone());

    match &test.app.mailer {
        Mailer::Fake { during, .. } => {
            *during.lock().unwrap() = Some(Box::new(move || {
                run(&app, "UPDATE sites SET removed_at = '2026-06-15 06:00:00' WHERE id = 'quiet.com'");
                clock.fetch_add(2 * MINUTE, Ordering::SeqCst);
            }));
        }
        _ => unreachable!("the test mailer is a fake"),
    }

    let subjects: Vec<_> = hourly(&test).await.into_iter().map(|email| email.subject).collect();

    assert_eq!(subjects, ["example.com: 70 views in 24 hours"]);

    // The 48 hours start when the email was sent.
    test.advance(48 * HOUR - 1);
    seed(&test.app, &views(200, json!({ "ago": HOUR })));
    assert_eq!(hourly(&test).await, []);
    test.advance(1);
    assert_eq!(hourly(&test).await.len(), 1);
}

#[tokio::test]
async fn an_email_that_a_crash_stopped_is_sent_an_hour_later() {
    let test = berlin(|_| {}).await;

    run(
        &test.app,
        "INSERT INTO notifications (site, kind, claimed_at) VALUES ('', 'weekly', '2026-06-15T05:59:00.000Z')",
    );
    assert_eq!(hourly(&test).await, []);
    test.advance(HOUR);
    assert_eq!(hourly(&test).await.len(), 1);
}
