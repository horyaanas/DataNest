use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::{DatasetHeader, ImportReader, ReadOutcome, RowSink};
use datanest_core::text::classify_value;
use datanest_core::Result;
use rusqlite::{params, Connection, OpenFlags};
use std::path::Path;

pub struct SqliteReader;

fn open_readonly(path: &Path) -> Result<Connection> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| datanest_core::DataNestError::Database(e.to_string()))
}

fn table_names(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
        )
        .map_err(|e| datanest_core::DataNestError::Database(e.to_string()))?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| datanest_core::DataNestError::Database(e.to_string()))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| datanest_core::DataNestError::Database(e.to_string()))?);
    }
    Ok(out)
}

fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn columns(conn: &Connection, table: &str) -> Result<Vec<(String, String)>> {
    let sql = format!("PRAGMA table_info({})", quote_ident(table));
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| datanest_core::DataNestError::Database(e.to_string()))?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            ))
        })
        .map_err(|e| datanest_core::DataNestError::Database(e.to_string()))?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r.map_err(|e| datanest_core::DataNestError::Database(e.to_string()))?);
    }
    Ok(out)
}

fn value_to_text(v: &rusqlite::types::Value) -> Option<String> {
    match v {
        rusqlite::types::Value::Null => None,
        rusqlite::types::Value::Integer(i) => Some(i.to_string()),
        rusqlite::types::Value::Real(f) => {
            if *f == f.trunc() && f.abs() < 1e15 {
                Some((*f as i64).to_string())
            } else {
                Some(format!("{f}"))
            }
        }
        rusqlite::types::Value::Text(s) => Some(s.clone()),
        rusqlite::types::Value::Blob(b) => match std::str::from_utf8(b) {
            Ok(s) if s.chars().all(|c| !c.is_control() || c == '\n' || c == '\t') => {
                Some(s.to_string())
            }
            _ => Some(format!("<binary {} bytes>", b.len())),
        },
    }
}

fn declared_type(decl: &str) -> ValueType {
    let u = decl.to_ascii_uppercase();
    if u.contains("INT") {
        ValueType::Integer
    } else if u.contains("REAL") || u.contains("DOUB") || u.contains("DEC") || u.contains("NUM") {
        ValueType::Decimal
    } else if u.contains("BOOL") {
        ValueType::Boolean
    } else if u.contains("DATETIME") {
        ValueType::DateTime
    } else if u.contains("DATE") {
        ValueType::Date
    } else {
        ValueType::Text
    }
}

impl SqliteReader {
    fn sample_rows(
        conn: &Connection,
        table: &str,
        cols: &[(String, String)],
    ) -> Result<Vec<Vec<String>>> {
        let sql = format!("SELECT * FROM {} LIMIT 5", quote_ident(table));
        let mut stmt = conn
            .prepare(&sql)
            .map_err(|e| datanest_core::DataNestError::Database(e.to_string()))?;
        let width = cols.len();
        let rows = stmt
            .query_map([], |r| {
                let mut vals = Vec::with_capacity(width);
                for i in 0..width {
                    let v: rusqlite::types::Value = r.get(i)?;
                    vals.push(value_to_text(&v).unwrap_or_default());
                }
                Ok(vals)
            })
            .map_err(|e| datanest_core::DataNestError::Database(e.to_string()))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|e| datanest_core::DataNestError::Database(e.to_string()))?);
        }
        Ok(out)
    }
}

impl ImportReader for SqliteReader {
    fn format(&self) -> DataFormat {
        DataFormat::Sqlite
    }

    fn analyze(&self, path: &Path, _options: &ImportOptions) -> Result<FileAnalysis> {
        let mut a = base_analysis(path, DataFormat::Sqlite);
        a.encoding = Some("binary".into());
        let conn = match open_readonly(path) {
            Ok(c) => c,
            Err(e) => {
                a.can_import = false;
                a.error = Some(e.to_string());
                return Ok(a);
            }
        };
        let tables = table_names(&conn)?;
        let mut total = 0u64;
        for t in &tables {
            let cols = columns(&conn, t)?;
            let count: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM {}", quote_ident(t)),
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            total += count.max(0) as u64;
            let sample = Self::sample_rows(&conn, t, &cols).unwrap_or_default();
            a.sheets.push(SheetAnalysis {
                name: t.clone(),
                selector: t.clone(),
                rows: count.max(0) as u64,
                columns: cols.len() as u64,
                has_headers: true,
                sample_rows: sample,
            });
        }
        a.total_rows = total;
        a.total_columns = a.sheets.iter().map(|s| s.columns).max().unwrap_or(0);
        a.can_import = !tables.is_empty();
        if !a.can_import {
            a.error = Some("database contains no tables".into());
        }
        Ok(a)
    }

    fn read(
        &self,
        path: &Path,
        item: &ImportItem,
        options: &ImportOptions,
        sink: &mut dyn RowSink,
    ) -> Result<ReadOutcome> {
        let conn = open_readonly(path)?;
        let table = item
            .selector
            .clone()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                datanest_core::DataNestError::InvalidInput("table not selected".into())
            })?;
        let cols = columns(&conn, &table)?;
        if cols.is_empty() {
            return Err(datanest_core::DataNestError::NotFound(format!(
                "table {table}"
            )));
        }
        let labels: Vec<String> = cols.iter().map(|(n, _)| n.clone()).collect();
        // Sample types from declared types first, refine by values if asked.
        let mut sampled: Vec<Vec<Option<String>>> = vec![Vec::new(); cols.len()];
        let sample = Self::sample_rows(&conn, &table, &cols)?;
        for r in &sample {
            for (i, v) in r.iter().enumerate() {
                if i < sampled.len() {
                    sampled[i].push(Some(v.clone()).filter(|s| !s.is_empty()));
                }
            }
        }
        let mut headers = make_field_headers(&labels, &sampled, options.type_detection);
        for (i, h) in headers.iter_mut().enumerate() {
            if options.type_detection {
                let inferred = classify_value(sampled[i].first().and_then(|o| o.as_deref()));
                let declared = declared_type(&cols[i].1);
                if inferred == ValueType::Text && declared != ValueType::Text {
                    h.value_type = declared;
                }
            } else {
                h.value_type = declared_type(&cols[i].1);
            }
        }

        sink.begin_dataset(DatasetHeader {
            name: table.clone(),
            kind: DatasetKind::SqliteTable,
            selector: Some(table.clone()),
            fields: headers,
            source_encoding: Some("binary".into()),
            source_delimiter: None,
            has_header: true,
        })?;

        let width = cols.len();
        let with_rowid = format!(
            "SELECT rowid, * FROM {} ORDER BY rowid",
            quote_ident(&table)
        );
        let without = format!("SELECT * FROM {}", quote_ident(&table));
        let mut records = 0i64;
        let mut skipped = 0i64;

        let mut run = |sql: &str, has_rowid: bool| -> Result<()> {
            let mut stmt = conn
                .prepare(sql)
                .map_err(|e| datanest_core::DataNestError::Database(e.to_string()))?;
            let mut rows = stmt
                .query([])
                .map_err(|e| datanest_core::DataNestError::Database(e.to_string()))?;
            while let Some(row) = rows
                .next()
                .map_err(|e| datanest_core::DataNestError::Database(e.to_string()))?
            {
                let offset = if has_rowid { 1 } else { 0 };
                let mut vals: Vec<Option<String>> = Vec::with_capacity(width);
                for i in 0..width {
                    let v: rusqlite::types::Value = row
                        .get(offset + i)
                        .map_err(|e| datanest_core::DataNestError::Database(e.to_string()))?;
                    let text = value_to_text(&v);
                    vals.push(text.filter(|s| {
                        !s.trim().is_empty() || options.csv.empty_policy != EmptyPolicy::SkipRows
                    }));
                }
                if vals.iter().all(|v| v.is_none())
                    && options.csv.empty_policy == EmptyPolicy::SkipRows
                {
                    skipped += 1;
                    continue;
                }
                let src = if has_rowid {
                    row.get::<_, i64>(0).ok()
                } else {
                    None
                };
                sink.push_row_at(vals, src)?;
                records += 1;
            }
            Ok(())
        };

        // Decide up front whether the table has a rowid so a mid-stream
        // failure cannot duplicate rows through a fallback pass.
        let has_rowid = {
            let probe = conn.prepare(&with_rowid);
            probe.is_ok()
        };
        if has_rowid {
            run(&with_rowid, true)?;
        } else {
            run(&without, false)?;
        }
        let _ = params![];
        let mut outcome = sink.end_dataset()?;
        outcome.records = records;
        outcome.skipped = skipped;
        Ok(outcome)
    }
}
