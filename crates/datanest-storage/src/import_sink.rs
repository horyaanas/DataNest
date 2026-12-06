//! Batched dataset writer used by the import engine.
//!
//! Rows arrive one at a time from streaming readers. This writer buffers them
//! in transactions of ~500 rows, inserts values, and maintains the FTS5 index
//! incrementally so the UI is never blocked and large files are never loaded
//! into memory.

use crate::{open_connection, DbResultExt, Storage};
use datanest_core::model::*;
use datanest_core::ports::FieldHeader;
use datanest_core::text::{classify_value, normalize_for_search};
use datanest_core::{DataNestError, Result};
use rusqlite::{params, Connection};

const BATCH: i64 = 500;

pub struct DatasetWriter {
    conn: Connection,
    pub dataset_id: String,
    source_id: String,
    dataset_name: String,
    field_ids: Vec<String>,
    field_labels: Vec<String>,
    ordinal: i64,
    pending: i64,
    in_tx: bool,
}

impl DatasetWriter {
    #[allow(clippy::too_many_arguments)]
    pub fn create(
        storage: &Storage,
        source_id: &str,
        collection_id: &str,
        name: &str,
        kind: DatasetKind,
        ordinal: i64,
        fields: &[FieldHeader],
        selector: Option<&str>,
        import_meta: &str,
    ) -> Result<Self> {
        let mut conn = storage.conn()?;
        // Re-import replaces the previous content of this dataset.
        delete_dataset_by_collection_name(&mut conn, collection_id, name)?;

        let dataset_id = new_id();
        let now = now_iso();
        conn.execute(
            "INSERT INTO datasets (id, collection_id, source_id, name, kind, ordinal, row_count, field_count, created_at, updated_at, selector, import_meta)
             VALUES (?1,?2,?3,?4,?5,?6,0,?7,?8,?8,?9,?10)",
            params![
                dataset_id,
                collection_id,
                source_id,
                name,
                kind.as_str(),
                ordinal,
                fields.len() as i64,
                now,
                selector,
                import_meta
            ],
        )
        .db()?;

        let mut field_ids = Vec::with_capacity(fields.len());
        let mut field_labels = Vec::with_capacity(fields.len());
        {
            let tx = conn.transaction().db()?;
            {
                let mut stmt = tx
                    .prepare(
                        "INSERT INTO fields (id, dataset_id, key, label, ordinal, value_type, hidden)
                         VALUES (?1,?2,?3,?4,?5,?6,0)",
                    )
                    .db()?;
                for (i, f) in fields.iter().enumerate() {
                    let fid = new_id();
                    stmt.execute(params![
                        fid,
                        dataset_id,
                        f.key,
                        f.label,
                        i as i64,
                        f.value_type.as_str()
                    ])
                    .db()?;
                    field_ids.push(fid);
                    field_labels.push(f.label.clone());
                }
            }
            tx.commit().db()?;
        }

        let mut writer = Self {
            conn,
            dataset_id,
            source_id: source_id.to_string(),
            dataset_name: name.to_string(),
            field_ids,
            field_labels,
            ordinal: 0,
            pending: 0,
            in_tx: false,
        };
        writer.begin_tx()?;
        Ok(writer)
    }

    fn begin_tx(&mut self) -> Result<()> {
        if !self.in_tx {
            self.conn.execute_batch("BEGIN").db()?;
            self.in_tx = true;
        }
        Ok(())
    }

    fn commit_tx(&mut self) -> Result<()> {
        if self.in_tx {
            self.conn.execute_batch("COMMIT").db()?;
            self.in_tx = false;
        }
        Ok(())
    }

    pub fn push_row(&mut self, values: &[Option<String>]) -> Result<()> {
        self.push_row_with_source(values, None)
    }

    pub fn push_row_with_source(
        &mut self,
        values: &[Option<String>],
        source_index: Option<i64>,
    ) -> Result<()> {
        self.begin_tx()?;
        let record_id = new_id();
        let now = now_iso();
        // raw_json preserves the flattened record for round-trip debugging/export.
        let raw: std::collections::BTreeMap<String, Option<String>> = self
            .field_labels
            .iter()
            .enumerate()
            .map(|(i, label)| (label.clone(), values.get(i).cloned().flatten()))
            .collect();
        let raw_json = serde_json::to_string(&raw).unwrap_or_default();

        {
            let mut stmt = self
                .conn
                .prepare_cached(
                    "INSERT INTO records (id, dataset_id, source_row, ordinal, raw_json, updated_at, dirty)
                     VALUES (?1,?2,?3,?4,?5,?6,0)",
                )
                .db()?;
            stmt.execute(params![
                record_id,
                self.dataset_id,
                source_index.unwrap_or(self.ordinal),
                self.ordinal,
                raw_json,
                now
            ])
            .db()?;
        }

        {
            let mut stmt = self
                .conn
                .prepare_cached(
                    "INSERT INTO record_values (record_id, field_id, text_value, norm_value, value_type)
                     VALUES (?1,?2,?3,?4,?5)",
                )
                .db()?;
            for (i, fid) in self.field_ids.iter().enumerate() {
                let text = values.get(i).cloned().flatten();
                let vt = classify_value(text.as_deref());
                let norm = text.as_ref().map(|t| normalize_for_search(t));
                stmt.execute(params![record_id, fid, text, norm, vt.as_str()])
                    .db()?;
            }
        }

        // Search document: "Label: value" pairs, original + normalised.
        let pairs: Vec<(&str, String)> = self
            .field_labels
            .iter()
            .enumerate()
            .filter_map(|(i, label)| {
                values
                    .get(i)
                    .cloned()
                    .flatten()
                    .filter(|v| !v.trim().is_empty())
                    .map(|v| (label.as_str(), v))
            })
            .collect();
        // Leak-free document building: build owned strings.
        let mut doc = String::new();
        for (label, value) in &pairs {
            if !doc.is_empty() {
                doc.push('\n');
            }
            doc.push_str(label);
            doc.push_str(": ");
            doc.push_str(value);
        }
        let norm_doc = normalize_for_search(&doc);
        let content = if norm_doc == doc {
            doc
        } else {
            format!("{doc}\n{norm_doc}")
        };
        if !content.trim().is_empty() {
            let mut stmt = self
                .conn
                .prepare_cached(
                    "INSERT INTO record_search (record_id, dataset_id, source_id, dataset_name, content)
                     VALUES (?1,?2,?3,?4,?5)",
                )
                .db()?;
            stmt.execute(params![
                record_id,
                self.dataset_id,
                self.source_id,
                self.dataset_name,
                content
            ])
            .db()?;
        }

        self.ordinal += 1;
        self.pending += 1;
        if self.pending >= BATCH {
            self.commit_tx()?;
            self.pending = 0;
        }
        Ok(())
    }

    pub fn count(&self) -> i64 {
        self.ordinal
    }

    pub fn finish(mut self) -> Result<(String, i64)> {
        self.commit_tx()?;
        let dataset_id = self.dataset_id.clone();
        let count = self.ordinal;
        self.conn
            .execute(
                "UPDATE datasets SET row_count = ?2, updated_at = ?3 WHERE id = ?1",
                params![dataset_id, count, now_iso()],
            )
            .db()?;
        Ok((dataset_id, count))
    }
}

impl Drop for DatasetWriter {
    fn drop(&mut self) {
        if self.in_tx {
            let _ = self.conn.execute_batch("ROLLBACK");
            self.in_tx = false;
        }
    }
}

/// Find or create a collection under a source. Returns its id.
pub fn ensure_collection(
    storage: &Storage,
    source_id: &str,
    name: &str,
    kind: DatasetKind,
    ordinal: i64,
) -> Result<String> {
    let conn = storage.conn()?;
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM collections WHERE source_id = ?1 AND name = ?2",
            params![source_id, name],
            |r| r.get(0),
        )
        .ok();
    if let Some(id) = existing {
        return Ok(id);
    }
    let id = new_id();
    conn.execute(
        "INSERT INTO collections (id, source_id, name, kind, ordinal) VALUES (?1,?2,?3,?4,?5)",
        params![id, source_id, name, kind.as_str(), ordinal],
    )
    .db()?;
    Ok(id)
}

/// Remove every dataset (records, values, search rows) belonging to a source.
/// The source row itself is kept so folder/favourite survive a re-import.
pub fn clear_source_datasets(storage: &Storage, source_id: &str) -> Result<()> {
    let mut conn = storage.conn()?;
    let tx = conn.transaction().db()?;
    tx.execute(
        "DELETE FROM record_search WHERE source_id = ?1",
        params![source_id],
    )
    .db()?;
    tx.execute(
        "DELETE FROM collections WHERE source_id = ?1",
        params![source_id],
    )
    .db()?;
    tx.commit().db()?;
    Ok(())
}

pub fn delete_dataset_by_collection_name(
    conn: &mut Connection,
    collection_id: &str,
    name: &str,
) -> Result<()> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM datasets WHERE collection_id = ?1 AND name = ?2",
            params![collection_id, name],
            |r| r.get(0),
        )
        .ok();
    if let Some(dataset_id) = existing {
        conn.execute(
            "DELETE FROM record_search WHERE dataset_id = ?1",
            params![dataset_id],
        )
        .db()?;
        conn.execute("DELETE FROM datasets WHERE id = ?1", params![dataset_id])
            .db()?;
    }
    Ok(())
}

/// Delete a single record plus its values and search row. Used by record
/// deletion in the application layer.
pub fn delete_record(storage: &Storage, record_id: &str) -> Result<()> {
    let conn = storage.conn()?;
    conn.execute(
        "DELETE FROM record_search WHERE record_id = ?1",
        params![record_id],
    )
    .db()?;
    conn.execute("DELETE FROM records WHERE id = ?1", params![record_id])
        .db()?;
    Ok(())
}

pub fn unused_err() -> DataNestError {
    DataNestError::Other("unused".into())
}

pub fn open_storage_connection(storage: &Storage) -> Result<Connection> {
    open_connection(storage.db_path())
}
