//! A daily copy of the database in `<data dir>/backups`, one file for each of the last days. They help against a
//! damaged or wrongly changed database. Against a broken disk, copy them to another machine: see docs/setup.md.

use std::path::Path;

use crate::app::Shared;
use crate::db;

/// The disk is small, and each copy is as large as the database.
const KEEP: usize = 2;

pub async fn daily(app: &Shared) {
    let database = app.db.path().to_path_buf();
    let folder = app.config.data_dir.join("backups");
    let day = jiff::Timestamp::from_millisecond(app.now()).unwrap_or_default().to_string()[..10].to_string();
    let result = tokio::task::spawn_blocking(move || run(&database, &folder, &day)).await;

    match result {
        Ok(Ok(())) => {}
        Ok(Err(error)) => eprintln!("{error}"),
        Err(error) => eprintln!("backup: {error}"),
    }
}

fn run(database: &Path, folder: &Path, day: &str) -> Result<(), String> {
    let file = folder.join(format!("pagepulse-{day}.db"));

    std::fs::create_dir_all(folder).map_err(|error| format!("backup: {error}"))?;

    if !file.exists() {
        db::copy_to(database, &file)?;
    }

    let mut copies: Vec<_> = std::fs::read_dir(folder)
        .map_err(|error| format!("backup: {error}"))?
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();

            name.starts_with("pagepulse-") && name.ends_with(".db")
        })
        .map(|entry| entry.path())
        .collect();

    copies.sort();

    for old in copies.iter().rev().skip(KEEP) {
        std::fs::remove_file(old).map_err(|error| format!("backup: {error}"))?;
    }

    Ok(())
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
        std::fs::write(folder.join("mine.db"), "").unwrap();

        for day in ["2026-06-01", "2026-06-02", "2026-06-02", "2026-06-03"] {
            run(db.path(), &folder, day).unwrap();
        }

        let mut names: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();

        names.sort();
        assert_eq!(names, ["mine.db", "pagepulse-2026-06-02.db", "pagepulse-2026-06-03.db"]);
    }
}
