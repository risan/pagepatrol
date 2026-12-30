//! The checks of websites, against small servers on this machine.

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use pagepatrol::mail::Mailer;
use pagepatrol::uptime;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use crate::common::{START, TestApp, owner};

const MINUTE: i64 = 60_000;

/// Gives the same answer to everyone, and keeps the requests.
struct Server {
    host: String,
    answer: Arc<Mutex<String>>,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Server {
    async fn start(answer: &str) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let answer = Arc::new(Mutex::new(answer.to_string()));
        let requests: Arc<Mutex<Vec<String>>> = Default::default();
        let server = Server { host, answer: answer.clone(), requests: requests.clone() };

        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut request = vec![0; 2048];
                let length = stream.read(&mut request).await.unwrap_or(0);

                if length > 0 {
                    requests.lock().unwrap().push(String::from_utf8_lossy(&request[..length]).into_owned());
                }

                let answer = answer.lock().unwrap().clone();
                let _ = stream.write_all(answer.as_bytes()).await;
            }
        });

        server
    }

    fn answers(&self, status: &str) {
        *self.answer.lock().unwrap() = format!("HTTP/1.1 {status}\r\n\r\n");
    }

    fn requests(&self) -> Vec<String> {
        std::mem::take(&mut self.requests.lock().unwrap())
    }
}

/// An app with the website example.com, which is really `server`.
async fn watching(server: &Server) -> TestApp {
    // The server answers, so there is internet, whatever its status is.
    let host = server.host.clone();
    let mut test = TestApp::with(|config| config.online_addresses = vec![format!("http://{host}/online")]).await;

    test.log_in(crate::common::PASSWORD).await;
    test.post("/dashboard/api/sites", json!({ "domain": "example.com" })).await;
    set(&test, json!({ "uptime": true, "uptime_address": format!("http://{}/health?full=1", server.host) })).await;

    test
}

async fn set(test: &TestApp, change: Value) {
    let mut body = json!({ "id": "example.com" });

    body.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());

    let reply = test.patch("/dashboard/api/sites", body).await;

    assert_eq!(reply.status, 200, "{}", reply.text());
}

async fn rounds(test: &TestApp, count: usize) {
    for _ in 0..count {
        test.advance(MINUTE);

        if let Some(begin) = uptime::check_sites(&test.app).await.unwrap() {
            uptime::send_emails(&test.app, begin).await.unwrap();
        }
    }
}

async fn overview(test: &TestApp) -> Value {
    test.get("/dashboard/api/uptime").await.json()
}

fn subjects(test: &TestApp) -> Vec<String> {
    test.emails().into_iter().map(|email| email.subject).collect()
}

#[tokio::test]
async fn a_website_is_down_after_three_failed_checks_and_up_after_one_good_one() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = watching(&server).await;

    rounds(&test, 5).await;
    assert_eq!(overview(&test).await["sites"][0]["status"], "up");

    let request = server.requests().pop().unwrap();

    assert!(request.starts_with("GET /health?full=1 HTTP/1.1\r\n"), "{request}");
    assert!(request.contains(&format!("\r\nHost: {}\r\n", server.host)), "{request}");

    server.answers("503 Service Unavailable");
    rounds(&test, 2).await;
    assert_eq!(overview(&test).await["sites"][0]["status"], "up");
    assert!(test.emails().is_empty());

    rounds(&test, 1).await;

    let seen = overview(&test).await;
    let site = &seen["sites"][0];

    assert_eq!((&site["status"], &site["reason"]), (&json!("down"), &json!("Answered with error 503")));
    assert_eq!(site["down_since"], START + 6 * MINUTE);
    assert_eq!((&site["days"][0]["up"], &site["days"][0]["down"]), (&json!(5), &json!(3)));
    assert_eq!(site["uptime_7d"], 5.0 / 8.0);

    let emails = test.emails();

    assert_eq!(emails.len(), 1);
    assert_eq!(emails[0].subject, "example.com is down");
    assert!(emails[0].text.contains("Down since 10 Jun, 12:06 | Answered with error 503"), "{}", emails[0].text);
    assert!(emails[0].text.contains("https://stats.example.com/dashboard/uptime"), "{}", emails[0].text);

    // Only one email while it stays down.
    rounds(&test, 10).await;
    assert!(test.emails().is_empty());

    server.answers("204 No Content");
    rounds(&test, 1).await;

    let emails = test.emails();

    assert_eq!(emails.len(), 1);
    assert_eq!(emails[0].subject, "example.com is up again");
    assert!(
        emails[0].text.contains("Was down for 13 minutes, from 10 Jun, 12:06 to 10 Jun, 12:19"),
        "{}",
        emails[0].text
    );

    let seen = overview(&test).await;

    assert_eq!(seen["sites"][0]["status"], "up");
    assert_eq!(seen["outages"][0]["ended_at"], START + 19 * MINUTE);
    assert_eq!(seen["sites"][0]["days"][0]["down"], 13);
}

#[tokio::test]
async fn a_short_failure_counts_for_nothing() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = watching(&server).await;

    for _ in 0..3 {
        server.answers("200 OK");
        rounds(&test, 1).await;
        server.answers("500 Oops");
        rounds(&test, 2).await;
    }

    let seen = overview(&test).await;

    assert_eq!(seen["outages"], json!([]));
    assert_eq!(seen["sites"][0]["uptime_90d"], 1.0);
    assert!(test.emails().is_empty());
}

#[tokio::test]
async fn failures_with_a_long_pause_between_them_are_not_in_a_row() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = watching(&server).await;

    rounds(&test, 1).await;
    server.answers("500 Oops");
    rounds(&test, 2).await;
    // Such as a restart that took long.
    test.advance(20 * MINUTE);
    rounds(&test, 2).await;
    assert_eq!(overview(&test).await["outages"], json!([]));
    rounds(&test, 1).await;
    assert_eq!(overview(&test).await["outages"][0]["started_at"], START + 24 * MINUTE);
}

#[tokio::test]
async fn a_website_that_never_answered_is_not_down() {
    let server = Server::start("HTTP/1.1 404 Not Found\r\n\r\n").await;
    let test = watching(&server).await;

    rounds(&test, 5).await;

    let seen = overview(&test).await;

    assert_eq!(seen["sites"][0]["status"], "waiting");
    assert_eq!(seen["sites"][0]["reason"], "Answered with error 404");
    assert_eq!(seen["sites"][0]["uptime_7d"], Value::Null);
    assert!(test.emails().is_empty());

    // Another address starts over too: it could be a typing error.
    server.answers("200 OK");
    rounds(&test, 1).await;
    server.answers("404 Not Found");
    set(&test, json!({ "uptime_address": format!("http://{}/helth", server.host) })).await;
    rounds(&test, 5).await;
    assert_eq!(overview(&test).await["sites"][0]["status"], "waiting");
    assert!(test.emails().is_empty());
}

#[tokio::test]
async fn without_internet_here_nothing_is_recorded() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let mut test = TestApp::new().await;

    test.log_in(crate::common::PASSWORD).await;
    test.post("/dashboard/api/sites", json!({ "domain": "example.com" })).await;
    set(&test, json!({ "uptime": true, "uptime_address": format!("http://{}", server.host) })).await;
    rounds(&test, 1).await;
    // No host in `online_addresses` answers.
    server.answers("500 Oops");
    rounds(&test, 5).await;

    assert_eq!(uptime::check_sites(&test.app).await.unwrap(), None);

    let seen = overview(&test).await;

    assert_eq!(seen["sites"][0]["status"], "up");
    assert_eq!(seen["sites"][0]["checked_at"], START + MINUTE);
    assert!(test.emails().is_empty());
}

#[tokio::test]
async fn redirects_are_followed_only_on_the_same_website() {
    let target = Server::start("HTTP/1.1 500 Oops\r\n\r\n").await;
    let server = Server::start("").await;
    let test = watching(&server).await;
    let port = target.host.rsplit(':').next().unwrap().to_string();

    // Another host answered for this website, so what is there does not matter.
    server.answers(&format!("302 Found\r\nLocation: http://localhost:{port}/"));
    rounds(&test, 1).await;
    assert_eq!(overview(&test).await["sites"][0]["status"], "up");
    assert!(target.requests().is_empty());

    server.answers(&format!("302 Found\r\nServer: x\r\nlocation: http://{}/home", target.host));
    rounds(&test, 1).await;
    assert_eq!(overview(&test).await["sites"][0]["reason"], "Answered with error 500");
    assert!(target.requests()[0].starts_with("GET /home "));

    server.requests();
    server.answers("301 Moved\r\nLocation: /health?full=1");
    rounds(&test, 1).await;
    assert_eq!(overview(&test).await["sites"][0]["reason"], "Too many redirects");

    let checks = server.requests().into_iter().filter(|request| request.starts_with("GET /health")).count();

    assert_eq!(checks, 6);
}

#[tokio::test]
async fn a_website_that_is_switched_off_or_removed_is_left_alone() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = watching(&server).await;

    rounds(&test, 1).await;
    server.answers("500 Oops");
    rounds(&test, 3).await;
    assert_eq!(subjects(&test), ["example.com is down"]);

    set(&test, json!({ "uptime": false })).await;
    server.requests();
    server.answers("200 OK");
    rounds(&test, 3).await;

    let seen = overview(&test).await;

    assert!(server.requests().is_empty());
    assert_eq!(seen["sites"][0]["status"], "off");
    assert_eq!(seen["outages"][0]["ended_at"], START + 4 * MINUTE);
    assert!(test.emails().is_empty());

    set(&test, json!({ "uptime": true })).await;
    rounds(&test, 1).await;
    assert_eq!(overview(&test).await["sites"][0]["status"], "up");

    let body = json!({ "id": "example.com", "domain": "example.com" });

    assert_eq!(test.call("DELETE", "/dashboard/api/sites", Some(body)).await.status, 200);
    server.requests();
    rounds(&test, 1).await;
    assert!(server.requests().is_empty());
    assert_eq!(overview(&test).await["outages"], json!([]));
}

#[tokio::test]
async fn a_failed_email_is_sent_later() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = watching(&server).await;
    let Mailer::Fake { fail, .. } = &test.app.mailer else { unreachable!() };

    rounds(&test, 1).await;
    server.answers("500 Oops");
    fail.store(true, Ordering::SeqCst);
    rounds(&test, 3).await;
    fail.store(false, Ordering::SeqCst);
    rounds(&test, 4).await;
    assert!(test.emails().is_empty());
    rounds(&test, 1).await;
    assert_eq!(subjects(&test), ["example.com is down"]);

    // The first email never left, and it is over already: one email says it all.
    server.answers("200 OK");
    rounds(&test, 1).await;
    assert_eq!(subjects(&test), ["example.com is up again"]);
    test.advance(60 * MINUTE);
    rounds(&test, 1).await;
    server.answers("500 Oops");
    fail.store(true, Ordering::SeqCst);
    rounds(&test, 3).await;
    server.answers("200 OK");
    rounds(&test, 1).await;
    fail.store(false, Ordering::SeqCst);
    rounds(&test, 10).await;
    assert_eq!(subjects(&test), ["example.com is up again"]);
}

#[tokio::test]
async fn a_website_that_goes_down_again_and_again_sends_few_emails() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = watching(&server).await;

    // An hour, with 15 outages.
    for _ in 0..15 {
        server.answers("200 OK");
        rounds(&test, 1).await;
        server.answers("500 Oops");
        rounds(&test, 3).await;
    }

    assert_eq!(overview(&test).await["outages"].as_array().unwrap().len(), 15);

    let sent = subjects(&test);

    assert_eq!(
        sent,
        ["example.com is down", "example.com is up again", "example.com is down", "example.com is up again"]
    );

    // The short ones that no email named yet come together, once the website is up.
    server.answers("200 OK");
    rounds(&test, 10).await;

    let emails = test.emails();

    assert_eq!(emails.len(), 1);
    assert_eq!(emails[0].subject, "example.com is up again");
    assert!(emails[0].text.matches("Was down for 3 minutes").count() > 1, "{}", emails[0].text);
}

#[tokio::test]
async fn an_email_that_it_is_up_again_does_not_delay_the_next_one_that_it_is_down() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = watching(&server).await;
    let outage = async || {
        server.answers("500 Oops");
        rounds(&test, 3).await;
        server.answers("200 OK");
        rounds(&test, 1).await;
    };

    rounds(&test, 1).await;
    outage().await;
    assert_eq!(subjects(&test), ["example.com is down", "example.com is up again"]);
    // Minute 9. This one is too soon, so it gets one email in minute 34, when it is over.
    outage().await;
    rounds(&test, 24).await;
    assert!(test.emails().is_empty());
    rounds(&test, 1).await;
    assert_eq!(subjects(&test), ["example.com is up again"]);

    server.answers("500 Oops");
    rounds(&test, 3).await;
    assert_eq!(subjects(&test), ["example.com is down"]);
}

#[tokio::test]
async fn a_website_that_is_removed_while_an_email_is_sent_gets_no_other_email() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = watching(&server).await;
    let Mailer::Fake { during, .. } = &test.app.mailer else { unreachable!() };

    rounds(&test, 1).await;
    server.answers("500 Oops");
    test.advance(MINUTE);
    uptime::check_sites(&test.app).await.unwrap();
    rounds(&test, 1).await;

    let app = test.app.clone();

    *during.lock().unwrap() = Some(Box::new(move || {
        app.db.write(|tx| uptime::start_over(tx, "example.com", app.now())).unwrap();
    }));
    rounds(&test, 1).await;
    *during.lock().unwrap() = None;
    assert_eq!(subjects(&test), ["example.com is down"]);
    server.answers("200 OK");
    rounds(&test, 10).await;
    assert!(test.emails().is_empty());

    // As an older version removes it, without the end of the outage.
    server.answers("500 Oops");
    test.advance(MINUTE);
    uptime::check_sites(&test.app).await.unwrap();
    test.advance(MINUTE);
    uptime::check_sites(&test.app).await.unwrap();
    test.advance(MINUTE);
    uptime::check_sites(&test.app).await.unwrap();
    assert_eq!(test.sql("SELECT COUNT(*) FROM outages WHERE ended_at IS NULL"), 1);
    test.app.db.write(|tx| tx.execute("UPDATE sites SET removed_at = '2026-01-01 00:00:00'", [])).unwrap();
    rounds(&test, 1).await;
    assert!(test.emails().is_empty());

    test.post("/dashboard/api/sites", json!({ "domain": "example.com" })).await;
    assert_eq!(overview(&test).await["sites"][0]["status"], "waiting");
    assert_eq!(test.sql("SELECT COUNT(*) FROM outages WHERE ended_at IS NULL"), 0);
}

#[tokio::test]
async fn the_checks_and_the_emails_run_until_the_server_stops() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = watching(&server).await;
    let shutdown = tokio_util::sync::CancellationToken::new();

    rounds(&test, 1).await;
    server.answers("500 Oops");
    // The clock of the test stands still, just before the next round.
    test.advance(MINUTE / 2 - 10);

    let watch = tokio::spawn(uptime::watch(test.app.clone(), shutdown.clone()));
    let mut sent = Vec::new();

    for _ in 0..200 {
        sent.extend(subjects(&test));

        if !sent.is_empty() {
            break;
        }

        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }

    shutdown.cancel();
    tokio::time::timeout(std::time::Duration::from_secs(5), watch).await.expect("it did not stop").unwrap();
    assert_eq!(sent, ["example.com is down"]);
}

#[tokio::test]
async fn an_address_must_be_one_that_can_be_checked() {
    let test = owner().await;

    test.post("/dashboard/api/sites", json!({ "domain": "example.com" })).await;

    for bad in ["health", "ftp://example.com/", "https://", "https://me:secret@example.com/", "javascript:alert(1)"] {
        let reply = test.patch("/dashboard/api/sites", json!({ "id": "example.com", "uptime_address": bad })).await;

        assert_eq!(reply.status, 400, "{bad}");
    }

    for (good, address) in [
        ("/health", "https://example.com/health"),
        (" https://api.example.com:8443/up ", "https://api.example.com:8443/up"),
        ("", "https://example.com/"),
    ] {
        set(&test, json!({ "uptime_address": good })).await;
        assert_eq!(overview(&test).await["sites"][0]["address"], address);
    }
}

#[tokio::test]
async fn only_a_website_that_the_owner_chose_is_checked() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = owner().await;

    test.post("/dashboard/api/sites", json!({ "domain": "example.com" })).await;
    set(&test, json!({ "uptime_address": format!("http://{}", server.host) })).await;
    rounds(&test, 3).await;
    assert_eq!(overview(&test).await["sites"][0]["status"], "off");
    assert!(server.requests().is_empty());

    set(&test, json!({ "uptime": true })).await;
    rounds(&test, 1).await;
    assert_eq!(overview(&test).await["sites"][0]["status"], "up");
}

#[tokio::test]
async fn the_numbers_go_back_a_year() {
    let test = owner().await;
    let today = START / (24 * 60 * MINUTE);

    test.post("/dashboard/api/sites", json!({ "domain": "example.com" })).await;
    test.app
        .db
        .write(|tx| {
            for (ago, up, down) in [(0, 10, 0), (6, 10, 0), (7, 0, 20), (89, 10, 0), (90, 30, 0), (364, 0, 40)] {
                tx.execute(
                    "INSERT INTO uptime_daily (site, day, up, down, up_ms) VALUES ('example.com', ?, ?, ?, 0)",
                    [today - ago, up, down],
                )?;
            }

            Ok(())
        })
        .unwrap();

    let site = &overview(&test).await["sites"][0];
    let list = |name: &str, field: &str| -> Vec<i64> {
        site[name].as_array().unwrap().iter().map(|day| day[field].as_i64().unwrap()).collect()
    };

    assert_eq!((&site["uptime_7d"], &site["uptime_30d"]), (&json!(1.0), &json!(0.5)));
    assert_eq!((&site["uptime_90d"], &site["uptime_12mo"]), (&json!(0.6), &json!(0.5)));
    assert_eq!(list("days", "day"), [today - 89, today - 7, today - 6, today]);
    // Weeks of seven days that end today. The oldest day is just before the first of 52.
    assert_eq!(list("weeks", "day"), [today - 90, today - 13, today - 6]);
    assert_eq!((list("weeks", "up"), list("weeks", "down")), (vec![40, 0, 20], vec![0, 20, 0]));
}

#[tokio::test]
async fn old_numbers_are_deleted() {
    let test = owner().await;
    let today = START / (24 * 60 * MINUTE);

    test.app
        .db
        .write(|tx| {
            tx.execute_batch(&format!(
                "INSERT INTO uptime_daily (site, day, up) VALUES ('a', {today}, 1), ('a', {} , 1), ('a', {}, 1);
                 INSERT INTO outages (site, started_at, ended_at, reason) VALUES ('a', 1, 2, ''), ('a', 1, NULL, ''),
                   ('a', 1, {START}, '');",
                today - 364,
                today - 365
            ))
        })
        .unwrap();
    assert!(uptime::daily(&test.app));
    assert_eq!(test.sql("SELECT COUNT(*) FROM uptime_daily"), 2);
    assert_eq!(test.sql("SELECT COUNT(*) FROM outages"), 2);
    // No email comes any more about what is over for more than a day.
    test.advance(25 * 60 * MINUTE);
    assert!(uptime::daily(&test.app));
    assert_eq!(test.sql("SELECT COUNT(*) FROM outages WHERE told < 2"), 1);
}

#[tokio::test]
async fn failures_count_on_their_own_day() {
    for (before_midnight, yesterday, today) in [(1, 1, 2), (2, 2, 1)] {
        let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
        let test = watching(&server).await;
        let day = 24 * 60 * MINUTE;
        let to_midnight = day - test.app.now().rem_euclid(day);

        test.advance(to_midnight - (before_midnight + 2) * MINUTE);
        rounds(&test, 1).await;
        server.answers("500 Oops");
        rounds(&test, 3).await;

        let seen = overview(&test).await;
        let days = seen["sites"][0]["days"].as_array().unwrap();

        assert_eq!((&days[0]["down"], &days[1]["down"]), (&json!(yesterday), &json!(today)));
    }
}

#[tokio::test]
async fn an_email_never_tells_an_old_result() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = watching(&server).await;
    let Mailer::Fake { fail, .. } = &test.app.mailer else { unreachable!() };

    for (status, news) in [("500 Oops", "example.com is down"), ("200 OK", "example.com is up again")] {
        rounds(&test, 1).await;
        server.answers(status);
        fail.store(true, Ordering::SeqCst);
        rounds(&test, 3).await;
        fail.store(false, Ordering::SeqCst);
        // A round that leaves this website out, even right after the last one.
        test.advance(5 * MINUTE);
        assert!(uptime::check_sites(&test.app).await.unwrap().is_some());
        test.advance(1000);
        uptime::send_emails(&test.app, test.app.now()).await.unwrap();

        assert!(test.emails().is_empty(), "{news}");
        rounds(&test, 1).await;
        assert_eq!(subjects(&test), [news]);
    }
}

#[tokio::test]
async fn the_pause_between_two_emails_begins_when_the_first_one_is_sent() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = watching(&server).await;
    let Mailer::Fake { fail, during, .. } = &test.app.mailer else { unreachable!() };
    let down_again = async || {
        server.answers("200 OK");
        rounds(&test, 1).await;
        server.answers("500 Oops");
        rounds(&test, 3).await;
    };

    // The mail server is back after two days.
    fail.store(true, Ordering::SeqCst);
    down_again().await;
    test.advance(2 * 24 * 60 * MINUTE);
    fail.store(false, Ordering::SeqCst);
    rounds(&test, 1).await;
    assert_eq!(subjects(&test), ["example.com is down"]);
    down_again().await;
    assert_eq!(subjects(&test), ["example.com is up again"]);

    // The owner changes the address while the next one is sent.
    let app = test.app.clone();

    *during.lock().unwrap() = Some(Box::new(move || {
        app.db.write(|tx| uptime::start_over(tx, "example.com", app.now())).unwrap();
    }));
    rounds(&test, 30).await;
    *during.lock().unwrap() = None;
    assert_eq!(subjects(&test), ["example.com is down"]);
    down_again().await;
    assert!(test.emails().is_empty());
}

#[tokio::test]
async fn an_email_that_it_is_up_again_also_tells_about_the_outages_before() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = watching(&server).await;
    let outage = async || {
        server.answers("500 Oops");
        rounds(&test, 3).await;
        server.answers("200 OK");
        rounds(&test, 1).await;
    };

    rounds(&test, 1).await;
    outage().await;
    // Too soon after the first email.
    outage().await;
    assert_eq!(subjects(&test), ["example.com is down", "example.com is up again"]);
    rounds(&test, 22).await;
    outage().await;

    let emails = test.emails();

    assert_eq!(emails.len(), 2);
    assert_eq!(emails[1].subject, "example.com is up again");
    assert_eq!(emails[1].text.matches("Was down for 3 minutes").count(), 2, "{}", emails[1].text);
    rounds(&test, 60).await;
    assert!(test.emails().is_empty());
}

#[tokio::test]
async fn a_failed_email_that_it_is_up_again_does_not_shorten_the_pause() {
    let server = Server::start("HTTP/1.1 200 OK\r\n\r\n").await;
    let test = watching(&server).await;
    let Mailer::Fake { fail, .. } = &test.app.mailer else { unreachable!() };

    rounds(&test, 1).await;
    server.answers("500 Oops");
    rounds(&test, 3).await;
    assert_eq!(subjects(&test), ["example.com is down"]);
    server.answers("200 OK");
    fail.store(true, Ordering::SeqCst);
    rounds(&test, 1).await;
    fail.store(false, Ordering::SeqCst);

    // Down again until 29 minutes after the first email.
    server.answers("500 Oops");
    rounds(&test, 28).await;
    assert!(test.emails().is_empty());
    rounds(&test, 1).await;
    assert_eq!(subjects(&test), ["example.com is down"]);
}
