use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::{DatasetHeader, ImportReader, ReadOutcome, RowSink};
use datanest_core::Result;
use std::io::{Cursor, Read};
use std::path::Path;

pub struct DelimitedReader {
    format: DataFormat,
}

impl DelimitedReader {
    pub fn new(format: DataFormat) -> Self {
        Self { format }
    }
    fn format_hint(&self) -> Option<char> {
        match self.format {
            DataFormat::Tsv => Some('\t'),
            DataFormat::Csv => Some(','),
            _ => None,
        }
    }
}

struct Resolved {
    encoding: String,
    delimiter: u8,
    header_detected: bool,
    labels: Vec<String>,
    width: usize,
    sample_rows: Vec<Vec<Option<String>>>,
    total_rows: u64,
}

fn clear_analysis(path: &Path, format: DataFormat, msg: String) -> FileAnalysis {
    let mut a = base_analysis(path, format);
    a.can_import = false;
    a.error = Some(msg);
    a
}

impl DelimitedReader {
    fn resolve_for_sample(
        &self,
        path: &Path,
        options: &ImportOptions,
        sample_limit: usize,
    ) -> std::result::Result<(Resolved, Vec<Vec<Option<String>>>), String> {
        let sample = read_sample(path, 256 * 1024).map_err(|e| e.to_string())?;
        let encoding = options
            .csv
            .encoding
            .clone()
            .unwrap_or_else(|| detect_encoding(&sample));
        let sample_text = if is_utf8_family(&encoding) {
            String::from_utf8_lossy(strip_bom(&sample)).into_owned()
        } else {
            decode_bytes(&sample, &encoding)
        };
        let delimiter = delimiter_from_option(options.csv.delimiter.as_deref(), self.format_hint())
            .unwrap_or_else(|| detect_delimiter(&sample_text));

        let mut rdr = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .flexible(true)
            .has_headers(false)
            .trim(csv::Trim::None)
            .from_reader(Cursor::new(sample_text.as_bytes()));
        let mut rows: Vec<Vec<Option<String>>> = Vec::new();
        for rec in rdr.records() {
            match rec {
                Ok(r) => {
                    rows.push(
                        r.iter()
                            .map(|c| normalize_cell(c, options.csv.trim_whitespace))
                            .collect(),
                    );
                    if rows.len() >= sample_limit {
                        break;
                    }
                }
                Err(e) => return Err(e.to_string()),
            }
        }
        let width = rows.iter().map(|r| r.len()).max().unwrap_or(0);
        for r in rows.iter_mut() {
            r.resize(width, None);
        }
        let header_detected = detect_header(&rows, options.csv.header_mode);
        let labels: Vec<String> = if header_detected && !rows.is_empty() {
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
        let preview: Vec<Vec<Option<String>>> = if header_detected {
            rows.iter().skip(1).take(10).cloned().collect()
        } else {
            rows.iter().take(10).cloned().collect()
        };
        Ok((
            Resolved {
                encoding: encoding.clone(),
                delimiter,
                header_detected,
                labels,
                width,
                sample_rows: preview,
                total_rows: 0,
            },
            rows,
        ))
    }

    fn count_rows(&self, text: &str, delimiter: u8) -> u64 {
        let mut rdr = csv::ReaderBuilder::new()
            .delimiter(delimiter)
            .flexible(true)
            .has_headers(false)
            .from_reader(Cursor::new(text.as_bytes()));
        let mut n = 0u64;
        for rec in rdr.records() {
            if rec.is_ok() {
                n += 1;
            }
        }
        n
    }

    fn open_reader<'a>(
        &self,
        path: &Path,
        encoding: &str,
        delimiter: u8,
        owned_text: &'a mut Option<String>,
    ) -> Result<csv::Reader<Box<dyn Read + 'a>>> {
        if is_utf8_family(encoding) {
            let f = std::fs::File::open(path)?;
            let boxed: Box<dyn Read> = Box::new(StripBom::new(f));
            Ok(csv::ReaderBuilder::new()
                .delimiter(delimiter)
                .flexible(true)
                .has_headers(false)
                .from_reader(boxed))
        } else {
            // Non-UTF-8 encodings are decoded to text first. This is the one
            // delimited path that materialises the file; UTF-8 (the common
            // case) streams directly from disk above.
            let bytes = std::fs::read(path)?;
            let text = decode_bytes(&bytes, encoding);
            *owned_text = Some(text);
            let bytes2: Vec<u8> = owned_text.as_ref().unwrap().as_bytes().to_vec();
            Ok(csv::ReaderBuilder::new()
                .delimiter(delimiter)
                .flexible(true)
                .has_headers(false)
                .from_reader(Box::new(Cursor::new(bytes2)) as Box<dyn Read>))
        }
    }
}

impl ImportReader for DelimitedReader {
    fn format(&self) -> DataFormat {
        self.format
    }

    fn analyze(&self, path: &Path, options: &ImportOptions) -> Result<FileAnalysis> {
        let fmt = DataFormat::from_path(path).let_or(self.format);
        let resolved = match self.resolve_for_sample(path, options, 200) {
            Ok((r, _)) => r,
            Err(e) => return Ok(clear_analysis(path, fmt, e)),
        };
        let mut a = base_analysis(path, fmt);
        a.encoding = Some(resolved.encoding.clone());
        a.delimiter = Some(delimiter_label(resolved.delimiter));
        a.header_detected = resolved.header_detected;
        a.total_columns = resolved.width as u64;
        // Cheap approximate row count from the sample text is avoided; count
        // lines of the whole file only for reasonably sized files by using
        // the resolved sample when the file is big we still count via the
        // streaming reader in read(). Use a line count via BufReader.
        a.total_rows = count_lines(path);
        a.sample_rows = resolved
            .sample_rows
            .iter()
            .map(|r| r.iter().map(|c| c.clone().unwrap_or_default()).collect())
            .collect();
        a.sheets = vec![SheetAnalysis {
            name: file_stem(path),
            selector: file_stem(path),
            rows: a.total_rows,
            columns: a.total_columns,
            has_headers: resolved.header_detected,
            sample_rows: a.sample_rows.clone(),
        }];
        a.can_import = resolved.width > 0;
        if !a.can_import {
            a.error = Some("file appears to be empty".into());
        }
        Ok(a)
    }

    fn read(
        &self,
        path: &Path,
        _item: &ImportItem,
        options: &ImportOptions,
        sink: &mut dyn RowSink,
    ) -> Result<ReadOutcome> {
        let (resolved, _sample) = self
            .resolve_for_sample(path, options, 200)
            .map_err(datanest_core::DataNestError::Other)?;
        let mut owned: Option<String> = None;
        let mut reader =
            self.open_reader(path, &resolved.encoding, resolved.delimiter, &mut owned)?;

        // Peek at the first two records to decide headers deterministically.
        let mut iter = reader.records();
        let first = iter
            .next()
            .transpose()
            .map_err(|e| datanest_core::DataNestError::Other(e.to_string()))?;
        let second = iter
            .next()
            .transpose()
            .map_err(|e| datanest_core::DataNestError::Other(e.to_string()))?;
        let mut peeked: std::collections::VecDeque<
            std::result::Result<csv::StringRecord, csv::Error>,
        > = std::collections::VecDeque::new();
        if let Some(s) = second.clone() {
            peeked.push_back(Ok(s));
        }
        let mut all_rows_iter = peeked.into_iter().chain(iter);

        let first_row: Vec<Option<String>> = match &first {
            Some(r) => r
                .iter()
                .map(|c| normalize_cell(c, options.csv.trim_whitespace))
                .collect(),
            None => Vec::new(),
        };
        let second_row: Vec<Option<String>> = second
            .as_ref()
            .map(|r| {
                r.iter()
                    .map(|c| normalize_cell(c, options.csv.trim_whitespace))
                    .collect()
            })
            .unwrap_or_default();
        let probe = vec![first_row.clone(), second_row.clone()];
        let has_header = detect_header(&probe, options.csv.header_mode);

        let width = resolved.width.max(first_row.len()).max(if has_header {
            resolved.labels.len()
        } else {
            first_row.len()
        });
        let labels: Vec<String> = if has_header {
            let mut l = first_row
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    c.clone()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| format!("Column {}", i + 1))
                })
                .collect::<Vec<_>>();
            while l.len() < width {
                l.push(format!("Column {}", l.len() + 1));
            }
            l
        } else {
            (0..width).map(|i| format!("Column {}", i + 1)).collect()
        };

        // Sample columns for type inference: reuse the first 200 rows probe
        // is limited; infer from labels sample via resolve output is fine.
        let sampled_cols = transpose_sample(&_sample_rows_as_options(&resolved), width);
        let fields = make_field_headers(&labels, &sampled_cols, options.type_detection);

        sink.begin_dataset(DatasetHeader {
            name: file_stem(path),
            kind: DatasetKind::Table,
            selector: Some(file_stem(path)),
            fields,
            source_encoding: Some(resolved.encoding.clone()),
            source_delimiter: Some(delimiter_label(resolved.delimiter)),
            has_header,
        })?;

        let mut records = 0i64;
        let mut skipped = 0i64;
        let mut warnings = Vec::new();

        let mut handle_row = |row: Vec<Option<String>>,
                              data_index: i64,
                              records: &mut i64,
                              skipped: &mut i64,
                              sink: &mut dyn RowSink|
         -> Result<()> {
            let mut r = row;
            r.resize(width, None);
            let all_empty = r.iter().all(|c| c.is_none());
            if all_empty && options.csv.empty_policy == EmptyPolicy::SkipRows {
                *skipped += 1;
                return Ok(());
            }
            sink.push_row_at(r, Some(data_index))?;
            *records += 1;
            Ok(())
        };

        let mut data_index: i64 = 0;
        if has_header {
            // first row consumed as header; data index counts data rows.
            // The physical line of data row n is header line + n.
            for rec in &mut all_rows_iter {
                let rec = match rec {
                    Ok(r) => r,
                    Err(e) => {
                        warnings.push(e.to_string());
                        continue;
                    }
                };
                let row: Vec<Option<String>> = rec
                    .iter()
                    .map(|c| normalize_cell(c, options.csv.trim_whitespace))
                    .collect();
                handle_row(row, data_index, &mut records, &mut skipped, sink)?;
                data_index += 1;
            }
        } else {
            if first.is_some() {
                handle_row(first_row, 0, &mut records, &mut skipped, sink)?;
                data_index = 1;
            }
            for rec in &mut all_rows_iter {
                let rec = match rec {
                    Ok(r) => r,
                    Err(e) => {
                        warnings.push(e.to_string());
                        continue;
                    }
                };
                let row: Vec<Option<String>> = rec
                    .iter()
                    .map(|c| normalize_cell(c, options.csv.trim_whitespace))
                    .collect();
                handle_row(row, data_index, &mut records, &mut skipped, sink)?;
                data_index += 1;
            }
        }

        let mut outcome = sink.end_dataset()?;
        outcome.records = records;
        outcome.skipped = skipped;
        outcome.warnings.extend(warnings);
        Ok(outcome)
    }
}

fn _sample_rows_as_options(r: &Resolved) -> Vec<Vec<Option<String>>> {
    r.sample_rows.clone()
}

fn count_lines(path: &Path) -> u64 {
    use std::io::BufRead;
    let Ok(f) = std::fs::File::open(path) else {
        return 0;
    };
    let mut reader = std::io::BufReader::new(f);
    let mut n = 0u64;
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => n += 1,
            Err(_) => break,
        }
    }
    n
}

trait LetOr {
    fn let_or(self, other: DataFormat) -> DataFormat;
}
impl LetOr for DataFormat {
    fn let_or(self, other: DataFormat) -> DataFormat {
        if self == DataFormat::Unknown {
            other
        } else {
            self
        }
    }
}
