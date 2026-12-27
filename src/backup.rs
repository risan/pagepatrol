//! A daily copy of the database in `<data dir>/backups`, one file for each of the last days. They help against a
//! damaged or wrongly changed database. Against a broken disk, copy them to another machine: see docs/setup.md.

use std::path::{Path, PathBuf};

use crate::app::Shared;
use crate::db;

/// The disk is small, and each copy is as large as the database.
const KEEP: usize = 2;

/// Whether today's copy is there.
pub async fn daily(app: &Shared) -> bool {
    let database = app.db.path().to_path_buf();
    let folder = app.config.data_dir.join("backups");
    let day = jiff::Timestamp::from_millisecond(app.now()).unwrap_or_default().to_string()[..10].to_string();
    let result = tokio::task::spawn_blocking(move || run(&database, &folder, &day)).await;

    match result {
        Ok(Ok(())) => return true,
        Ok(Err(error)) => eprintln!("{error}"),
        Err(error) => eprintln!("backup: {error}"),
    }

    false
}

/// What follows the day in the name of a daily copy: `.db`, or `.db.0123.part` when it is not whole. None for any other
/// file.
fn after_day(name: &str) -> Option<&str> {
    let (day, rest) = name.strip_prefix("pagepatrol-")?.split_at_checked(10)?;

    day.parse::<jiff::civil::Date>().is_ok_and(|date| date.to_string() == day).then_some(rest)
}

fn run(database: &Path, folder: &Path, day: &str) -> Result<(), String> {
    let file = folder.join(format!("pagepatrol-{day}.db"));

    std::fs::create_dir_all(folder).map_err(|error| format!("backup: {error}"))?;

    // What a crash in the middle of a copy left.
    for part in own_files(folder, |rest| rest.starts_with(".db.") && rest.ends_with(db::PART))? {
        remove(&part)?;
    }

    if !file.exists() {
        db::copy_to(database, &file)?;
    }

    for old in own_files(folder, |rest| rest == ".db")?.iter().rev().skip(KEEP) {
        remove(old)?;
    }

    Ok(())
}

fn own_files(folder: &Path, is_wanted: fn(&str) -> bool) -> Result<Vec<PathBuf>, String> {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .map_err(|error| format!("backup: {error}"))?
        .flatten()
        .filter(|entry| after_day(&entry.file_name().to_string_lossy()).is_some_and(is_wanted))
        .map(|entry| entry.path())
        .collect();

    files.sort();

    Ok(files)
}

fn remove(file: &Path) -> Result<(), String> {
    std::fs::remove_file(file).map_err(|error| format!("backup: {}: {error}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest_copies_and_only_deletes_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let db = db::Db::open(dir.path()).unwrap();
        let folder = dir.path().join("backups");

        std::fs::create_dir(&folder).unwrap();

        let others = ["mine.db", "pagepatrol-000.db", "pagepatrol-2026-06-01-old.db", "pagepatrol-manual.db", "x.part"];

        for name in others.into_iter().chain(["pagepatrol-2026-06-01.db.0011223344556677.part"]) {
            std::fs::write(folder.join(name), "").unwrap();
        }

        for day in ["2026-06-01", "2026-06-02", "2026-06-02", "2026-06-03"] {
            run(db.path(), &folder, day).unwrap();
        }

        let mut names: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();

        names.sort();
        assert_eq!(
            names,
            [
                "mine.db",
                "pagepatrol-000.db",
                "pagepatrol-2026-06-01-old.db",
                "pagepatrol-2026-06-02.db",
                "pagepatrol-2026-06-03.db",
                "pagepatrol-manual.db",
                "x.part"
            ]
        );
    }
}
