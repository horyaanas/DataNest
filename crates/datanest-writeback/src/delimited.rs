use crate::common::*;
use datanest_core::format::DataFormat;
use datanest_core::model::*;
use datanest_core::ports::SourceWriter;
use datanest_core::{DataNestError, Result};
use std::io::{Cursor, Write};
use std::path::Path;

pub struct DelimitedWriter {
    format: DataFormat,
}

impl DelimitedWriter {
    pub fn new(format: DataFormat) -> Self {
        Self { format }
    }
}

fn parse_all(text: &str, delimiter: u8) -> Result<Vec<Vec<String>>> {
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .flexible(true)
        .has_headers(false)
        .from_reader(Cursor::new(text.as_bytes()));
    let mut rows = Vec::new();
    for rec in rdr.records() {
        let rec = rec.map_err(|e| DataNestError::Other(e.to_string()))?;
        rows.push(rec.iter().map(|s| s.to_string()).collect());
    }
    Ok(rows)
}

fn render(rows: &[Vec<String>], delimiter: u8, has_header: bool) -> Vec<u8> {
    let mut buf: Vec<u8> = Vec::new();
    {
        let mut wtr = csv::WriterBuilder::new()
            .delimiter(delimiter)
            .has_headers(has_header)
            .from_writer(Cursor::new(&mut buf));
        for row in rows {
            let _ = wtr.write_record(row.iter());
        }
        let _ = wtr.flush();
    }
    buf
}

fn column_index(request: &SourceWriteRequest, header: Option<&[String]>) -> Result<usize> {
    if let Some(headers) = header {
        if let Some(pos) = headers.iter().position(|h| h == &request.field_label) {
            return Ok(pos);
        }
        if let Some(pos) = headers.iter().position(|h| h == &request.field_key) {
            return Ok(pos);
        }
    }
    if let Some(pos) = request
        .headers
        .iter()
        .position(|h| h == &request.field_label)
    {
        return Ok(pos);
    }
    if let Some(rest) = request.field_key.strip_prefix("column_") {
        if let Ok(n) = rest.parse::<usize>() {
            return Ok(n.saturating_sub(1));
        }
    }
    if let Some(pos) = request.headers.iter().position(|h| h == &request.field_key) {
        return Ok(pos);
    }
    Err(DataNestError::NotFound(format!(
        "column {} in source headers",
        request.field_label
    )))
}

impl SourceWriter for DelimitedWriter {
    fn format(&self) -> DataFormat {
        self.format
    }

    fn check(
        &self,
        path: &Path,
        stored_hash: Option<&str>,
        can_write: bool,
    ) -> Result<SourceCheck> {
        Ok(source_check(path, stored_hash, can_write, None))
    }

    fn write_record(&self, request: &SourceWriteRequest) -> Result<WriteOutcome> {
        let source = Path::new(&request.source_path);
        let delimiter = delimiter_byte(request.delimiter.as_deref()).max(1);
        let delimiter = if request.delimiter.is_none() && self.format == DataFormat::Tsv {
            b'\t'
        } else {
            delimiter
        };
        let bytes = std::fs::read(source)?;
        let text = decode(&bytes, request.encoding.as_deref());
        let mut rows = parse_all(&text, delimiter)?;
        if rows.is_empty() {
            return Err(DataNestError::InvalidInput("source file is empty".into()));
        }
        let has_header = request.has_header;
        let header: Option<Vec<String>> = if has_header {
            rows.first().cloned()
        } else {
            None
        };
        let col = column_index(request, header.as_deref())?;
        let data_start = if has_header { 1 } else { 0 };
        let data_index = request
            .source_row
            .ok_or_else(|| DataNestError::InvalidInput("record has no source row".into()))?
            .max(0) as usize;
        let row_idx = data_start + data_index;
        if row_idx >= rows.len() {
            return Err(DataNestError::Other(format!(
                "data row {data_index} is out of range ({} data rows)",
                rows.len().saturating_sub(data_start)
            )));
        }
        if col >= rows[row_idx].len() {
            rows[row_idx].resize(col + 1, String::new());
        }
        let new_value = request.value.clone().unwrap_or_default();
        rows[row_idx][col] = new_value.clone();
        let expected_rows = rows.len();

        let session = WriteSession::begin(
            source,
            request.expected_hash.as_deref(),
            Path::new(&request.backup_dir),
        )?;
        let rendered = render(&rows, delimiter, has_header);
        std::fs::write(
            session.tmp_path(),
            encode(
                &String::from_utf8_lossy(&rendered),
                request.encoding.as_deref(),
            ),
        )?;
        session.commit(&|tmp| {
            let b = std::fs::read(tmp)?;
            let t = decode(&b, request.encoding.as_deref());
            let check = parse_all(&t, delimiter)?;
            if check.len() != expected_rows {
                return Err(DataNestError::Other(format!(
                    "validation failed: row count changed ({} -> {})",
                    expected_rows,
                    check.len()
                )));
            }
            if check[row_idx].get(col).map(|s| s.as_str()) != Some(new_value.as_str()) {
                return Err(DataNestError::Other(
                    "validation failed: written value does not match".into(),
                ));
            }
            Ok(())
        })
    }
}
