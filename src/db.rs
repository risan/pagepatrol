//! The one SQLite file. Everything short runs right on the main thread, on one connection: a write
//! takes well under a millisecond. Reports can take longer, so they get a thread and a connection
//! of their own, one at a time, and both are gone when the report is done. That bounds the memory.

use std::fs::OpenOptions;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};
use tokio::sync::Semaphore;

use crate::traffic::{sources, speed};

const SCHEMA: &[&str] =
    &[include_str!("../schema/001.sql"), include_str!("../schema/002.sql"), include_str!("../schema/003.sql")];
/// Page caches in KiB. SQLite also spills a sort to a temporary file above the cache size.
const MAIN_CACHE_KB: i64 = 512;
const REPORT_CACHE_KB: i64 = 2048;
/// Steps of SQLite between two looks at whether a report is still wanted: well under a millisecond.
const STEPS_PER_CHECK: i32 = 10_000;
pub const FILE_NAME: &str = "pagepatrol.db";
/// The end of the name of a copy that is not whole yet.
pub const PART: &str = ".part";

pub type Result<T> = rusqlite::Result<T>;

pub struct Db {
    main: Mutex<Connection>,
    path: PathBuf,
    reports: Arc<Semaphore>,
}

fn configure(connection: &Connection, cache_kb: i64) -> Result<()> {
    connection.busy_timeout(Duration::from_secs(5))?;
    connection.pragma_update(None, "cache_size", -cache_kb)?;
    connection.pragma_update(None, "mmap_size", 0)
}

impl Db {
    pub fn open(data_dir: &Path) -> Result<Db> {
        let path = data_dir.join(FILE_NAME);
        let mut connection = Connection::open(&path)?;

        configure(&connection, MAIN_CACHE_KB)?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        // Truncates the log after a checkpoint, so one big change does not keep the disk space.
        connection.pragma_update(None, "journal_size_limit", 4 << 20)?;
        migrate(&mut connection)?;

        Ok(Db { main: Mutex::new(connection), path, reports: Arc::new(Semaphore::new(1)) })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Runs `change` in one transaction, which is undone when it fails. Keep it short: nothing else runs meanwhile.
    pub fn write<T>(&self, change: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let mut connection = self.main.lock().unwrap();
        let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let value = change(&transaction)?;

        transaction.commit()?;

        Ok(value)
    }

    /// A short read, such as one row by its key. Nothing else runs meanwhile.
    pub fn get<T>(&self, read: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        read(&self.main.lock().unwrap())
    }

    /// A read that can take long. All statements of `read` see the same moment. It stops when the future is dropped, such
    /// as when a browser no longer waits for the answer.
    pub async fn report<T, F>(&self, read: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T> + Send + 'static,
    {
        let turn = self.reports.clone().acquire_owned().await.expect("never closed");
        let path = self.path.clone();
        let wanted = Arc::new(());
        let request = Arc::downgrade(&wanted);
        let result = tokio::task::spawn_blocking(move || {
            // Held by the work itself, which takes a moment to stop when the request that wanted it is gone.
            let _turn = turn;
            let mut connection =
                Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;

            configure(&connection, REPORT_CACHE_KB)?;
            connection.progress_handler(STEPS_PER_CHECK, Some(move || request.strong_count() == 0))?;
            sources::add_functions(&connection)?;
            speed::add_functions(&connection)?;

            let transaction = connection.transaction()?;

            read(&transaction)
        })
        .await
        .expect("a report panicked");

        drop(wanted);

        result
    }

    /// The size of the file, without the space that deleted rows left free.
    pub fn used_bytes(&self) -> Result<u64> {
        self.get(used_bytes)
    }
}

/// The same inside a transaction, with its own changes.
pub fn used_bytes(connection: &Connection) -> Result<u64> {
    connection.query_row(
        "SELECT (page_count - freelist_count) * page_size FROM pragma_page_count, pragma_freelist_count, pragma_page_size",
        [],
        |row| row.get::<_, i64>(0).map(|bytes| bytes as u64),
    )
}

/// What the scheduled work remembers between runs.
pub fn state(connection: &Connection, key: &str) -> Result<Option<String>> {
    connection.query_row("SELECT value FROM state WHERE key = ?", [key], |row| row.get(0)).optional()
}

pub fn set_state(connection: &Connection, key: &str, value: &str) -> Result<()> {
    connection.execute("INSERT OR REPLACE INTO state (key, value) VALUES (?, ?)", [key, value])?;

    Ok(())
}

/// Writes a complete copy of the database to a new file, also while the server runs. The copy gets its name only when
/// it is whole and on the disk, and never replaces a file.
pub fn copy_to(database: &Path, file: &Path) -> std::result::Result<(), String> {
    if file.exists() {
        return Err(format!("{} exists already", file.display()));
    }

    let folder = file.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    // A name of its own, so no other file is touched.
    let part = folder.join(format!("{name}.{}{PART}", crate::auth::random_hex(8)));
    let copy = || -> std::result::Result<(), Box<dyn std::error::Error>> {
        let connection = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;

        configure(&connection, MAIN_CACHE_KB)?;
        // SQLite fills an empty file, and would let everybody read one that it makes itself.
        OpenOptions::new().write(true).create_new(true).mode(0o600).open(&part)?;
        connection.execute("VACUUM INTO ?1", [part.to_string_lossy()])?;
        std::fs::File::open(&part)?.sync_all()?;
        // Fails when the name was taken meanwhile. A rename would replace that file.
        std::fs::hard_link(&part, file)?;
        std::fs::File::open(folder)?.sync_all()?;

        Ok(())
    };
    let result = copy().map_err(|error| format!("backup to {}: {error}", file.display()));
    let _ = std::fs::remove_file(&part);

    result
}

fn migrate(connection: &mut Connection) -> Result<()> {
    let done: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;

    for (index, sql) in SCHEMA.iter().enumerate().skip(done as usize) {
        let transaction = connection.transaction()?;

        transaction.execute_batch(sql)?;
        transaction.pragma_update(None, "user_version", index as i64 + 1)?;
        transaction.commit()?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn opening_twice_keeps_the_data() {
        let dir = tempfile::tempdir().unwrap();
        let insert =
            "INSERT INTO sites (id, name, domain, created_at) VALUES ('a.com', 'A', 'a.com', '2026-01-01 00:00:00')";

        Db::open(dir.path()).unwrap().write(|tx| tx.execute(insert, [])).unwrap();

        let count: i64 = Db::open(dir.path())
            .unwrap()
            .get(|connection| connection.query_row("SELECT COUNT(*) FROM sites", [], |row| row.get(0)))
            .unwrap();

        assert_eq!(count, 1);
    }

    #[test]
    fn a_database_of_an_older_version_keeps_its_data() {
        let mut connection = Connection::open_in_memory().unwrap();

        SCHEMA[..2].iter().for_each(|sql| connection.execute_batch(sql).unwrap());
        connection
            .execute_batch(
                "PRAGMA user_version = 2;
                INSERT INTO sites (id, name, domain, created_at) VALUES ('a.com', 'A', 'a.com', '2026-01-01 00:00:00');
                INSERT INTO events (site, type, slug, path, source_group, created_at, engaged_ms)
                VALUES ('a.com', 'view', 'a', '/a/', 'direct', '2026-01-01 00:00:00', 7);",
            )
            .unwrap();
        // The second time there is nothing to do.
        migrate(&mut connection).unwrap();
        migrate(&mut connection).unwrap();

        let row: (i64, Option<i64>, Option<f64>) = connection
            .query_row("SELECT engaged_ms, lcp_ms, cls FROM events", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .unwrap();

        assert_eq!(row, (7, None, None));
    }

    #[test]
    fn a_failed_change_is_undone() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        let result = db.write(|tx| {
            tx.execute("INSERT INTO state VALUES ('a', '1')", [])?;
            tx.execute("INSERT INTO state VALUES ('a', '2')", [])
        });

        assert!(result.is_err());
        assert_eq!(
            db.get(|connection| connection.query_row("SELECT COUNT(*) FROM state", [], |row| row.get::<_, i64>(0)))
                .unwrap(),
            0
        );
    }

    #[test]
    fn a_copy_is_complete_and_never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        let file = dir.path().join("copy.db");

        db.write(|tx| tx.execute("INSERT INTO state VALUES ('a', '1')", [])).unwrap();
        copy_to(db.path(), &file).unwrap();

        let value: String =
            Connection::open(&file).unwrap().query_row("SELECT value FROM state", [], |row| row.get(0)).unwrap();

        assert_eq!(value, "1");
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(copy_to(db.path(), &file).is_err());
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> =
            std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();

        names.sort();

        names
    }

    #[test]
    fn a_copy_leaves_other_files_alone_also_when_it_fails() {
        let dir = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();

        std::fs::write(folder.path().join("now.part"), "mine").unwrap();
        copy_to(db.path(), &folder.path().join("now.db")).unwrap();
        assert!(copy_to(&dir.path().join("gone.db"), &folder.path().join("other.db")).is_err());
        assert!(copy_to(db.path(), &folder.path().join("now.part")).is_err());
        assert_eq!(names(folder.path()), ["now.db", "now.part"]);
        assert_eq!(std::fs::read(folder.path().join("now.part")).unwrap(), b"mine");
    }

    #[test]
    fn a_full_disk_undoes_the_change_and_damages_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        let add = |key: &str, bytes: i64| {
            db.write(|tx| tx.execute("INSERT INTO state VALUES (?1, hex(zeroblob(?2)))", (key, bytes)))
        };

        add("before", 10).unwrap();
        // As SQLite sees a disk without space.
        db.get(|connection| {
            let pages: i64 = connection.query_row("PRAGMA page_count", [], |row| row.get(0))?;

            connection.query_row(&format!("PRAGMA max_page_count = {}", pages + 2), [], |_| Ok(()))
        })
        .unwrap();

        let error = add("large", 100_000).unwrap_err();

        assert_eq!(error.sqlite_error_code(), Some(rusqlite::ErrorCode::DiskFull));
        // Small changes still work, and so does everything after the next start.
        add("after", 10).unwrap();
        drop(db);

        let (keys, check): (String, String) = Db::open(dir.path())
            .unwrap()
            .get(|connection| {
                connection.query_row(
                    "SELECT (SELECT group_concat(key) FROM state), (SELECT * FROM pragma_integrity_check)",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
            })
            .unwrap();

        assert_eq!((keys.as_str(), check.as_str()), ("after,before", "ok"));
    }

    #[tokio::test]
    async fn a_report_whose_request_is_gone_keeps_its_turn() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        let (started, has_started) = tokio::sync::oneshot::channel();
        let (finish, may_finish) = std::sync::mpsc::channel::<()>();
        let first = db.report(move |_| {
            started.send(()).unwrap();
            may_finish.recv().unwrap();

            Ok(())
        });

        tokio::select! {
            _ = first => unreachable!("it waits"),
            _ = has_started => {}
        }

        let short = Duration::from_millis(50);

        assert!(tokio::time::timeout(short, db.report(|_| Ok(()))).await.is_err());
        finish.send(()).unwrap();
        db.report(|_| Ok(())).await.unwrap();
    }

    #[tokio::test]
    async fn a_report_whose_request_is_gone_stops() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        // More than a minute of work, so a broken stop fails here, and does not hang.
        let long = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 1000000000)
            SELECT MAX(i) FROM n";
        let (started, has_started) = tokio::sync::oneshot::channel();
        let first = db.report(move |connection| {
            started.send(()).unwrap();
            connection.query_row(long, [], |row| row.get::<_, i64>(0))
        });

        tokio::select! {
            _ = first => panic!("the report ended"),
            started = has_started => started.unwrap(),
        }

        tokio::time::timeout(Duration::from_secs(10), db.report(|_| Ok(()))).await.expect("its turn ends").unwrap();
    }

    #[tokio::test]
    async fn a_report_cannot_write() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();

        assert!(db.report(|connection| connection.execute("DELETE FROM sites", [])).await.is_err());
    }
}
