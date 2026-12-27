//! The scheduled work as a whole: what is due is done once, also after a late step, a failure or a restart.

mod common;

use common::{START, TestApp};
use pagepatrol::server::run_due;

const HOUR: i64 = 3_600_000;

fn backups(test: &TestApp) -> Vec<String> {
    let Ok(folder) = std::fs::read_dir(test.app.config.data_dir.join("backups")) else {
        return Vec::new();
    };
    let mut names: Vec<_> = folder.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();

    names.sort();

    names
}

#[tokio::test]
async fn daily_work_is_done_once_a_day_and_never_skipped() {
    let test = TestApp::new().await;
    let mut last_hour = 0;

    // Started at noon, after the time of the daily work.
    run_due(&test.app, &mut last_hour).await;
    assert_eq!(backups(&test), ["pagepatrol-2026-06-10.db"]);

    // Not again on that day, also after a restart.
    std::fs::remove_file(test.app.config.data_dir.join("backups/pagepatrol-2026-06-10.db")).unwrap();
    test.advance(HOUR);
    run_due(&test.app, &mut last_hour).await;
    run_due(&test.app, &mut 0).await;
    test.set_now(START + 15 * HOUR - 1);
    run_due(&test.app, &mut last_hour).await;
    assert!(backups(&test).is_empty());

    // Seven minutes late.
    test.advance(7 * 60_000);
    run_due(&test.app, &mut last_hour).await;
    assert_eq!(backups(&test), ["pagepatrol-2026-06-11.db"]);
}

#[tokio::test]
async fn a_failed_backup_is_tried_again_an_hour_later() {
    let test = TestApp::new().await;
    let folder = test.app.config.data_dir.join("backups");
    let mut last_hour = 0;

    std::fs::write(&folder, "in the way").unwrap();
    run_due(&test.app, &mut last_hour).await;
    std::fs::remove_file(&folder).unwrap();
    test.advance(5 * 60_000);
    run_due(&test.app, &mut last_hour).await;
    assert!(backups(&test).is_empty());
    test.advance(HOUR);
    run_due(&test.app, &mut last_hour).await;
    assert_eq!(backups(&test).len(), 1);
}
