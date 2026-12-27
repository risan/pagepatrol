//! The one SQLite file. Everything short runs right on the main thread, on one connection: a write
//! takes well under a millisecond. Reports can take longer, so they get a thread and a connection
//! of their own, one at a time, and both are gone when the report is done. That bounds the memory.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use tokio::sync::Semaphore;

const SCHEMA: &[&str] = &[include_str!("../schema/001.sql")];
/// Page caches in KiB. SQLite also spills a sort to a temporary file above the cache size.
const MAIN_CACHE_KB: i64 = 512;
const REPORT_CACHE_KB: i64 = 2048;
pub const FILE_NAME: &str = "pagepulse.db";

pub type Result<T> = rusqlite::Result<T>;

pub struct Db {
    main: Mutex<Connection>,
    path: PathBuf,
    reports: Semaphore,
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

        Ok(Db { main: Mutex::new(connection), path, reports: Semaphore::new(1) })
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

    /// A read that can take long. All statements of `read` see the same moment.
    pub async fn report<T, F>(&self, read: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T> + Send + 'static,
    {
        let _turn = self.reports.acquire().await.expect("never closed");
        let path = self.path.clone();

        tokio::task::spawn_blocking(move || {
            let mut connection =
                Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;

            configure(&connection, REPORT_CACHE_KB)?;

            let transaction = connection.transaction()?;

            read(&transaction)
        })
        .await
        .expect("a report panicked")
    }

    /// The size of the file, without the space that deleted rows left free.
    pub fn used_bytes(&self) -> Result<u64> {
        self.get(|connection| {
            connection.query_row(
                "SELECT (page_count - freelist_count) * page_size FROM pragma_page_count, pragma_freelist_count, pragma_page_size",
                [],
                |row| row.get::<_, i64>(0).map(|bytes| bytes as u64),
            )
        })
    }
}

/// Writes a complete copy of the database to a new file, also while the server runs. The copy gets its name only when
/// it is whole and on the disk.
pub fn copy_to(database: &Path, file: &Path) -> std::result::Result<(), String> {
    if file.exists() {
        return Err(format!("{} exists already", file.display()));
    }

    let part = file.with_extension("part");
    let _ = std::fs::remove_file(&part);
    let copy = || -> std::result::Result<(), Box<dyn std::error::Error>> {
        let connection = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)?;

        configure(&connection, MAIN_CACHE_KB)?;
        connection.execute("VACUUM INTO ?1", [part.to_string_lossy()])?;
        std::fs::File::open(&part)?.sync_all()?;
        std::fs::rename(&part, file)?;

        Ok(())
    };

    copy().map_err(|error| {
        let _ = std::fs::remove_file(&part);

        format!("backup to {}: {error}", file.display())
    })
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
        assert!(copy_to(db.path(), &file).is_err());
        assert!(!dir.path().join("copy.part").exists());
    }

    #[tokio::test]
    async fn a_report_cannot_write() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();

        assert!(db.report(|connection| connection.execute("DELETE FROM sites", [])).await.is_err());
    }
}
