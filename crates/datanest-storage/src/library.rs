use crate::{db_size, escape_like, open_connection, optional_row, DbResultExt};
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::{DataNestError, Result};
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SOURCE_SELECT: &str = "
    s.id, s.display_name, s.original_path, s.format, s.size_bytes, s.modified_at,
    s.content_hash, s.encoding, s.delimiter, s.status, s.can_write,
    s.read_only_reason, s.favorite, s.folder_id, s.created_at, s.updated_at,
    s.last_synced_at,
    (SELECT COUNT(*) FROM datasets d WHERE d.source_id = s.id),
    (SELECT COALESCE(SUM(d.row_count), 0) FROM datasets d WHERE d.source_id = s.id)
";

const DATASET_SELECT: &str = "
    d.id, d.collection_id, d.source_id, d.name, d.kind, d.ordinal, d.row_count,
    d.field_count, d.created_at, d.updated_at, c.name, s.display_name, s.format,
    s.can_write, d.selector, d.import_meta
";

#[derive(Clone)]
pub struct Storage {
    db_path: Arc<PathBuf>,
    root: Arc<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceDraft {
    pub display_name: String,
    pub original_path: String,
    pub format: DataFormat,
    pub size_bytes: u64,
    pub modified_at: Option<String>,
    pub content_hash: Option<String>,
    pub encoding: Option<String>,
    pub delimiter: Option<String>,
    pub can_write: bool,
    pub read_only_reason: Option<String>,
    pub status: SourceStatus,
}

impl Storage {
    pub fn open(db_path: impl AsRef<Path>) -> Result<Self> {
        let db_path = db_path.as_ref().to_path_buf();
        let root = db_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        std::fs::create_dir_all(&root)?;
        let mut conn = open_connection(&db_path)?;
        crate::migrate(&mut conn)?;
        drop(conn);
        Ok(Self {
            db_path: Arc::new(db_path),
            root: Arc::new(root),
        })
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.root.join("backups")
    }

    pub fn temp_dir(&self) -> PathBuf {
        self.root.join("tmp")
    }

    pub fn conn(&self) -> Result<Connection> {
        open_connection(&self.db_path)
    }

    pub fn storage_bytes(&self) -> u64 {
        db_size(&self.db_path)
    }

    pub fn integrity_check(&self) -> Result<bool> {
        let conn = self.conn()?;
        let result: String = conn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .db()?;
        Ok(result.eq_ignore_ascii_case("ok"))
    }

    pub fn dashboard_stats(&self) -> Result<DashboardStats> {
        let conn = self.conn()?;
        let source_count = conn
            .query_row("SELECT COUNT(*) FROM sources", [], |r| r.get(0))
            .db()?;
        let dataset_count = conn
            .query_row("SELECT COUNT(*) FROM datasets", [], |r| r.get(0))
            .db()?;
        let record_count = conn
            .query_row("SELECT COUNT(*) FROM records", [], |r| r.get(0))
            .db()?;
        let field_count = conn
            .query_row("SELECT COUNT(*) FROM fields", [], |r| r.get(0))
            .db()?;
        let dirty_records = conn
            .query_row("SELECT COUNT(*) FROM records WHERE dirty = 1", [], |r| {
                r.get(0)
            })
            .db()?;
        let missing_sources = conn
            .query_row(
                "SELECT COUNT(*) FROM sources WHERE status = 'missing'",
                [],
                |r| r.get(0),
            )
            .db()?;
        let last_import_at = optional_row(conn.query_row(
            "SELECT MAX(created_at) FROM import_jobs WHERE state = 'completed'",
            [],
            |r| r.get::<_, Option<String>>(0),
        ))?
        .flatten();

        let mut stmt = conn
            .prepare(
                "SELECT s.format, COUNT(*), COALESCE(SUM(d.row_count), 0)
                 FROM sources s LEFT JOIN datasets d ON d.source_id = s.id
                 GROUP BY s.format ORDER BY COUNT(*) DESC",
            )
            .db()?;
        let formats = stmt
            .query_map([], |r| {
                let key: String = r.get(0)?;
                Ok(FormatCount {
                    format: DataFormat::from_key(&key),
                    count: r.get(1)?,
                    record_count: r.get(2)?,
                })
            })
            .db()?
            .collect::<std::result::Result<Vec<_>, _>>()
            .db()?;

        Ok(DashboardStats {
            source_count,
            dataset_count,
            record_count,
            field_count,
            database_bytes: self.storage_bytes(),
            dirty_records,
            missing_sources,
            last_import_at,
            formats,
        })
    }

    // -- sources ---------------------------------------------------------

    pub fn create_source(&self, draft: &SourceDraft) -> Result<Source> {
        let conn = self.conn()?;
        let id = new_id();
        let now = now_iso();
        conn.execute(
            "INSERT INTO sources
             (id, display_name, original_path, format, size_bytes, modified_at, content_hash,
              encoding, delimiter, status, can_write, read_only_reason, favorite, folder_id,
              created_at, updated_at, last_synced_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,0,NULL,?13,?13,?13)",
            params![
                id,
                draft.display_name,
                draft.original_path,
                draft.format.key(),
                draft.size_bytes as i64,
                draft.modified_at,
                draft.content_hash,
                draft.encoding,
                draft.delimiter,
                status_key(draft.status),
                draft.can_write as i64,
                draft.read_only_reason,
                now,
            ],
        )
        .db()?;
        self.source(&id)?
            .ok_or_else(|| DataNestError::Other("source insert failed".into()))
    }

    pub fn source(&self, source_id: &str) -> Result<Option<Source>> {
        let conn = self.conn()?;
        let sql = format!("SELECT {SOURCE_SELECT} FROM sources s WHERE s.id = ?1");
        optional_row(conn.query_row(&sql, [source_id], map_source)).map(|r| r.map(finish_source))
    }

    pub fn source_by_path(&self, path: &str) -> Result<Option<Source>> {
        let conn = self.conn()?;
        let sql = format!("SELECT {SOURCE_SELECT} FROM sources s WHERE s.original_path = ?1");
        optional_row(conn.query_row(&sql, [path], map_source)).map(|r| r.map(finish_source))
    }

    pub fn list_sources(&self, filter: &LibraryFilter) -> Result<Vec<Source>> {
        let conn = self.conn()?;
        let mut sql = format!("SELECT {SOURCE_SELECT} FROM sources s WHERE 1=1");
        let mut values: Vec<Value> = Vec::new();
        if let Some(text) = filter
            .text
            .as_ref()
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
        {
            sql.push_str(
                " AND (s.display_name LIKE ? ESCAPE '\\' OR s.original_path LIKE ? ESCAPE '\\')",
            );
            let like = format!("%{}%", escape_like(text));
            values.push(Value::Text(like.clone()));
            values.push(Value::Text(like));
        }
        if !filter.formats.is_empty() {
            let placeholders = std::iter::repeat("?")
                .take(filter.formats.len())
                .collect::<Vec<_>>()
                .join(",");
            sql.push_str(&format!(" AND s.format IN ({placeholders})"));
            for f in &filter.formats {
                values.push(Value::Text(f.key().into()));
            }
        }
        if filter.favorite_only {
            sql.push_str(" AND s.favorite = 1");
        }
        if let Some(folder) = &filter.folder_id {
            sql.push_str(" AND s.folder_id = ?");
            values.push(Value::Text(folder.clone()));
        }
        sql.push_str(" ORDER BY s.updated_at DESC, s.display_name COLLATE NOCASE");
        let mut stmt = conn.prepare(&sql).db()?;
        let rows = stmt
            .query_map(params_from_iter(values), map_source)
            .db()?
            .collect::<std::result::Result<Vec<_>, _>>()
            .db()?;
        Ok(rows.into_iter().map(finish_source).collect())
    }

    pub fn set_source_favorite(&self, source_id: &str, favorite: bool) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE sources SET favorite = ?2, updated_at = ?3 WHERE id = ?1",
            params![source_id, favorite as i64, now_iso()],
        )
        .db()?;
        Ok(())
    }

    pub fn rename_source(&self, source_id: &str, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() {
            return Err(DataNestError::InvalidInput("name cannot be empty".into()));
        }
        let conn = self.conn()?;
        conn.execute(
            "UPDATE sources SET display_name = ?2, updated_at = ?3 WHERE id = ?1",
            params![source_id, name, now_iso()],
        )
        .db()?;
        Ok(())
    }

    pub fn move_source_to_folder(&self, source_id: &str, folder_id: Option<&str>) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE sources SET folder_id = ?2, updated_at = ?3 WHERE id = ?1",
            params![source_id, folder_id, now_iso()],
        )
        .db()?;
        Ok(())
    }

    pub fn refresh_source_meta(
        &self,
        source_id: &str,
        hash: Option<&str>,
        size: u64,
        modified_at: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE sources SET content_hash = COALESCE(?2, content_hash), size_bytes = ?3,
             modified_at = COALESCE(?4, modified_at), updated_at = ?5, last_synced_at = ?5,
             status = 'ready' WHERE id = ?1",
            params![source_id, hash, size as i64, modified_at, now_iso()],
        )
        .db()?;
        Ok(())
    }

    pub fn update_source_format_meta(
        &self,
        source_id: &str,
        encoding: Option<&str>,
        delimiter: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE sources SET encoding = COALESCE(?2, encoding),
             delimiter = COALESCE(?3, delimiter) WHERE id = ?1",
            params![source_id, encoding, delimiter],
        )
        .db()?;
        Ok(())
    }

    pub fn mark_source_status(&self, source_id: &str, status: SourceStatus) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE sources SET status = ?2, updated_at = ?3 WHERE id = ?1",
            params![source_id, status_key(status), now_iso()],
        )
        .db()?;
        Ok(())
    }

    pub fn delete_source(&self, source_id: &str) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "DELETE FROM record_search WHERE source_id = ?1",
            [source_id],
        )
        .db()?;
        conn.execute("DELETE FROM sources WHERE id = ?1", [source_id])
            .db()?;
        Ok(())
    }

    // -- datasets --------------------------------------------------------

    pub fn list_datasets(&self, source_id: Option<&str>) -> Result<Vec<Dataset>> {
        let conn = self.conn()?;
        let mut sql = format!(
            "SELECT {DATASET_SELECT} FROM datasets d
             JOIN collections c ON c.id = d.collection_id
             JOIN sources s ON s.id = d.source_id WHERE 1=1"
        );
        if source_id.is_some() {
            sql.push_str(" AND d.source_id = ?1");
        }
        sql.push_str(" ORDER BY s.display_name COLLATE NOCASE, c.ordinal, d.ordinal");
        let mut stmt = conn.prepare(&sql).db()?;
        let rows = if let Some(id) = source_id {
            stmt.query_map([id], map_dataset)
                .db()?
                .collect::<std::result::Result<Vec<_>, _>>()
        } else {
            stmt.query_map([], map_dataset)
                .db()?
                .collect::<std::result::Result<Vec<_>, _>>()
        }
        .db()?;
        Ok(rows)
    }

    pub fn dataset(&self, dataset_id: &str) -> Result<Option<Dataset>> {
        let conn = self.conn()?;
        let sql = format!(
            "SELECT {DATASET_SELECT} FROM datasets d
             JOIN collections c ON c.id = d.collection_id
             JOIN sources s ON s.id = d.source_id WHERE d.id = ?1"
        );
        optional_row(conn.query_row(&sql, [dataset_id], map_dataset))
    }

    pub fn fields(&self, dataset_id: &str) -> Result<Vec<FieldSummary>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT f.id, f.dataset_id, f.key, f.label, f.ordinal, f.value_type, f.hidden,
                        (SELECT COUNT(*) FROM record_values rv
                          WHERE rv.field_id = f.id
                            AND (rv.text_value IS NULL OR TRIM(rv.text_value) = ''))
                 FROM fields f WHERE f.dataset_id = ?1 ORDER BY f.ordinal",
            )
            .db()?;
        let rows = stmt
            .query_map([dataset_id], |r| {
                Ok(FieldSummary {
                    field: Field {
                        id: r.get(0)?,
                        dataset_id: r.get(1)?,
                        key: r.get(2)?,
                        label: r.get(3)?,
                        ordinal: r.get(4)?,
                        value_type: ValueType::from_str_lossy(&r.get::<_, String>(5)?),
                        hidden: r.get::<_, i64>(6)? != 0,
                    },
                    null_count: r.get(7)?,
                })
            })
            .db()?
            .collect::<std::result::Result<Vec<_>, _>>()
            .db()?;
        Ok(rows)
    }

    // -- folders ---------------------------------------------------------

    pub fn list_folders(&self) -> Result<Vec<Folder>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, name, parent_id, created_at FROM folders ORDER BY name COLLATE NOCASE",
            )
            .db()?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Folder {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    parent_id: r.get(2)?,
                    created_at: r.get(3)?,
                })
            })
            .db()?
            .collect::<std::result::Result<Vec<_>, _>>()
            .db()?;
        Ok(rows)
    }

    pub fn create_folder(&self, name: &str, parent_id: Option<&str>) -> Result<Folder> {
        let name = name.trim();
        if name.is_empty() {
            return Err(DataNestError::InvalidInput("folder name is empty".into()));
        }
        let conn = self.conn()?;
        let id = new_id();
        let created_at = now_iso();
        conn.execute(
            "INSERT INTO folders (id, name, parent_id, created_at) VALUES (?1,?2,?3,?4)",
            params![id, name, parent_id, created_at],
        )
        .db()?;
        Ok(Folder {
            id,
            name: name.to_string(),
            parent_id: parent_id.map(str::to_string),
            created_at,
        })
    }

    pub fn delete_folder(&self, folder_id: &str) -> Result<()> {
        let conn = self.conn()?;
        conn.execute("DELETE FROM folders WHERE id = ?1", [folder_id])
            .db()?;
        Ok(())
    }

    // -- settings --------------------------------------------------------

    pub fn settings(&self) -> Result<SettingsMap> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare("SELECT key, value_json FROM app_settings")
            .db()?;
        let rows = stmt
            .query_map([], |r| {
                let key: String = r.get(0)?;
                let raw: String = r.get(1)?;
                Ok((
                    key,
                    serde_json::from_str(&raw).unwrap_or(serde_json::Value::Null),
                ))
            })
            .db()?
            .collect::<std::result::Result<Vec<_>, _>>()
            .db()?;
        Ok(rows.into_iter().collect())
    }

    pub fn set_settings(&self, values: &SettingsMap) -> Result<()> {
        let mut conn = self.conn()?;
        let tx = conn.transaction().db()?;
        let now = now_iso();
        {
            let mut stmt = tx
                .prepare(
                    "INSERT INTO app_settings (key, value_json, updated_at) VALUES (?1,?2,?3)
                     ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json,
                     updated_at = excluded.updated_at",
                )
                .db()?;
            for (key, value) in values {
                stmt.execute(params![key, crate::json(value), now]).db()?;
            }
        }
        tx.commit().db()?;
        Ok(())
    }

    // -- saved filters ---------------------------------------------------

    pub fn list_saved_filters(&self) -> Result<Vec<SavedFilter>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare("SELECT id, name, query, options_json, created_at FROM saved_filters ORDER BY created_at DESC")
            .db()?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SavedFilter {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    query: r.get(2)?,
                    options_json: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })
            .db()?
            .collect::<std::result::Result<Vec<_>, _>>()
            .db()?;
        Ok(rows)
    }

    pub fn save_filter(&self, name: &str, query: &str, options_json: &str) -> Result<SavedFilter> {
        let conn = self.conn()?;
        let filter = SavedFilter {
            id: new_id(),
            name: name.trim().to_string(),
            query: query.to_string(),
            options_json: options_json.to_string(),
            created_at: now_iso(),
        };
        conn.execute(
            "INSERT INTO saved_filters (id, name, query, options_json, created_at) VALUES (?1,?2,?3,?4,?5)",
            params![filter.id, filter.name, filter.query, filter.options_json, filter.created_at],
        )
        .db()?;
        Ok(filter)
    }

    pub fn delete_saved_filter(&self, id: &str) -> Result<()> {
        let conn = self.conn()?;
        conn.execute("DELETE FROM saved_filters WHERE id = ?1", [id])
            .db()?;
        Ok(())
    }

    // -- history ---------------------------------------------------------

    pub fn record_operation(
        &self,
        kind: &str,
        description: &str,
        source_id: Option<&str>,
        dataset_id: Option<&str>,
        record_id: Option<&str>,
        status: &str,
        detail: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO operation_history
             (id, kind, description, source_id, dataset_id, record_id, status, created_at, detail)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                new_id(),
                kind,
                description,
                source_id,
                dataset_id,
                record_id,
                status,
                now_iso(),
                detail
            ],
        )
        .db()?;
        Ok(())
    }

    pub fn history(&self, limit: i64) -> Result<Vec<OperationEntry>> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, kind, description, source_id, dataset_id, record_id, status,
                        created_at, detail
                 FROM operation_history ORDER BY created_at DESC LIMIT ?1",
            )
            .db()?;
        let rows = stmt
            .query_map([limit], |r| {
                Ok(OperationEntry {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    description: r.get(2)?,
                    source_id: r.get(3)?,
                    dataset_id: r.get(4)?,
                    record_id: r.get(5)?,
                    status: r.get(6)?,
                    created_at: r.get(7)?,
                    detail: r.get(8)?,
                })
            })
            .db()?
            .collect::<std::result::Result<Vec<_>, _>>()
            .db()?;
        Ok(rows)
    }

    // -- jobs ------------------------------------------------------------

    pub fn start_job(&self, id: &str, plan_json: Option<&str>) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO import_jobs (id, plan_json, state, total_records, created_at)
             VALUES (?1, ?2, 'running', 0, ?3)",
            params![id, plan_json, now_iso()],
        )
        .db()?;
        Ok(())
    }

    pub fn finish_job(
        &self,
        id: &str,
        state: &str,
        total_records: i64,
        detail: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE import_jobs SET state = ?2, total_records = ?3, finished_at = ?4, detail = ?5
             WHERE id = ?1",
            params![id, state, total_records, now_iso(), detail],
        )
        .db()?;
        Ok(())
    }

    pub fn log_export(
        &self,
        format: &str,
        destination: &str,
        rows: i64,
        state: &str,
        detail: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "INSERT INTO export_jobs (id, format, destination, rows, state, created_at, finished_at, detail)
             VALUES (?1,?2,?3,?4,?5,?6,?6,?7)",
            params![new_id(), format, destination, rows, state, now_iso(), detail],
        )
        .db()?;
        Ok(())
    }
}

fn status_key(status: SourceStatus) -> &'static str {
    match status {
        SourceStatus::Ready => "ready",
        SourceStatus::Missing => "missing",
        SourceStatus::Error => "error",
        SourceStatus::Importing => "importing",
    }
}

fn status_from_key(key: &str) -> SourceStatus {
    match key {
        "missing" => SourceStatus::Missing,
        "error" => SourceStatus::Error,
        "importing" => SourceStatus::Importing,
        _ => SourceStatus::Ready,
    }
}

fn map_source(r: &rusqlite::Row<'_>) -> rusqlite::Result<Source> {
    Ok(Source {
        id: r.get(0)?,
        display_name: r.get(1)?,
        original_path: r.get(2)?,
        format: DataFormat::from_key(&r.get::<_, String>(3)?),
        size_bytes: r.get::<_, i64>(4)?.max(0) as u64,
        modified_at: r.get(5)?,
        content_hash: r.get(6)?,
        encoding: r.get(7)?,
        delimiter: r.get(8)?,
        status: status_from_key(&r.get::<_, String>(9)?),
        can_write: r.get::<_, i64>(10)? != 0,
        read_only_reason: r.get(11)?,
        favorite: r.get::<_, i64>(12)? != 0,
        folder_id: r.get(13)?,
        created_at: r.get(14)?,
        updated_at: r.get(15)?,
        last_synced_at: r.get(16)?,
        dataset_count: r.get(17)?,
        record_count: r.get(18)?,
        missing_file: false,
    })
}

fn finish_source(mut source: Source) -> Source {
    source.missing_file = !Path::new(&source.original_path).exists();
    if source.missing_file && source.status == SourceStatus::Ready {
        source.status = SourceStatus::Missing;
    }
    source
}

fn map_dataset(r: &rusqlite::Row<'_>) -> rusqlite::Result<Dataset> {
    Ok(Dataset {
        id: r.get(0)?,
        collection_id: r.get(1)?,
        source_id: r.get(2)?,
        name: r.get(3)?,
        kind: DatasetKind::from_str_lossy(&r.get::<_, String>(4)?),
        ordinal: r.get(5)?,
        row_count: r.get(6)?,
        field_count: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
        collection_name: r.get(10)?,
        source_name: r.get(11)?,
        format: DataFormat::from_key(&r.get::<_, String>(12)?),
        can_write: r.get::<_, i64>(13)? != 0,
        selector: r.get(14)?,
        import_meta: r.get(15)?,
    })
}
