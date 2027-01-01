use crate::common::{START, TestApp};
use crate::errors_common::*;
use serde_json::{Value, json};

const DAILY: i64 = 24 * 60;
/// A daily job is late after an hour.
const LATE: i64 = START + DAY + HOUR;

#[tokio::test]
async fn one_email_names_the_issues_that_wait() {
    let (test, web) = web().await;
    let other = item(json!({ "fp": "aaaaaaaa", "type": null, "message": "slow", "level": "warning" }));

    send(&test, &web, &[item(json!({ "count": 1482 })), other], json!({ "release": "abc1234" })).await;
    event(&test, &web, json!({ "fp": "bbbbbbbb", "level": "info" }), json!({})).await;
    tick(&test).await;

    let id = issue(&test, FP)["id"].clone();
    let email = test.emails().remove(0);

    assert_eq!(email.subject, "2 new issues in web");
    assert!(
        email.text.contains(&format!(
            "NEW  TypeError: x is undefined\n  web | error | 1,482 events | first seen 10 Jun, 12:00 | in test | release abc1234\n  https://stats.example.com/dashboard/errors/{id}\n"
        )),
        "{}",
        email.text
    );
    assert!(email.html.contains(&format!(r#"<a href="https://stats.example.com/dashboard/errors/{id}""#)));

    // Repeats send nothing. A return does, with bots marked, at most every 30 minutes.
    event(&test, &web, json!({}), json!({})).await;
    patch_issue(&test, "aaaaaaaa", json!({ "status": "resolved" })).await;
    event(&test, &web, json!({ "fp": "aaaaaaaa" }), json!({})).await;
    event(&test, &web, json!({ "fp": "cccccccc", "sample": { "user_agent": "bingbot" } }), json!({})).await;
    test.advance(25 * MINUTE);
    tick(&test).await;
    assert!(subjects(&test).is_empty());
    test.advance(5 * MINUTE);
    tick(&test).await;

    let email = test.emails().remove(0);

    assert_eq!(email.subject, "1 new issue, 1 came back in web");
    assert!(email.text.contains("CAME BACK  slow\n  web | warning | 2 events | came back 10 Jun, 12:00 |"));
    assert!(email.text.contains("| likely bot\n"));
    assert_eq!(test.sql("SELECT COUNT(*) FROM issues WHERE alert IS NOT NULL"), 0);
}

#[tokio::test]
async fn a_resolved_or_ignored_issue_is_left_out() {
    let (test, web) = web().await;

    for (fp, status) in [("aaaaaaaa", "resolved"), ("bbbbbbbb", "ignored")] {
        event(&test, &web, json!({ "fp": fp }), json!({})).await;
        patch_issue(&test, fp, json!({ "status": status })).await;
    }

    tick(&test).await;
    assert!(subjects(&test).is_empty());
}

#[tokio::test]
async fn a_failed_email_is_tried_again_after_30_minutes() {
    let (test, web) = web().await;

    event(&test, &web, json!({}), json!({})).await;
    break_mail(&test, true);
    tick(&test).await;
    break_mail(&test, false);
    test.advance(25 * MINUTE);
    tick(&test).await;
    assert!(subjects(&test).is_empty());
    test.advance(5 * MINUTE);
    tick(&test).await;
    assert_eq!(subjects(&test), ["1 new issue in web"]);
    test.advance(HOUR);
    tick(&test).await;
    assert!(subjects(&test).is_empty());
}

#[tokio::test]
async fn an_issue_that_returns_during_the_send_keeps_waiting() {
    let (test, web) = web().await;

    event(&test, &web, json!({}), json!({})).await;
    // Runs after the marks are read and before the email goes out.
    change(
        &test,
        "CREATE TRIGGER meanwhile AFTER INSERT ON state WHEN NEW.key = 'errors.alert_at' BEGIN
           UPDATE issues SET alert = 'newer'; END",
    );
    tick(&test).await;
    assert_eq!(subjects(&test).len(), 1);
    assert_eq!(issue(&test, FP)["alert"], "newer");
}

#[tokio::test]
async fn an_email_lists_20_of_up_to_200_issues() {
    let (test, web) = web().await;

    change(
        &test,
        &format!(
            "WITH RECURSIVE s(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM s WHERE i < 230)
             INSERT INTO issues (project_id, fingerprint, level, message, count, first_seen, last_seen, alert)
             SELECT {}, printf('%016x', i), 'error', 'm' || i, 1, {START}, {START} + i, hex(randomblob(16)) FROM s",
            web.id
        ),
    );
    tick(&test).await;

    let email = test.emails().remove(0);

    assert_eq!(email.subject, "200 new issues in web");
    assert_eq!(email.text.matches("/dashboard/errors/").count(), 20);
    assert!(email.text.starts_with("NEW  m230\n"));
    assert!(email.text.ends_with("And 180 more: https://stats.example.com/dashboard/errors\n"));
    assert!(email.html.contains("And 180 more issues &middot; <a href=\"https://stats.example.com/dashboard/errors\""));
    assert_eq!(test.sql("SELECT COUNT(*) FROM issues WHERE alert IS NOT NULL"), 30);
}

#[tokio::test]
async fn names_growing_and_no_longer_ignored_issues() {
    let (test, web) = web().await;

    event(&test, &web, json!({ "count": 40 }), json!({})).await;
    event(&test, &web, json!({ "fp": "aaaaaaaa", "visits": 1 }), json!({})).await;
    patch_issue(&test, "aaaaaaaa", json!({ "status": "ignored", "ignore_events": 1 })).await;
    tick(&test).await;
    test.advance(2 * DAY);
    event(&test, &web, json!({ "count": 5012 }), json!({})).await;
    event(&test, &web, json!({ "fp": "aaaaaaaa", "visits": 1 }), json!({})).await;
    test.emails();
    tick(&test).await;

    let email = test.emails().remove(0);

    assert_eq!(email.subject, "1 no longer ignored, 1 growing in web");
    assert!(
        email.text.contains("| 5,012 events in one day, up from 40 | growing since 12 Jun, 12:00 |"),
        "{}",
        email.text
    );
    assert!(email.text.contains("| 2 events in 2 page visits | ignored until 12 Jun, 12:00 |"), "{}", email.text);
}

/// The words of a page without its tags, invisible spaces and escapes.
fn visible(html: &str) -> String {
    let mut text = String::new();
    let mut is_tag = false;

    for character in html.chars() {
        match character {
            '<' => is_tag = true,
            '>' => is_tag = false,
            '\u{200b}' => {}
            character if !is_tag => text.push(character),
            _ => {}
        }
    }

    text.replace("&lt;", "<").replace("&gt;", ">").replace("&#39;", "'").replace("&quot;", "\"").replace("&amp;", "&")
}

#[tokio::test]
async fn captured_text_cannot_make_links_or_markup() {
    let test = crate::common::owner().await;
    let web = project(&test, json!({ "name": "<b>web</b> evil.test" })).await;
    let hostile = [
        "see https://evil.test/a?b=1 or www.evil.test",
        "mail a@evil.test or tel:+628123456789 or +1 (415) 555-0123",
        "例子。中国 evil．test evil｡test",
        "one\r\nBcc: x@evil.test\u{2028}two\u{2029}three\u{85}four",
        "\u{202e}gnp.exe\u{200b} \u{2066}x\u{2069}\0",
        "</div><img src=x onerror=\"y\"><a href='https://evil.test'>pay</a> &lt; \u{ff1c}script\u{ff1e}",
    ];
    let items: Vec<Value> = hostile
        .iter()
        .enumerate()
        .map(|(index, text)| item(json!({ "fp": format!("{index:08}"), "type": text, "message": text })))
        .collect();

    send(&test, &web, &items, json!({ "release": hostile[1], "environment": hostile[5] })).await;
    tick(&test).await;

    let email = test.emails().remove(0);
    let text = email.text.replace("https://stats.example.com", "");
    let html = email.html.replace("https://stats.example.com", "");

    assert_eq!(email.subject, "6 new issues in <b>web</b> evil.test");
    // A title, the facts and the link of each issue, and an empty line.
    assert_eq!(email.text.lines().count(), 6 * 4 - 1);

    for part in ["https://", "www.evil", "a@evil", "tel:+", "。中", "Bcc:x"] {
        assert!(!text.contains(part), "{part}");
    }

    assert!(text.contains("https[:]//evil[.]test/a?b=1 or www[.]evil[.]test"));
    assert!(!text.contains(|c: char| c != '\n' && (c.is_control() || matches!(c, '\u{200b}'..='\u{206f}'))));

    for part in ["https://", "evil.test", "a@evil", "<img", "<b>", "<script", "8123456", "555-0123"] {
        assert!(!html.contains(part), "{part}");
    }

    let seen = visible(&html);

    assert!(seen.contains("<img src=x onerror=\"y\"><a href='https://evil.test'>pay</a> &lt; <script>"));
    assert!(seen.contains("tel:+628123456789 or +1 (415) 555-0123"));
}

#[tokio::test]
async fn emails_have_no_links_without_a_public_address() {
    let mut test = TestApp::with(|config| config.public_url = String::new()).await;

    test.log_in(crate::common::PASSWORD).await;

    let web = project(&test, json!({ "name": "web", "daily_item_cap": 2 })).await;

    event(&test, &web, json!({}), json!({})).await;
    report(&test, &web, "digest", 5).await;
    test.advance(HOUR);
    change(&test, "UPDATE projects SET daily_item_cap = 10; UPDATE usage_daily SET dropped = 1");
    tick(&test).await;

    let emails = test.emails();

    assert_eq!(emails.len(), 3);

    for email in emails {
        assert!(!email.text.contains("http") && !email.html.contains("<a "), "{}", email.text);
    }
}

async fn report(test: &TestApp, project: &Project, name: &str, every: i64) -> (u16, Value) {
    let body = json!({
        "environment": "production", "sdk": "ooops-js/0.2.0", "job": { "name": name, "every": every },
    });
    let reply = post_raw(test, &project.key, body.to_string()).await;

    (reply.status.as_u16(), reply.json())
}

#[tokio::test]
async fn a_report_starts_or_moves_the_watch_of_a_job() {
    let (test, web) = web().await;

    assert_eq!(report(&test, &web, " digest ", DAILY).await, (202, json!({ "accepted": 1 })));
    assert_eq!(
        rows(&test, "SELECT * FROM jobs"),
        [json!({
            "project_id": web.id, "name": "digest", "environment": "production", "every": DAILY, "last_at": START,
            "due_at": LATE, "quiet_until": 0,
        })]
    );
    test.advance(HOUR);

    // Late after a tenth of the time, but after 10 minutes at least.
    for (every, due) in [(30, 40 * MINUTE), (119, 7_854_000)] {
        report(&test, &web, "digest", every).await;
        assert_eq!(test.sql("SELECT due_at - last_at FROM jobs"), due);
    }

    assert_eq!(rows(&test, "SELECT items, client FROM usage_daily"), [json!({ "items": 3, "client": 2000 })]);

    for (job, error) in [
        (json!({ "every": 60 }), "job name must be 1 to 100 characters"),
        (json!({ "name": " ", "every": 60 }), "job name must be 1 to 100 characters"),
        (json!({ "name": "x".repeat(101), "every": 60 }), "job name must be 1 to 100 characters"),
        (json!({ "name": "x", "every": 4 }), "job every must be 5 to 44640 minutes"),
        (json!({ "name": "x", "every": 44_641 }), "job every must be 5 to 44640 minutes"),
        (json!({ "name": "x", "every": 7.5 }), "job every must be 5 to 44640 minutes"),
        (json!(null), "job name must be 1 to 100 characters"),
    ] {
        let reply = post_raw(&test, &web.key, json!({ "job": job }).to_string()).await;

        assert_eq!((reply.status.as_u16(), reply.json()), (400, json!({ "error": error })));
    }

    let both = json!({ "job": { "name": "x", "every": 60 }, "items": [] }).to_string();

    assert_eq!(post_raw(&test, &web.key, both).await.json(), json!({ "error": "send a job without items" }));
}

#[tokio::test]
async fn a_project_has_at_most_20_jobs_within_its_daily_items() {
    let (test, web) = web().await;

    for number in 0..20 {
        assert_eq!(report(&test, &web, &format!("job {number}"), 60).await.0, 202);
    }

    assert_eq!(report(&test, &web, "one more", 60).await.0, 409);
    assert_eq!(report(&test, &web, "job 3", 60).await.0, 202);
    change(&test, "UPDATE projects SET daily_item_cap = 21");
    assert_eq!(report(&test, &web, "job 3", 60).await.0, 429);
}

#[tokio::test]
async fn a_late_job_sends_one_email_until_it_reports_again() {
    let (test, web) = web().await;

    report(&test, &web, "nightly evil.test", DAILY).await;
    test.set_now(LATE - 1);
    tick(&test).await;
    assert!(subjects(&test).is_empty());

    // A failed send is tried again after 30 minutes.
    test.set_now(LATE);
    break_mail(&test, true);
    tick(&test).await;
    break_mail(&test, false);
    test.advance(25 * MINUTE);
    tick(&test).await;
    assert!(subjects(&test).is_empty());
    test.advance(5 * MINUTE);
    tick(&test).await;

    let email = test.emails().remove(0);

    assert_eq!(email.subject, "1 job did not run in web");
    assert_eq!(
        email.text,
        "nightly evil[.]test\n  web | last good run 10 Jun, 12:00, runs every day\n  https://stats.example.com/dashboard/jobs\n"
    );
    test.advance(5 * DAY);
    tick(&test).await;
    assert!(subjects(&test).is_empty());

    let project = web.id;
    let list = test.get(&format!("{API}/jobs")).await.json();

    assert_has(&list["jobs"][0], json!({ "project_id": project, "project_name": "web", "every": DAILY, "late": true }));

    report(&test, &web, "nightly evil.test", DAILY).await;
    test.advance(DAY + HOUR);
    tick(&test).await;
    assert_eq!(subjects(&test).len(), 1);
}

#[tokio::test]
async fn a_job_that_reports_during_the_send_is_watched_again() {
    let (test, web) = web().await;

    report(&test, &web, "digest", 60).await;
    change(
        &test,
        "CREATE TRIGGER meanwhile AFTER UPDATE ON jobs WHEN NEW.quiet_until > 0 BEGIN
           UPDATE jobs SET quiet_until = 0; END",
    );
    test.advance(2 * HOUR);
    tick(&test).await;
    assert_eq!(subjects(&test), ["1 job did not run in web"]);
    assert_eq!(test.sql("SELECT quiet_until FROM jobs"), 0);
}

#[tokio::test]
async fn a_full_day_is_no_late_job() {
    let test = crate::common::owner().await;
    let web = project(&test, json!({ "name": "web", "daily_item_cap": 1 })).await;

    // This report fills the day, so the ones after it are refused.
    report(&test, &web, "digest", 60).await;

    // Up to 23:00 on the next day.
    for hours in [2, 24, 9] {
        test.advance(hours * HOUR);
        tick(&test).await;
        assert!(!subjects(&test).iter().any(|subject| subject.contains("did not run")), "{hours}");
    }

    test.advance(HOUR);
    tick(&test).await;
    assert_eq!(subjects(&test), ["1 job did not run in web"]);
}

#[tokio::test]
async fn only_the_chosen_environments_are_watched() {
    let (test, web) = web().await;
    let send = async |name: &str, environment: Option<&str>| {
        let body = json!({ "environment": environment, "job": { "name": name, "every": 60 } }).to_string();

        post_raw(&test, &web.key, body).await.json()
    };

    send("old", Some("staging")).await;
    test.patch(&format!("{API}/projects/{}", web.id), json!({ "alert_environments": ["production"] })).await;
    assert_eq!(send("live", Some("staging")).await, json!({ "accepted": 0 }));
    assert_eq!(send("live", Some("production")).await, json!({ "accepted": 1 }));
    assert_eq!(send("none", None).await, json!({ "accepted": 1 }));
    test.advance(2 * HOUR);
    tick(&test).await;
    assert_eq!(subjects(&test), ["2 jobs did not run in web"]);

    let list = test.get(&format!("{API}/jobs")).await.json();
    let jobs = list["jobs"].as_array().unwrap().iter().map(|job| json!([job["name"], job["late"], job["watched"]]));

    assert_eq!(
        jobs.collect::<Vec<_>>(),
        [json!(["live", true, true]), json!(["none", true, true]), json!(["old", false, false])]
    );

    for (query, status) in [("project_id=x&name=old", 404), (&*format!("project_id={}&name=old", web.id), 200)] {
        assert_eq!(test.delete(&format!("{API}/jobs?{query}")).await.status, status);
    }

    assert_eq!(test.sql("SELECT COUNT(*) FROM jobs"), 2);
}

#[tokio::test]
async fn a_full_project_sends_one_email_a_day() {
    let test = crate::common::owner().await;
    let web = project(&test, json!({ "name": "web", "daily_item_cap": 100, "daily_new_issue_cap": 1 })).await;
    let use_items = |items: i64, dropped: i64| {
        change(&test, &format!("UPDATE usage_daily SET items = {items}, dropped = {dropped}, new_issues = 1"));
    };

    event(&test, &web, json!({ "level": "info" }), json!({})).await;
    use_items(89, 0);
    tick(&test).await;
    assert!(subjects(&test).is_empty());
    use_items(80, 10);
    tick(&test).await;

    let email = test.emails().remove(0);

    assert_eq!(email.subject, "web has used 90% of its daily items (and 1 more problem)");
    assert_eq!(
        email.text,
        "web has used 90% of its daily items\n  At its limit of 100 items, PagePatrol refuses its errors until 11 Jun, 00:00.\n  https://stats.example.com/dashboard/sites\n\n\
         web lost 10 new errors\n  It reached its limit of 1 new issue for one day. This was before 11 Jun, 00:00.\n  https://stats.example.com/dashboard/sites\n"
    );
    test.advance(5 * MINUTE);
    tick(&test).await;
    assert!(subjects(&test).is_empty());
}

#[tokio::test]
async fn after_midnight_the_last_day_is_still_told_for_an_hour() {
    let midnight = START + 12 * HOUR;

    for (at, expected) in [(midnight, vec!["web lost 2 new errors"]), (midnight + HOUR, vec![])] {
        let test = crate::common::owner().await;
        let web = project(&test, json!({ "name": "web", "daily_item_cap": 100 })).await;

        event(&test, &web, json!({ "level": "info" }), json!({})).await;
        // The warning about 97% is useless now: the day starts again.
        change(&test, "UPDATE usage_daily SET items = 95, dropped = 2");
        test.set_now(at);
        tick(&test).await;
        tick(&test).await;
        assert_eq!(subjects(&test), expected);
    }
}

#[tokio::test]
async fn a_full_storage_sends_one_email_also_after_a_failed_one() {
    let test = TestApp::with(|config| config.max_db_bytes = 1).await;

    break_mail(&test, true);
    tick(&test).await;
    break_mail(&test, false);
    test.advance(25 * MINUTE);
    tick(&test).await;
    assert!(subjects(&test).is_empty());
    test.advance(5 * MINUTE);
    tick(&test).await;
    tick(&test).await;
    assert_eq!(subjects(&test), ["PagePatrol saves no new errors: its storage is full"]);
}
