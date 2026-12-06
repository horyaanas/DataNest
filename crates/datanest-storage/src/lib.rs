//! SQLite persistence for DataNest.
//!
//! One `Storage` instance is cheap to clone and can be shared across threads:
//! every operation opens a short-lived WAL connection. Long import batches use
//! a dedicated `DatasetWriter` connection with batched transactions.

pub mod backup;
pub mod datasets;
pub mod import_sink;
pub mod library;
pub mod schema;
pub mod search;
pub mod settings;

pub use backup::SourceBackup;
pub use import_sink::DatasetWriter;
pub use library::{SourceDraft, Storage};

use datanest_core::{DataNestError, Result};
use rusqlite::Connection;

pub(crate) trait DbResultExt<T> {
    fn db(self) -> Result<T>;
}

impl<T> DbResultExt<T> for rusqlite::Result<T> {
    fn db(self) -> Result<T> {
        self.map_err(|e| DataNestError::Database(e.to_string()))
    }
}

fn configure(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA busy_timeout = 8000;
         PRAGMA temp_store = MEMORY;",
    )
    .db()?;
    Ok(())
}

pub(crate) fn open_connection(path: &std::path::Path) -> Result<Connection> {
    let conn = Connection::open(path).db()?;
    configure(&conn)?;
    Ok(conn)
}

pub(crate) fn migrate(conn: &mut Connection) -> Result<()> {
    let current: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .db()?;
    for (version, sql) in schema::migrations() {
        if *version > current {
            let tx = conn.transaction().db()?;
            tx.execute_batch(sql).db()?;
            tx.pragma_update(None, "user_version", *version).db()?;
            tx.commit().db()?;
        }
    }
    Ok(())
}

pub(crate) fn db_size(path: &std::path::Path) -> u64 {
    let mut total = 0;
    for suffix in ["", "-wal", "-shm"] {
        let p = if suffix.is_empty() {
            path.to_path_buf()
        } else {
            std::path::PathBuf::from(format!("{}{}", path.display(), suffix))
        };
        if let Ok(meta) = std::fs::metadata(p) {
            total += meta.len();
        }
    }
    total
}

pub(crate) fn init_schema(dir: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let db_path = dir.join("datanest.db");
    let mut conn = open_connection(&db_path)?;
    migrate(&mut conn)?;
    Ok(())
}

pub(crate) fn optional_row<T>(r: rusqlite::Result<T>) -> Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(DataNestError::Database(e.to_string())),
    }
}

pub(crate) fn row_opt<T>(
    conn: &Connection,
    sql: &str,
    params: &[&dyn rusqlite::ToSql],
) -> Result<Option<T>>
where
    T: rusqlite::types::FromSql,
{
    optional_row(conn.query_row(sql, params, |r| r.get::<_, T>(0)))
}

pub(crate) fn escape_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

pub(crate) fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".into())
}

pub(crate) fn format_key(f: datanest_core::DataFormat) -> &'static str {
    f.key()
}
