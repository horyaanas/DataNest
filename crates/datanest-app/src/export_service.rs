use crate::DataNestApp;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::ExportWriter;
use datanest_core::{DataNestError, Result};
use std::path::{Path, PathBuf};
use std::time::Instant;

impl DataNestApp {
    pub fn export(&self, request: &ExportRequest) -> Result<ExportResult> {
        let started = Instant::now();
        let options = &request.options;
        let format = options.format;
        if !format.exportable() {
            return Err(DataNestError::UnsupportedFormat(format!(
                "{} export is not supported in this build",
                format.label()
            )));
        }
        // Materialise tables for the requested scope.
        let mut tables: Vec<ExportTable> = Vec::new();
        if !request.record_ids.is_empty() {
            tables = self.storage.load_records_table(&request.record_ids)?;
        } else {
            for ds in &request.dataset_ids {
                tables.push(self.storage.load_export_table(ds, &request.fields)?);
            }
        }
        if tables.is_empty() {
            return Err(DataNestError::InvalidInput(
                "nothing to export: no datasets or records selected".into(),
            ));
        }
        let total_rows: i64 = tables.iter().map(|t| t.rows.len() as i64).sum();

        let destination = PathBuf::from(&options.destination);
        let outputs = plan_outputs(&tables, options, &destination);

        let mut paths: Vec<String> = Vec::new();
        let mut warnings: Vec<String> = Vec::new();
        let mut bytes: u64 = 0;

        for (out_path, out_tables) in &outputs {
            if let Some(parent) = out_path.parent() {
                if !parent.as_os_str().is_empty() {
                    std::fs::create_dir_all(parent)?;
                }
            }
            let size = match format {
                DataFormat::Xlsx => {
                    datanest_export::xlsx::write_workbook(out_path, out_tables, options)?
                }
                DataFormat::Ods => {
                    datanest_export::ods::write_ods_workbook(out_path, out_tables, options)?
                }
                DataFormat::Sqlite => {
                    datanest_export::sqlite::write_sqlite_database(out_path, out_tables, options)?
                }
                _ => {
                    let writer = datanest_export::writer_for(format)?;
                    // Single-file delimited/JSON-like formats receive one
                    // merged table; per-table files arrive here one by one.
                    let merged = merge_tables(out_tables);
                    writer.write(out_path, &merged, options)?
                }
            };
            bytes += size;
            paths.push(out_path.to_string_lossy().to_string());
        }
        if outputs.len() > 1 {
            warnings.push(format!("exported to {} files", outputs.len()));
        }

        let result = ExportResult {
            paths: paths.clone(),
            rows: total_rows,
            bytes,
            duration_ms: started.elapsed().as_millis() as u64,
            warnings,
        };
        let _ = self.storage.log_export(
            format.key(),
            &paths.join("; "),
            total_rows,
            "completed",
            None,
        );
        let _ = self.storage.record_operation(
            "export",
            &format!("Exported {} record(s) to {}", total_rows, format.label()),
            None,
            request.dataset_ids.first().map(|s| s.as_str()),
            None,
            "success",
            Some(&paths.join("; ")),
        );
        Ok(result)
    }
}

fn fields_equal(a: &ExportTable, b: &ExportTable) -> bool {
    a.fields.len() == b.fields.len()
        && a.fields
            .iter()
            .zip(b.fields.iter())
            .all(|(x, y)| x.key == y.key && x.label == y.label)
}

fn merge_tables(tables: &[ExportTable]) -> ExportTable {
    if tables.len() == 1 {
        return tables[0].clone();
    }
    let first_same = tables.iter().all(|t| fields_equal(&tables[0], t));
    if first_same {
        let mut rows = Vec::new();
        for t in tables {
            rows.extend(t.rows.iter().cloned());
        }
        ExportTable {
            name: tables[0].name.clone(),
            source_name: tables[0].source_name.clone(),
            fields: tables[0].fields.clone(),
            rows,
        }
    } else {
        // Different shapes cannot merge into one delimited/JSON file; the
        // planner already split these into per-table outputs, so this is a
        // defensive fallback that keeps the first table's shape.
        tables[0].clone()
    }
}

/// Decide output files: workbook formats get one file with many sheets;
/// row splitting and differing shapes produce multiple files.
fn plan_outputs(
    tables: &[ExportTable],
    options: &ExportOptions,
    destination: &Path,
) -> Vec<(PathBuf, Vec<ExportTable>)> {
    let format = options.format;
    let ext = format.extension();
    let split = options.split_rows.filter(|n| *n > 0).map(|n| n as usize);
    let dest_is_dir = destination.is_dir()
        || (destination.file_name().is_none())
        || destination
            .extension()
            .map(|e| e.to_string_lossy().eq_ignore_ascii_case(ext))
            .unwrap_or(false)
            == false
            && !destination.extension().is_some();

    let stem_of = |p: &Path| -> String {
        p.file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "export".to_string())
    };

    let base_dir: PathBuf = if dest_is_dir {
        destination.to_path_buf()
    } else {
        destination
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."))
    };
    let base_stem = if dest_is_dir {
        "datanest-export".to_string()
    } else {
        stem_of(destination)
    };

    let workbook_like = matches!(
        format,
        DataFormat::Xlsx | DataFormat::Ods | DataFormat::Sqlite
    );

    if workbook_like && split.is_none() {
        let path = if dest_is_dir {
            base_dir.join(format!("{}.{}", base_stem, ext))
        } else {
            destination.to_path_buf()
        };
        return vec![(path, tables.to_vec())];
    }

    // Chunk each table by split_rows, then group chunks either into one
    // workbook (multiple sheets) or per-chunk files.
    let mut chunks_per_table: Vec<Vec<ExportTable>> = Vec::new();
    for t in tables {
        match split {
            None => chunks_per_table.push(vec![t.clone()]),
            Some(n) => {
                let mut chunks = Vec::new();
                if t.rows.is_empty() {
                    chunks_per_table.push(vec![t.clone()]);
                    continue;
                }
                for (i, chunk) in t.rows.chunks(n).enumerate() {
                    let mut c = t.clone();
                    c.name = format!("{} ({})", t.name, i + 1);
                    c.rows = chunk.to_vec();
                    chunks.push(c);
                }
                chunks_per_table.push(chunks);
            }
        }
    }

    if workbook_like {
        // One workbook file, every chunk a sheet.
        let all: Vec<ExportTable> = chunks_per_table.into_iter().flatten().collect();
        let path = if dest_is_dir {
            base_dir.join(format!("{}.{}", base_stem, ext))
        } else {
            destination.to_path_buf()
        };
        return vec![(path, all)];
    }

    // Single-shape tables merge into one logical table before chunking.
    let all_same_shape = tables.iter().all(|t| fields_equal(&tables[0], t));
    let logical: Vec<ExportTable> = if all_same_shape {
        vec![merge_tables(tables)]
    } else {
        tables.to_vec()
    };
    let mut logical_chunks: Vec<ExportTable> = Vec::new();
    for t in &logical {
        match split {
            None => logical_chunks.push(t.clone()),
            Some(n) => {
                if t.rows.is_empty() {
                    logical_chunks.push(t.clone());
                } else {
                    for chunk in t.rows.chunks(n) {
                        let mut c = t.clone();
                        c.rows = chunk.to_vec();
                        logical_chunks.push(c);
                    }
                }
            }
        }
    }

    let total_outputs = logical_chunks.len();
    let mut outputs = Vec::new();
    for (i, chunk) in logical_chunks.into_iter().enumerate() {
        let path = if total_outputs == 1 && !dest_is_dir {
            destination.to_path_buf()
        } else if dest_is_dir {
            let name = datanest_export::common::sanitize_sqlite_ident(&chunk.name, "export");
            if total_outputs == 1 {
                base_dir.join(format!("{name}.{ext}"))
            } else {
                base_dir.join(format!("{name}_{:03}.{ext}", i + 1))
            }
        } else {
            base_dir.join(format!("{}_{:03}.{}", base_stem, i + 1, ext))
        };
        outputs.push((path, vec![chunk]));
    }
    outputs
}
