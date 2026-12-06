use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::ExportWriter;
use datanest_core::{DataNestError, Result};
use rusqlite::{params, Connection};
use std::path::Path;

pub struct SqliteWriter;

pub fn write_sqlite_database(
    destination: &Path,
    tables: &[ExportTable],
    options: &ExportOptions,
) -> Result<u64> {
    if destination.exists() {
        std::fs::remove_file(destination)?;
    }
    let mut conn =
        Connection::open(destination).map_err(|e| DataNestError::Database(e.to_string()))?;
    let tx = conn
        .transaction()
        .map_err(|e| DataNestError::Database(e.to_string()))?;
    let mut used_tables: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (ti, table) in tables.iter().enumerate() {
        let mut table_name = sanitize_sqlite_ident(&table.name, &format!("records_{}", ti + 1));
        let base = table_name.clone();
        let mut n = 2;
        while used_tables.contains(&table_name) {
            table_name = format!("{base}_{n}");
            n += 1;
        }
        used_tables.insert(table_name.clone());

        let mut col_names: Vec<String> = Vec::new();
        let mut used_cols: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (i, f) in table.fields.iter().enumerate() {
            let mut c = sanitize_sqlite_ident(&f.label, &format!("column_{}", i + 1));
            let b = c.clone();
            let mut m = 2;
            while used_cols.contains(&c) {
                c = format!("{b}_{m}");
                m += 1;
            }
            used_cols.insert(c.clone());
            col_names.push(c);
        }
        if col_names.is_empty() {
            col_names.push("value".to_string());
        }
        let cols_sql = col_names
            .iter()
            .map(|c| format!("\"{}\" TEXT", c.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(", ");
        tx.execute(
            &format!(
                "CREATE TABLE \"{}\" ({})",
                table_name.replace('"', "\"\""),
                cols_sql
            ),
            [],
        )
        .map_err(|e| DataNestError::Database(e.to_string()))?;

        let placeholders = std::iter::repeat("?")
            .take(col_names.len())
            .collect::<Vec<_>>()
            .join(",");
        let insert_sql = format!(
            "INSERT INTO \"{}\" VALUES ({})",
            table_name.replace('"', "\"\""),
            placeholders
        );
        {
            let mut stmt = tx
                .prepare(&insert_sql)
                .map_err(|e| DataNestError::Database(e.to_string()))?;
            for row in &table.rows {
                let cells: Vec<String> = row
                    .iter()
                    .map(|c| {
                        c.as_deref()
                            .map(|v| format_value(v, options))
                            .unwrap_or_default()
                    })
                    .collect();
                let refs: Vec<&dyn rusqlite::ToSql> =
                    cells.iter().map(|c| c as &dyn rusqlite::ToSql).collect();
                stmt.execute(rusqlite::params_from_iter(refs))
                    .map_err(|e| DataNestError::Database(e.to_string()))?;
            }
        }
        let _ = params![];
    }
    tx.commit()
        .map_err(|e| DataNestError::Database(e.to_string()))?;
    Ok(file_len(destination))
}

impl ExportWriter for SqliteWriter {
    fn format(&self) -> DataFormat {
        DataFormat::Sqlite
    }

    fn write(
        &self,
        destination: &Path,
        table: &ExportTable,
        options: &ExportOptions,
    ) -> Result<u64> {
        write_sqlite_database(destination, std::slice::from_ref(table), options)
    }
}
