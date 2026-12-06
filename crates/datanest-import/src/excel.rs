use crate::common::*;
use calamine::{open_workbook_auto, Data, DataType as _, Range, Reader};
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::{DatasetHeader, ImportReader, ReadOutcome, RowSink};
use datanest_core::Result;
use std::path::Path;

pub struct ExcelReader {
    format: DataFormat,
}

impl ExcelReader {
    pub fn new(format: DataFormat) -> Self {
        Self { format }
    }
}

fn cell_text(cell: &Data) -> Option<String> {
    match cell {
        Data::Empty => None,
        Data::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        }
        Data::Float(f) => Some(format_float(*f)),
        Data::Int(i) => Some(i.to_string()),
        Data::Bool(b) => Some(b.to_string()),
        Data::DateTime(dt) => dt.as_datetime().map(|d| {
            if d.time() == chrono::NaiveTime::default() {
                d.format("%Y-%m-%d").to_string()
            } else {
                d.format("%Y-%m-%dT%H:%M:%S").to_string()
            }
        }),
        Data::DateTimeIso(s) => Some(s.clone()),
        Data::DurationIso(s) => Some(s.clone()),
        Data::Error(_) => None,
    }
}

fn format_float(f: f64) -> String {
    if f == f.trunc() && f.abs() < 1e15 {
        format!("{}", f as i64)
    } else {
        let s = format!("{f}");
        s
    }
}

fn range_rows(range: &Range<Data>) -> (usize, usize, Vec<Vec<Option<String>>>) {
    // Range start in calamine is (row, col) of the top-left used cell.
    // Full sheet contents are materialised by calamine itself; we convert
    // row by row and never hold more than the range calamine returned.
    let width = range.width() as usize;
    let mut rows = Vec::with_capacity(range.height());
    for row in range.rows() {
        let mut r: Vec<Option<String>> = row.iter().map(cell_text).collect();
        r.resize(width, None);
        rows.push(r);
    }
    (range.height(), range.width(), rows)
}

impl ImportReader for ExcelReader {
    fn format(&self) -> DataFormat {
        self.format
    }

    fn analyze(&self, path: &Path, options: &ImportOptions) -> Result<FileAnalysis> {
        let mut a = base_analysis(path, self.format);
        a.encoding = Some("binary".into());
        let mut wb = match open_workbook_auto(path) {
            Ok(w) => w,
            Err(e) => {
                a.can_import = false;
                a.error = Some(e.to_string());
                return Ok(a);
            }
        };
        let names = wb.sheet_names().to_vec();
        let mut total_rows = 0u64;
        let mut total_cols = 0u64;
        for name in &names {
            let range = match wb.worksheet_range(name) {
                Ok(r) => r,
                Err(e) => {
                    a.warnings.push(format!("{name}: {e}"));
                    continue;
                }
            };
            let (h, w, rows) = range_rows(&range);
            let header = detect_header(&rows[..rows.len().min(2)], options.csv.header_mode);
            let sample: Vec<Vec<String>> = rows
                .iter()
                .skip(if header { 1 } else { 0 })
                .take(5)
                .map(|r| r.iter().map(|c| c.clone().unwrap_or_default()).collect())
                .collect();
            total_rows += h as u64;
            total_cols = total_cols.max(w as u64);
            a.sheets.push(SheetAnalysis {
                name: name.clone(),
                selector: name.clone(),
                rows: h as u64,
                columns: w as u64,
                has_headers: header,
                sample_rows: sample,
            });
        }
        a.total_rows = total_rows;
        a.total_columns = total_cols;
        a.can_import = !a.sheets.is_empty();
        if !a.can_import {
            a.error = Some("workbook contains no readable worksheets".into());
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
        let mut wb = open_workbook_auto(path).map_err(|e| datanest_core::DataNestError::Parse {
            path: path.to_string_lossy().to_string(),
            message: e.to_string(),
        })?;
        let sheets: Vec<String> = match &item.selector {
            Some(sel) if !sel.is_empty() => vec![sel.clone()],
            _ => wb.sheet_names().to_vec(),
        };
        let mut total_records = 0i64;
        let mut total_skipped = 0i64;
        let mut warnings = Vec::new();
        // RowSink supports only one active dataset at a time; when reading
        // several sheets in one call we begin/end per sheet. The import
        // service normally passes one sheet per item.
        for sheet in &sheets {
            let range = match wb.worksheet_range(sheet) {
                Ok(r) => r,
                Err(e) => {
                    warnings.push(format!("{sheet}: {e}"));
                    continue;
                }
            };
            let (_h, w, rows) = range_rows(&range);
            let width = w as usize;
            let start_row = range.start().map(|(r, _)| r).unwrap_or(0);
            if rows.is_empty() || width == 0 {
                warnings.push(format!("{sheet}: empty worksheet"));
                continue;
            }
            let header = detect_header(&rows[..rows.len().min(2)], options.csv.header_mode);
            let labels: Vec<String> = if header {
                rows[0]
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        c.clone()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| format!("Column {}", i + 1))
                    })
                    .collect()
            } else {
                (0..width).map(|i| format!("Column {}", i + 1)).collect()
            };
            let data_rows: Vec<&Vec<Option<String>>> = if header {
                rows.iter().skip(1).collect()
            } else {
                rows.iter().collect()
            };
            let mut sampled: Vec<Vec<Option<String>>> = vec![Vec::new(); width];
            for r in data_rows.iter().take(200) {
                for (i, v) in r.iter().enumerate() {
                    if i < width {
                        sampled[i].push(v.clone());
                    }
                }
            }
            let fields = make_field_headers(&labels, &sampled, options.type_detection);
            sink.begin_dataset(DatasetHeader {
                name: sheet.clone(),
                kind: DatasetKind::Worksheet,
                selector: Some(sheet.clone()),
                fields,
                source_encoding: Some("binary".into()),
                source_delimiter: None,
                has_header: header,
            })?;
            let mut skipped = 0i64;
            let mut records = 0i64;
            for (idx, row) in data_rows.iter().enumerate() {
                let all_empty = row.iter().all(|c| c.is_none());
                if all_empty && options.csv.empty_policy == EmptyPolicy::SkipRows {
                    skipped += 1;
                    continue;
                }
                let sheet_row = if header {
                    start_row + idx as u32 + 1
                } else {
                    start_row + idx as u32
                };
                sink.push_row_at((*row).clone(), Some(sheet_row as i64))?;
                records += 1;
            }
            let outcome = sink.end_dataset()?;
            total_records += outcome.records.max(records);
            total_skipped += outcome.skipped.max(skipped);
        }
        Ok(ReadOutcome {
            records: total_records,
            skipped: total_skipped,
            warnings,
        })
    }
}
