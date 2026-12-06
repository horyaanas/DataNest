//! Database backups (SQLite online backup API) and source-file copies.

use crate::schema::SCHEMA_VERSION;
use crate::{open_connection, DbResultExt, Storage};
use datanest_core::model::*;
use datanest_core::{DataNestError, Result};
use rusqlite::backup::Backup;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Copies a single source file next to the library backups before a
/// write-back, so a failed write can always be rolled back.
pub struct SourceBackup;

impl SourceBackup {
    pub fn backup_source_file(source: &Path, backup_dir: &Path) -> Result<PathBuf> {
        std::fs::create_dir_all(backup_dir)?;
        let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f");
        let stem = source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("source");
        let ext = source.extension().and_then(|s| s.to_str()).unwrap_or("");
        let name = if ext.is_empty() {
            format!("{stem}-{stamp}.bak")
        } else {
            format!("{stem}-{stamp}.{ext}.bak")
        };
        let dest = backup_dir.join(name);
        std::fs::copy(source, &dest)?;
        Ok(dest)
    }

    pub fn backup_bytes(source: &Path, backup_dir: &Path) -> Result<PathBuf> {
        Self::backup_source_file(source, backup_dir)
    }
}

fn backup_into(src_path: &Path, dest_path: &Path) -> Result<()> {
    let src = Connection::open(src_path).db()?;
    let mut dst = Connection::open(dest_path).db()?;
    let backup = Backup::new(&src, &mut dst).db()?;
    backup
        .run_to_completion(200, Duration::from_millis(50), None)
        .db()?;
    Ok(())
}

fn schema_version_of(path: &Path) -> Result<i64> {
    let conn = Connection::open(path).db()?;
    let v: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .db()?;
    Ok(v)
}

impl Storage {
    pub fn create_backup(&self, kind: &str, label: &str) -> Result<BackupInfo> {
        let dir = self.backups_dir();
        std::fs::create_dir_all(&dir)?;
        let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f");
        let file_name = format!("datanest-backup-{stamp}.db");
        let dest = dir.join(&file_name);
        // Checkpoint WAL so the online backup sees a consistent snapshot.
        {
            let conn = self.conn()?;
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)");
        }
        backup_into(self.db_path(), &dest)?;
        let size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
        let version = schema_version_of(&dest).unwrap_or(SCHEMA_VERSION);
        let info = BackupInfo {
            id: new_id(),
            kind: kind.to_string(),
            label: label.to_string(),
            path: dest.to_string_lossy().to_string(),
            created_at: now_iso(),
            size_bytes: size,
            verified: false,
            schema_version: version,
        };
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO backups (id, kind, label, path, created_at, size_bytes, verified, schema_version)
             VALUES (?1,?2,?3,?4,?5,?6,0,?7)",
            params![
                info.id,
                info.kind,
                info.label,
                info.path,
                info.created_at,
                info.size_bytes as i64,
                info.schema_version
            ],
        )
        .db()?;
        Ok(info)
    }

    pub fn list_backups(&self) -> Result<Vec<BackupInfo>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, kind, label, path, created_at, size_bytes, verified, schema_version
                 FROM backups ORDER BY created_at DESC",
            )
            .db()?;
        let rows = stmt
            .query_map([], |r| {
                Ok(BackupInfo {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    label: r.get(2)?,
                    path: r.get(3)?,
                    created_at: r.get(4)?,
                    size_bytes: r.get::<_, i64>(5)?.max(0) as u64,
                    verified: r.get::<_, i64>(6)? != 0,
                    schema_version: r.get(7)?,
                })
            })
            .db()?
            .collect::<std::result::Result<Vec<_>, _>>()
            .db()?;
        Ok(rows)
    }

    pub fn verify_backup(&self, id: &str) -> Result<bool> {
        let backups = self.list_backups()?;
        let Some(info) = backups.iter().find(|b| b.id == id) else {
            return Err(DataNestError::NotFound(format!("backup {id}")));
        };
        let path = Path::new(&info.path);
        let ok = path.exists()
            && schema_version_of(path)
                .map(|v| v <= SCHEMA_VERSION)
                .unwrap_or(false)
            && {
                let conn = Connection::open(path).db()?;
                let result: String = conn
                    .query_row("PRAGMA integrity_check", [], |r| r.get(0))
                    .db()?;
                result.eq_ignore_ascii_case("ok")
            };
        let conn = self.conn()?;
        conn.execute(
            "UPDATE backups SET verified = ?2 WHERE id = ?1",
            params![id, ok as i64],
        )
        .db()?;
        Ok(ok)
    }

    /// Restore replaces the live database. Callers must obtain explicit user
    /// confirmation first and should take a fresh backup beforehand; this
    /// function itself refuses backups from a newer schema version.
    pub fn restore_backup(&self, id: &str) -> Result<()> {
        let backups = self.list_backups()?;
        let Some(info) = backups.iter().find(|b| b.id == id) else {
            return Err(DataNestError::NotFound(format!("backup {id}")));
        };
        let path = PathBuf::from(&info.path);
        if !path.exists() {
            return Err(DataNestError::NotFound(info.path.clone()));
        }
        let version = schema_version_of(&path)?;
        if version > SCHEMA_VERSION {
            return Err(DataNestError::Other(format!(
                "backup schema version {version} is newer than this application ({SCHEMA_VERSION}); refusing to restore"
            )));
        }
        // Safety backup of the current state before overwriting it.
        let _ = self.create_backup("pre-restore", "Automatic backup before restore");
        {
            let conn = self.conn()?;
            let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)");
        }
        backup_into(&path, self.db_path())?;
        let mut conn = open_connection(self.db_path())?;
        crate::migrate(&mut conn)?;
        Ok(())
    }
}
