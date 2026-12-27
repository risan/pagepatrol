//! `pagepatrol import <file>`: brings over the data of the old PagePulse or Ooops! worker, from a SQLite file made of
//! its D1 export. All of it or nothing, and only when there is no data of that app yet: the IDs of both sides are numbers
//! from 1, so they cannot be mixed.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior};

/// The tables of the old databases, one list for each app, and the condition for the rows `t` that still belong to
/// something. Everything else in them is about quotas.
const APPS: [&[(&str, &str)]; 2] = [
    &[
        ("sites", "1"),
        ("page_stats", "1"),
        ("events", "1"),
        ("salts", "1"),
        ("notifications", "kind IN ('weekly', 'spike')"),
    ],
    &[
        ("projects", "1"),
        ("issues", OF_PROJECT),
        ("samples", OF_ISSUE),
        ("issue_daily", OF_ISSUE),
        ("usage_daily", OF_PROJECT),
        ("source_maps", OF_PROJECT),
        ("jobs", OF_PROJECT),
    ],
];
const OF_PROJECT: &str = "project_id IN (SELECT id FROM main.projects)";
const OF_ISSUE: &str = "issue_id IN (SELECT id FROM main.issues)";
/// Tables whose IDs are never used again. Links to a deleted row stay in emails and browser tabs.
const LASTING_IDS: [&str; 3] = ["events", "projects", "issues"];

fn columns(connection: &Connection, schema: &str, table: &str) -> rusqlite::Result<Vec<String>> {
    // Without the generated columns, which cannot be written.
    let mut statement = connection.prepare("SELECT name FROM pragma_table_xinfo(?1, ?2) WHERE hidden = 0")?;

    statement.query_map([table, schema], |row| row.get(0))?.collect()
}

/// The number of rows added to each table. The server must be stopped.
pub fn run(database: &Path, file: &Path) -> Result<Vec<(&'static str, usize)>, String> {
    if !file.is_file() {
        return Err(format!("{} is not a file", file.display()));
    }

    let mut connection = Connection::open(database).map_err(|error| error.to_string())?;

    connection.execute("ATTACH ?1 AS old", [file.to_string_lossy()]).map_err(|error| error.to_string())?;

    let added = copy(&mut connection).map_err(|error| match error {
        Error::Taken(table) => format!("nothing was imported: there is data in {table} already"),
        Error::Sql(error) => format!("nothing was imported: {error}"),
    })?;

    if added.is_empty() {
        return Err(format!("{} has no data of PagePulse or Ooops!", file.display()));
    }

    Ok(added)
}

enum Error {
    Taken(&'static str),
    Sql(rusqlite::Error),
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Error {
        Error::Sql(error)
    }
}

fn copy(connection: &mut Connection) -> Result<Vec<(&'static str, usize)>, Error> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let mut added = Vec::new();

    for tables in APPS {
        // Only the projects have a table of the other app in their file: none has both.
        if columns(&transaction, "old", tables[0].0)?.is_empty() {
            continue;
        }

        for (table, condition) in tables {
            if transaction.query_row(&format!("SELECT EXISTS (SELECT 1 FROM main.{table})"), [], |row| row.get(0))? {
                return Err(Error::Taken(table));
            }

            added.push((*table, copy_table(&transaction, table, condition)?));
        }
    }

    // The old counter could be wrong after two changes at the same moment, and it limits what is stored.
    transaction.execute(
        "UPDATE projects SET issue_count = (SELECT COUNT(*) FROM issues WHERE project_id = projects.id)",
        [],
    )?;
    // The projects of websites that are counted here too.
    transaction.execute(
        "UPDATE projects SET site_id = (SELECT id FROM sites WHERE domain = projects.address)
         WHERE site_id IS NULL AND address != ''
           AND (SELECT COUNT(*) FROM projects p WHERE p.address = projects.address) = 1
           AND NOT EXISTS (SELECT 1 FROM projects p JOIN sites s ON s.id = p.site_id WHERE s.domain = projects.address)",
        [],
    )?;
    transaction.commit()?;

    Ok(added)
}

fn copy_table(transaction: &Transaction, table: &str, condition: &str) -> rusqlite::Result<usize> {
    let old = columns(transaction, "old", table)?;

    if old.is_empty() {
        return Ok(0);
    }

    let names: Vec<String> =
        columns(transaction, "main", table)?.into_iter().filter(|name| old.contains(name)).collect();
    let names = names.join(", ");
    let rows = transaction.execute(
        &format!("INSERT INTO main.{table} ({names}) SELECT {names} FROM old.{table} WHERE {condition}"),
        [],
    )?;

    if LASTING_IDS.contains(&table) {
        keep_last_id(transaction, table)?;
    }

    Ok(rows)
}

/// Continues after the last ID that the old database gave out, also when that row is gone.
fn keep_last_id(transaction: &Transaction, table: &str) -> rusqlite::Result<()> {
    if columns(transaction, "old", "sqlite_sequence")?.is_empty() {
        return Ok(());
    }

    let last: Option<i64> = transaction
        .query_row("SELECT MAX(seq) FROM old.sqlite_sequence WHERE name = ?", [table], |row| row.get(0))
        .optional()?
        .flatten();

    if let Some(last) = last {
        transaction.execute("DELETE FROM main.sqlite_sequence WHERE name = ?", [table])?;
        transaction.execute("INSERT INTO main.sqlite_sequence (name, seq) VALUES (?, ?)", (table, last))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    const OLD: &str = "
        CREATE TABLE sites (id TEXT PRIMARY KEY, name TEXT NOT NULL, domain TEXT NOT NULL, created_at TEXT NOT NULL);
        INSERT INTO sites VALUES ('blog.example', 'Blog', 'blog.example', '2026-01-01 00:00:00');
        CREATE TABLE projects (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, address TEXT NOT NULL, public_key TEXT NOT NULL,
          created_at INTEGER NOT NULL, issue_count INTEGER NOT NULL, rows_written INTEGER);
        INSERT INTO projects VALUES (1, 'Blog', 'blog.example', 'k1', 1, 9, 5), (2, 'Script', '', 'k2', 1, 0, 5);
        UPDATE sqlite_sequence SET seq = 7;
        CREATE TABLE issues (id INTEGER PRIMARY KEY, project_id INTEGER, fingerprint TEXT, level TEXT, message TEXT,
          count INTEGER, first_seen INTEGER, last_seen INTEGER);
        INSERT INTO issues VALUES (1, 1, 'aaaaaaaa', 'error', 'm', 1, 1, 1), (2, 7, 'aaaaaaaa', 'error', 'm', 1, 1, 1);
        CREATE TABLE usage_daily (day INTEGER, project_id INTEGER, items INTEGER);
        INSERT INTO usage_daily VALUES (1, 1, 5), (1, 7, 5);";

    fn old_file(folder: &Path) -> std::path::PathBuf {
        let file = folder.join("old.db");

        Connection::open(&file).unwrap().execute_batch(OLD).unwrap();

        file
    }

    #[test]
    fn a_second_import_is_refused_and_projects_find_their_site() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        let file = old_file(dir.path());
        let added = run(db.path(), &file).unwrap();

        assert_eq!(
            added.iter().filter(|(_, rows)| *rows > 0).collect::<Vec<_>>(),
            [&("sites", 1), &("projects", 2), &("issues", 1), &("usage_daily", 1)]
        );
        assert!(run(db.path(), &file).unwrap_err().contains("already"));

        let (linked, counts): (String, String) = db
            .get(|connection| {
                connection.query_row(
                    "SELECT group_concat(id || '=' || ifnull(site_id, '-') ORDER BY id),
                       group_concat(issue_count ORDER BY id) FROM projects",
                    [],
                    |row| Ok((row.get(0)?, row.get(1)?)),
                )
            })
            .unwrap();

        assert_eq!(linked, "1=blog.example,2=-");
        assert_eq!(counts, "1,0");
    }

    #[test]
    fn an_id_is_never_used_again() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();

        run(db.path(), &old_file(dir.path())).unwrap();

        let id = db
            .write(|tx| {
                tx.execute("INSERT INTO projects (name, public_key, created_at) VALUES ('New', 'k9', 1)", [])?;

                Ok(tx.last_insert_rowid())
            })
            .unwrap();

        // Project 7 was deleted in the old app.
        assert_eq!(id, 8);
    }

    #[test]
    fn a_file_of_another_program_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        let file = dir.path().join("other.db");

        Connection::open(&file).unwrap().execute_batch("CREATE TABLE things (id INTEGER)").unwrap();
        assert!(run(db.path(), &file).is_err());
    }

    #[test]
    fn nothing_is_imported_next_to_other_data() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();

        db.write(|tx| tx.execute("INSERT INTO projects (name, public_key, created_at) VALUES ('Other', 'k9', 1)", []))
            .unwrap();
        assert!(run(db.path(), &old_file(dir.path())).unwrap_err().contains("projects"));

        let sites: i64 = db.get(|c| c.query_row("SELECT COUNT(*) FROM sites", [], |row| row.get(0))).unwrap();

        assert_eq!(sites, 0);
    }
}
