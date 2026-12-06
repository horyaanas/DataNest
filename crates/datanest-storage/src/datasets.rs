//! Record paging, record details, edits and export-table loading.

use crate::{DbResultExt, Storage};
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::text::{classify_value, normalize_for_search};
use datanest_core::{DataNestError, Result};
use rusqlite::{params, Connection};
use std::collections::BTreeMap;

impl Storage {
    pub fn records_page(
        &self,
        dataset_id: &str,
        offset: i64,
        limit: i64,
        sort: Option<SortSpec>,
        filters: &[FilterSpec],
    ) -> Result<RecordPage> {
        let fields = self.fields(dataset_id)?;
        let field_id_by_key: BTreeMap<String, String> = fields
            .iter()
            .map(|f| (f.field.key.clone(), f.field.id.clone()))
            .collect();

        let conn = self.conn()?;
        let (where_sql, where_values): (String, Vec<rusqlite::types::Value>) = {
            let mut clauses: Vec<String> = vec!["r.dataset_id = ?".to_string()];
            let mut vals: Vec<rusqlite::types::Value> =
                vec![rusqlite::types::Value::Text(dataset_id.to_string())];
            for f in filters {
                if f.op == "any_contains" {
                    // Dataset-wide text search: any field may match.
                    let needle = normalize_for_search(f.value.as_deref().unwrap_or(""));
                    if needle.is_empty() {
                        continue;
                    }
                    let escaped = needle
                        .replace('\\', "\\\\")
                        .replace('%', "\\%")
                        .replace('_', "\\_");
                    let subs: Vec<String> = field_id_by_key
                        .values()
                        .map(|fid| {
                            format!(
                                "(SELECT rv.norm_value FROM record_values rv WHERE rv.record_id = r.id AND rv.field_id = '{fid}') LIKE '%' || ? || '%' ESCAPE '\\'"
                            )
                        })
                        .collect();
                    if !subs.is_empty() {
                        clauses.push(format!("({})", subs.join(" OR ")));
                        for _ in &subs {
                            vals.push(rusqlite::types::Value::Text(escaped.clone()));
                        }
                    }
                    continue;
                }
                let Some(fid) = field_id_by_key.get(&f.key) else {
                    continue;
                };
                let sub = format!(
                    "(SELECT rv.text_value FROM record_values rv WHERE rv.record_id = r.id AND rv.field_id = '{fid}')"
                );
                let sub_norm = format!(
                    "(SELECT rv.norm_value FROM record_values rv WHERE rv.record_id = r.id AND rv.field_id = '{fid}')"
                );
                match f.op.as_str() {
                    "empty" => clauses.push(format!("({sub} IS NULL OR TRIM({sub}) = '')")),
                    "not_empty" => {
                        clauses.push(format!("({sub} IS NOT NULL AND TRIM({sub}) != '')"))
                    }
                    "contains" => {
                        let needle = normalize_for_search(f.value.as_deref().unwrap_or(""));
                        clauses.push(format!("{sub_norm} LIKE '%' || ? || '%' ESCAPE '\\'"));
                        vals.push(rusqlite::types::Value::Text(
                            needle
                                .replace('\\', "\\\\")
                                .replace('%', "\\%")
                                .replace('_', "\\_"),
                        ));
                    }
                    "gt" => {
                        clauses.push(format!("CAST({sub} AS REAL) > CAST(? AS REAL)"));
                        vals.push(rusqlite::types::Value::Text(
                            f.value.clone().unwrap_or_default(),
                        ));
                    }
                    "lt" => {
                        clauses.push(format!("CAST({sub} AS REAL) < CAST(? AS REAL)"));
                        vals.push(rusqlite::types::Value::Text(
                            f.value.clone().unwrap_or_default(),
                        ));
                    }
                    "in" => {
                        let parts: Vec<String> = f
                            .value
                            .clone()
                            .unwrap_or_default()
                            .split('|')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                        if parts.is_empty() {
                            clauses.push("1=0".to_string());
                        } else {
                            let ph = std::iter::repeat("?")
                                .take(parts.len())
                                .collect::<Vec<_>>()
                                .join(",");
                            clauses.push(format!("{sub} IN ({ph})"));
                            for p in parts {
                                vals.push(rusqlite::types::Value::Text(p));
                            }
                        }
                    }
                    _ => {
                        // eq (default)
                        clauses.push(format!("{sub} = ?"));
                        vals.push(match &f.value {
                            Some(v) => rusqlite::types::Value::Text(v.clone()),
                            None => rusqlite::types::Value::Null,
                        });
                    }
                }
            }
            (format!("WHERE {}", clauses.join(" AND ")), vals)
        };

        let total: i64 = {
            let sql = format!("SELECT COUNT(*) FROM records r {where_sql}");
            let mut stmt = conn.prepare(&sql).db()?;
            stmt.query_row(rusqlite::params_from_iter(where_values.iter()), |r| {
                r.get(0)
            })
            .db()?
        };

        let order_sql = match &sort {
            Some(spec) if field_id_by_key.contains_key(&spec.key) => {
                let fid = &field_id_by_key[&spec.key];
                let dir = if spec.descending { "DESC" } else { "ASC" };
                format!(
                    "ORDER BY (SELECT rv.text_value FROM record_values rv WHERE rv.record_id = r.id AND rv.field_id = '{fid}') IS NULL, \
                     (SELECT rv.text_value FROM record_values rv WHERE rv.record_id = r.id AND rv.field_id = '{fid}') COLLATE NOCASE {dir}, r.ordinal"
                )
            }
            _ => "ORDER BY r.ordinal".to_string(),
        };

        let limit = limit.clamp(1, 5000);
        let offset = offset.max(0);
        let page_sql = format!(
            "SELECT r.id, r.ordinal, r.source_row, r.dirty FROM records r {where_sql} {order_sql} LIMIT ? OFFSET ?"
        );
        let mut ids: Vec<(String, i64, Option<i64>, bool)> = Vec::new();
        {
            let mut vals = where_values.clone();
            vals.push(rusqlite::types::Value::Integer(limit));
            vals.push(rusqlite::types::Value::Integer(offset));
            let mut stmt = conn.prepare(&page_sql).db()?;
            let rows = stmt
                .query_map(rusqlite::params_from_iter(vals.iter()), |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, Option<i64>>(2)?,
                        r.get::<_, i64>(3)? != 0,
                    ))
                })
                .db()?;
            for row in rows {
                ids.push(row.db()?);
            }
        }

        let rows = self.load_rows(&conn, &ids, &fields)?;
        Ok(RecordPage {
            dataset_id: dataset_id.to_string(),
            fields,
            rows,
            total,
            offset,
            limit,
            sort,
            filters: filters.to_vec(),
        })
    }

    fn load_rows(
        &self,
        conn: &Connection,
        page: &[(String, i64, Option<i64>, bool)],
        fields: &[FieldSummary],
    ) -> Result<Vec<RecordRow>> {
        if page.is_empty() {
            return Ok(vec![]);
        }
        let ph = std::iter::repeat("?")
            .take(page.len())
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT rv.record_id, f.key, rv.text_value FROM record_values rv
             JOIN fields f ON f.id = rv.field_id WHERE rv.record_id IN ({ph})"
        );
        let mut values_by_record: BTreeMap<String, BTreeMap<String, Option<String>>> =
            BTreeMap::new();
        {
            let params: Vec<&str> = page.iter().map(|p| p.0.as_str()).collect();
            let mut stmt = conn.prepare(&sql).db()?;
            let rows = stmt.query_map(rusqlite::params_from_iter(params.iter()), |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            });
            let rows = rows.db()?;
            for row in rows {
                let (rid, key, val) = row.db()?;
                values_by_record.entry(rid).or_default().insert(key, val);
            }
        }
        let mut out = Vec::with_capacity(page.len());
        for (id, ordinal, source_row, dirty) in page {
            let mut values: BTreeMap<String, Option<String>> = BTreeMap::new();
            let found = values_by_record.get(id);
            for f in fields {
                values.insert(
                    f.field.key.clone(),
                    found.and_then(|m| m.get(&f.field.key).cloned()).flatten(),
                );
            }
            out.push(RecordRow {
                id: id.clone(),
                ordinal: *ordinal,
                source_row: *source_row,
                dirty: *dirty,
                values,
            });
        }
        Ok(out)
    }

    pub fn record(&self, record_id: &str) -> Result<Option<RecordDetail>> {
        let conn = self.conn()?;
        let head = conn
            .query_row(
                "SELECT r.id, r.dataset_id, d.name, c.name, d.source_id, s.display_name,
                        s.original_path, s.format, s.can_write, r.source_row, r.ordinal, r.dirty
                 FROM records r
                 JOIN datasets d ON d.id = r.dataset_id
                 JOIN collections c ON c.id = d.collection_id
                 JOIN sources s ON s.id = d.source_id
                 WHERE r.id = ?1",
                [record_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, i64>(8)? != 0,
                        r.get::<_, Option<i64>>(9)?,
                        r.get::<_, i64>(10)?,
                        r.get::<_, i64>(11)? != 0,
                    ))
                },
            )
            .ok();
        let Some((
            id,
            dataset_id,
            dataset_name,
            collection_name,
            source_id,
            source_name,
            source_path,
            format_key,
            can_write,
            source_row,
            ordinal,
            dirty,
        )) = head
        else {
            return Ok(None);
        };

        let fields = self.fields(&dataset_id)?;
        let mut stmt = conn
            .prepare(
                "SELECT f.id, rv.text_value, rv.value_type FROM record_values rv
                 JOIN fields f ON f.id = rv.field_id
                 WHERE rv.record_id = ?1 ORDER BY f.ordinal",
            )
            .db()?;
        let mut by_id: BTreeMap<String, (Option<String>, ValueType)> = BTreeMap::new();
        let rows = stmt
            .query_map([record_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    ValueType::from_str_lossy(&r.get::<_, String>(2)?),
                ))
            })
            .db()?;
        for row in rows {
            let (fid, text, vt) = row.db()?;
            by_id.insert(fid, (text, vt));
        }

        let values: Vec<RecordValueView> = fields
            .iter()
            .map(|f| {
                let (text, vt) = by_id
                    .get(&f.field.id)
                    .cloned()
                    .unwrap_or((None, f.field.value_type));
                RecordValueView {
                    field_id: f.field.id.clone(),
                    key: f.field.key.clone(),
                    label: f.field.label.clone(),
                    ordinal: f.field.ordinal,
                    text,
                    value_type: vt,
                }
            })
            .collect();
        let title = pick_title(&values);

        Ok(Some(RecordDetail {
            id,
            dataset_id,
            dataset_name,
            collection_name,
            source_id,
            source_name,
            source_path,
            format: DataFormat::from_key(&format_key),
            can_write,
            source_row,
            ordinal,
            dirty,
            values,
            title,
        }))
    }

    pub fn update_value(
        &self,
        record_id: &str,
        field_key: &str,
        value: Option<&str>,
        mark_dirty: bool,
    ) -> Result<()> {
        let mut conn = self.conn()?;
        let field: Option<(String, String, String)> = conn
            .query_row(
                "SELECT f.id, f.dataset_id, f.label FROM fields f
                 JOIN records r ON r.dataset_id = f.dataset_id
                 WHERE r.id = ?1 AND f.key = ?2",
                params![record_id, field_key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .ok();
        let Some((field_id, _dataset_id, _label)) = field else {
            return Err(DataNestError::NotFound(format!(
                "field {field_key} on record {record_id}"
            )));
        };
        let vt = classify_value(value);
        let norm = value.map(normalize_for_search);
        let tx = conn.transaction().db()?;
        tx.execute(
            "INSERT INTO record_values (record_id, field_id, text_value, norm_value, value_type)
             VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT(record_id, field_id) DO UPDATE SET
               text_value = excluded.text_value, norm_value = excluded.norm_value,
               value_type = excluded.value_type",
            params![record_id, field_id, value, norm, vt.as_str()],
        )
        .db()?;
        tx.execute(
            "UPDATE records SET updated_at = ?2, dirty = CASE WHEN ?3 THEN 1 ELSE dirty END WHERE id = ?1",
            params![record_id, now_iso(), mark_dirty as i64],
        )
        .db()?;
        tx.commit().db()?;
        self.refresh_search(record_id)?;
        Ok(())
    }

    pub fn refresh_search(&self, record_id: &str) -> Result<()> {
        let Some(detail) = self.record(record_id)? else {
            return Ok(());
        };
        let conn = self.conn()?;
        let mut doc = String::new();
        for v in &detail.values {
            let Some(text) = v.text.as_ref().filter(|t| !t.trim().is_empty()) else {
                continue;
            };
            if !doc.is_empty() {
                doc.push('\n');
            }
            doc.push_str(&v.label);
            doc.push_str(": ");
            doc.push_str(text);
        }
        let norm_doc = normalize_for_search(&doc);
        let content = if norm_doc == doc {
            doc
        } else {
            format!("{doc}\n{norm_doc}")
        };
        conn.execute(
            "DELETE FROM record_search WHERE record_id = ?1",
            params![record_id],
        )
        .db()?;
        if !content.trim().is_empty() {
            conn.execute(
                "INSERT INTO record_search (record_id, dataset_id, source_id, dataset_name, content)
                 VALUES (?1,?2,?3,?4,?5)",
                params![record_id, detail.dataset_id, detail.source_id, detail.dataset_name, content],
            )
            .db()?;
        }
        Ok(())
    }

    pub fn add_record(
        &self,
        dataset_id: &str,
        values: &BTreeMap<String, Option<String>>,
    ) -> Result<String> {
        let fields = self.fields(dataset_id)?;
        if fields.is_empty() {
            return Err(DataNestError::InvalidInput("dataset has no fields".into()));
        }
        let conn = self.conn()?;
        let next_ordinal: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(ordinal), -1) + 1 FROM records WHERE dataset_id = ?1",
                [dataset_id],
                |r| r.get(0),
            )
            .db()?;
        let record_id = new_id();
        conn.execute(
            "INSERT INTO records (id, dataset_id, source_row, ordinal, raw_json, updated_at, dirty)
             VALUES (?1,?2,NULL,?3,'{}',?4,1)",
            params![record_id, dataset_id, next_ordinal, now_iso()],
        )
        .db()?;
        {
            let mut stmt = conn
                .prepare(
                    "INSERT INTO record_values (record_id, field_id, text_value, norm_value, value_type)
                     VALUES (?1,?2,?3,?4,?5)",
                )
                .db()?;
            for f in &fields {
                let text = values.get(&f.field.key).cloned().flatten();
                let vt = classify_value(text.as_deref());
                let norm = text.as_ref().map(|t| normalize_for_search(t));
                stmt.execute(params![record_id, f.field.id, text, norm, vt.as_str()])
                    .db()?;
            }
        }
        conn.execute(
            "UPDATE datasets SET row_count = row_count + 1, updated_at = ?2 WHERE id = ?1",
            params![dataset_id, now_iso()],
        )
        .db()?;
        self.refresh_search(&record_id)?;
        Ok(record_id)
    }

    pub fn delete_record_by_id(&self, record_id: &str) -> Result<()> {
        let conn = self.conn()?;
        let dataset_id: Option<String> = conn
            .query_row(
                "SELECT dataset_id FROM records WHERE id = ?1",
                [record_id],
                |r| r.get(0),
            )
            .ok();
        crate::import_sink::delete_record(self, record_id)?;
        if let Some(ds) = dataset_id {
            let conn2 = self.conn()?;
            conn2
                .execute(
                    "UPDATE datasets SET row_count = MAX(row_count - 1, 0), updated_at = ?2 WHERE id = ?1",
                    params![ds, now_iso()],
                )
                .db()?;
        }
        Ok(())
    }

    pub fn clear_dirty(&self, record_id: &str) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE records SET dirty = 0, updated_at = ?2 WHERE id = ?1",
            params![record_id, now_iso()],
        )
        .db()?;
        Ok(())
    }

    pub fn set_field_hidden(&self, field_id: &str, hidden: bool) -> Result<()> {
        let conn = self.conn()?;
        conn.execute(
            "UPDATE fields SET hidden = ?2 WHERE id = ?1",
            params![field_id, hidden as i64],
        )
        .db()?;
        Ok(())
    }

    pub fn reorder_fields(&self, dataset_id: &str, ordered_keys: &[String]) -> Result<()> {
        let mut conn = self.conn()?;
        let tx = conn.transaction().db()?;
        for (i, key) in ordered_keys.iter().enumerate() {
            tx.execute(
                "UPDATE fields SET ordinal = ?3 WHERE dataset_id = ?1 AND key = ?2",
                params![dataset_id, key, i as i64],
            )
            .db()?;
        }
        tx.commit().db()?;
        Ok(())
    }

    pub fn load_export_table(
        &self,
        dataset_id: &str,
        field_keys: &[String],
    ) -> Result<ExportTable> {
        let fields = self.fields(dataset_id)?;
        let dataset = self
            .dataset(dataset_id)?
            .ok_or_else(|| DataNestError::NotFound(dataset_id.into()))?;
        let wanted: Vec<&FieldSummary> = if field_keys.is_empty() {
            fields.iter().collect()
        } else {
            fields
                .iter()
                .filter(|f| field_keys.contains(&f.field.key))
                .collect()
        };
        let mut rows = Vec::new();
        let mut offset = 0;
        loop {
            let page = self.records_page(dataset_id, offset, 2000, None, &[])?;
            if page.rows.is_empty() {
                break;
            }
            for row in &page.rows {
                rows.push(
                    wanted
                        .iter()
                        .map(|f| row.values.get(&f.field.key).cloned().flatten())
                        .collect::<Vec<_>>(),
                );
            }
            offset += page.rows.len() as i64;
            if offset >= page.total {
                break;
            }
        }
        Ok(ExportTable {
            name: dataset.name.clone(),
            source_name: dataset.source_name.clone(),
            fields: wanted
                .iter()
                .map(|f| ExportField {
                    key: f.field.key.clone(),
                    label: f.field.label.clone(),
                })
                .collect(),
            rows,
        })
    }

    pub fn load_records_table(&self, record_ids: &[String]) -> Result<Vec<ExportTable>> {
        let mut grouped: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        for id in record_ids {
            if let Some(detail) = self.record(id)? {
                if !grouped.contains_key(&detail.dataset_id) {
                    order.push(detail.dataset_id.clone());
                }
                grouped
                    .entry(detail.dataset_id.clone())
                    .or_default()
                    .push(id.clone());
            }
        }
        let mut tables = Vec::new();
        for ds in order {
            let ids = &grouped[&ds];
            let full = self.load_export_table(&ds, &[])?;
            let wanted_ids: std::collections::HashSet<&str> =
                ids.iter().map(|s| s.as_str()).collect();
            // Rebuild rows for requested records in request order via details.
            let mut rows = Vec::new();
            for id in ids {
                if let Some(detail) = self.record(id)? {
                    rows.push(
                        full.fields
                            .iter()
                            .map(|f| {
                                detail
                                    .values
                                    .iter()
                                    .find(|v| v.key == f.key)
                                    .and_then(|v| v.text.clone())
                            })
                            .collect::<Vec<_>>(),
                    );
                }
            }
            let _ = wanted_ids;
            tables.push(ExportTable {
                name: full.name,
                source_name: full.source_name,
                fields: full.fields,
                rows,
            });
        }
        Ok(tables)
    }
}

pub fn pick_title(values: &[RecordValueView]) -> String {
    // Preferred title keys (English + Arabic), case-insensitive substring.
    const TITLE_HINTS: &[&str] = &[
        "name",
        "title",
        "الاسم",
        "اسم",
        "العنوان",
        "عنوان",
        "company",
        "الشركة",
        "product",
        "المنتج",
        "subject",
        "الموضوع",
    ];
    for hint in TITLE_HINTS {
        for v in values {
            let key_l = v.key.to_lowercase();
            let label_l = v.label.to_lowercase();
            if key_l.starts_with(hint) || label_l.starts_with(hint) || key_l == *hint {
                if let Some(text) = v.text.as_ref().filter(|t| !t.trim().is_empty()) {
                    return truncate_title(text.trim());
                }
            }
        }
    }
    for v in values {
        if let Some(text) = v.text.as_ref().filter(|t| !t.trim().is_empty()) {
            return truncate_title(text.trim());
        }
    }
    "Record".to_string()
}

fn truncate_title(text: &str) -> String {
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        if i >= 120 {
            out.push('…');
            break;
        }
        out.push(c);
    }
    out
}
