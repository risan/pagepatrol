//! `pagepulse import <file>`: brings over the data of the old PagePulse or Ooops! worker, from a SQLite file made of
//! its D1 export. Nothing that is here already changes; a second import of the same file adds nothing.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, TransactionBehavior};

/// The tables of the old databases, each before the ones that refer to it. Everything else in them is about quotas.
const TABLES: [&str; 12] = [
    "sites",
    "page_stats",
    "events",
    "salts",
    "notifications",
    "projects",
    "issues",
    "samples",
    "issue_daily",
    "usage_daily",
    "source_maps",
    "jobs",
];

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
        // The IDs of both sides are numbers from 1, so they cannot be mixed.
        Error::Taken(table) => format!("{table} has other data already: import into an empty database"),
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

    for table in TABLES {
        let old = columns(&transaction, "old", table)?;

        if old.is_empty() {
            continue;
        }

        if ["events", "projects", "issues"].contains(&table) && differs(&transaction, table)? {
            return Err(Error::Taken(table));
        }

        let names: Vec<String> =
            columns(&transaction, "main", table)?.into_iter().filter(|name| old.contains(name)).collect();
        let names = names.join(", ");
        let rows = transaction
            .execute(&format!("INSERT OR IGNORE INTO main.{table} ({names}) SELECT {names} FROM old.{table}"), [])?;

        added.push((table, rows));
    }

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

/// Whether both sides have a row with the same ID, or a project with the same name, that is not the same row.
fn differs(connection: &Connection, table: &str) -> rusqlite::Result<bool> {
    let (meets, same) = match table {
        "events" => ("b.id = a.id", "a.site = b.site AND a.created_at = b.created_at AND a.slug = b.slug"),
        "projects" => ("b.id = a.id OR b.name = a.name", "a.public_key = b.public_key"),
        _ => ("b.id = a.id", "a.fingerprint = b.fingerprint"),
    };

    connection
        .query_row(
            &format!("SELECT 1 FROM main.{table} a JOIN old.{table} b ON {meets} WHERE NOT ({same}) LIMIT 1"),
            [],
            |_| Ok(()),
        )
        .optional()
        .map(|row| row.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    const OLD: &str = "
        CREATE TABLE sites (id TEXT PRIMARY KEY, name TEXT NOT NULL, domain TEXT NOT NULL, created_at TEXT NOT NULL);
        INSERT INTO sites VALUES ('blog.example', 'Blog', 'blog.example', '2026-01-01 00:00:00');
        CREATE TABLE projects (id INTEGER PRIMARY KEY, name TEXT NOT NULL, address TEXT NOT NULL, public_key TEXT NOT NULL,
          created_at INTEGER NOT NULL, rows_written INTEGER);
        INSERT INTO projects VALUES (1, 'Blog', 'blog.example', 'k1', 1, 5), (2, 'Script', '', 'k2', 1, 5);";

    fn old_file(folder: &Path) -> std::path::PathBuf {
        let file = folder.join("old.db");

        Connection::open(&file).unwrap().execute_batch(OLD).unwrap();

        file
    }

    #[test]
    fn a_second_import_adds_nothing_and_projects_find_their_site() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        let file = old_file(dir.path());

        assert_eq!(run(db.path(), &file).ok().unwrap(), [("sites", 1), ("projects", 2)]);
        assert_eq!(run(db.path(), &file).ok().unwrap(), [("sites", 0), ("projects", 0)]);

        let linked: String = db
            .get(|connection| {
                connection.query_row(
                    "SELECT group_concat(id || '=' || ifnull(site_id, '-') ORDER BY id) FROM projects",
                    [],
                    |row| row.get(0),
                )
            })
            .unwrap();

        assert_eq!(linked, "1=blog.example,2=-");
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
    fn other_data_with_the_same_id_or_name_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();

        db.write(|tx| {
            tx.execute("INSERT INTO projects (id, name, public_key, created_at) VALUES (7, 'Blog', 'k9', 1)", [])
        })
        .unwrap();
        assert!(run(db.path(), &old_file(dir.path())).unwrap_err().contains("projects"));

        let sites: i64 = db.get(|c| c.query_row("SELECT COUNT(*) FROM sites", [], |row| row.get(0))).unwrap();

        assert_eq!(sites, 0);
    }
}
