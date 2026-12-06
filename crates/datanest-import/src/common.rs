use datanest_core::model::*;
use datanest_core::ports::FieldHeader;
use datanest_core::text::classify_value;
use datanest_core::{DataNestError, Result};
use encoding_rs::Encoding;
use std::io::Read;
use std::path::Path;

pub fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

pub fn modified_iso(path: &Path) -> Option<String> {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| {
            let dt: chrono::DateTime<chrono::Utc> = t.into();
            dt.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        })
}

pub fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("dataset")
        .to_string()
}

pub fn read_sample(path: &Path, max: usize) -> Result<Vec<u8>> {
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; max];
    let mut n = 0;
    while n < max {
        let read = f.read(&mut buf[n..])?;
        if read == 0 {
            break;
        }
        n += read;
    }
    buf.truncate(n);
    Ok(buf)
}

/// Strip a UTF-8 BOM if present.
pub fn strip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)
}

pub fn encoding_for_label(label: &str) -> &'static Encoding {
    match label.trim().to_ascii_lowercase().as_str() {
        "utf-8" | "utf8" => encoding_rs::UTF_8,
        "utf-8-bom" => encoding_rs::UTF_8,
        "utf-16le" | "utf-16" => encoding_rs::UTF_16LE,
        "utf-16be" => encoding_rs::UTF_16BE,
        "windows-1256" | "cp1256" | "arabic" => {
            encoding_rs::Encoding::for_label(b"windows-1256").unwrap_or(encoding_rs::WINDOWS_1252)
        }
        "windows-1252" | "cp1252" | "latin1" => encoding_rs::WINDOWS_1252,
        other => encoding_rs::Encoding::for_label(other.as_bytes()).unwrap_or(encoding_rs::UTF_8),
    }
}

/// Detect encoding from a sample: BOM wins, otherwise valid UTF-8, otherwise
/// Windows-1256 (the Arabic Windows code page) which also decodes plain
/// Latin text correctly.
pub fn detect_encoding(sample: &[u8]) -> String {
    if sample.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return "utf-8-bom".into();
    }
    if sample.starts_with(&[0xFF, 0xFE]) {
        return "utf-16le".into();
    }
    if sample.starts_with(&[0xFE, 0xFF]) {
        return "utf-16be".into();
    }
    match std::str::from_utf8(sample) {
        Ok(_) => "utf-8".into(),
        Err(_) => {
            // A truncated multi-byte char at the very end of the sample is
            // not evidence against UTF-8.
            let e = std::str::from_utf8(sample).unwrap_err();
            if e.error_len().is_none() && e.valid_up_to() > sample.len().saturating_sub(4) {
                "utf-8".into()
            } else {
                "windows-1256".into()
            }
        }
    }
}

pub fn decode_bytes(bytes: &[u8], encoding_label: &str) -> String {
    let enc = encoding_for_label(encoding_label);
    let (text, _, _) = enc.decode(bytes);
    text.into_owned()
}

pub fn is_utf8_family(label: &str) -> bool {
    label.starts_with("utf-8")
}

pub fn delimiter_from_option(opt: Option<&str>, format_hint: Option<char>) -> Option<u8> {
    if let Some(d) = opt {
        return match d {
            "," | "comma" | "csv" => Some(b','),
            ";" | "semicolon" => Some(b';'),
            "\t" | "tab" | "tsv" => Some(b'\t'),
            "|" | "pipe" => Some(b'|'),
            other if other.len() == 1 => other.as_bytes().first().copied(),
            _ => None,
        };
    }
    format_hint.map(|c| c as u8)
}

/// Guess a delimiter from the first lines: candidate with the most
/// occurrences outside quotes, requiring a reasonably consistent count.
pub fn detect_delimiter(text: &str) -> u8 {
    let candidates = [b',', b';', b'\t', b'|'];
    let mut scores = [0usize; 4];
    let mut lines_seen = 0usize;
    for line in text.lines().filter(|l| !l.trim().is_empty()).take(8) {
        lines_seen += 1;
        let mut in_quotes = false;
        for b in line.bytes() {
            if b == b'"' {
                in_quotes = !in_quotes;
            } else if !in_quotes {
                if let Some(i) = candidates.iter().position(|c| *c == b) {
                    scores[i] += 1;
                }
            }
        }
    }
    if lines_seen == 0 {
        return b',';
    }
    let mut best = 0usize;
    let mut best_score = 0usize;
    for (i, s) in scores.iter().enumerate() {
        if *s > best_score {
            best_score = *s;
            best = i;
        }
    }
    if best_score == 0 {
        b','
    } else {
        candidates[best]
    }
}

pub fn delimiter_label(byte: u8) -> String {
    match byte {
        b',' => ",".to_string(),
        b';' => ";".to_string(),
        b'\t' => "\t".to_string(),
        b'|' => "|".to_string(),
        other => (other as char).to_string(),
    }
}

/// Sanitize a label into a stable unique key. Arabic letters are kept;
/// punctuation becomes underscores; duplicates get numeric suffixes.
pub fn unique_keys(labels: &[String]) -> Vec<String> {
    let mut used = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(labels.len());
    for (i, label) in labels.iter().enumerate() {
        let base = sanitize_key(label);
        let base = if base.is_empty() {
            format!("column_{}", i + 1)
        } else {
            base
        };
        let mut key = base.clone();
        let mut n = 2;
        while used.contains(&key) {
            key = format!("{base}_{n}");
            n += 1;
        }
        used.insert(key.clone());
        out.push(key);
    }
    out
}

pub fn sanitize_key(label: &str) -> String {
    let mut out = String::new();
    let mut last_underscore = true;
    for c in label.trim().chars() {
        if c.is_alphanumeric() || c == '_' {
            out.extend(c.to_lowercase());
            last_underscore = c == '_';
        } else if !last_underscore {
            out.push('_');
            last_underscore = true;
        }
    }
    out.trim_matches('_').to_string()
}

pub fn display_label(original: &str, index: usize) -> String {
    let t = original.trim();
    if t.is_empty() {
        format!("Column {}", index + 1)
    } else {
        t.to_string()
    }
}

/// Decide whether the first row is a header row.
pub fn detect_header(rows: &[Vec<Option<String>>], mode: HeaderMode) -> bool {
    match mode {
        HeaderMode::Present => true,
        HeaderMode::Absent => false,
        HeaderMode::Auto => {
            if rows.is_empty() {
                return false;
            }
            let first = &rows[0];
            let non_empty: Vec<&str> = first
                .iter()
                .filter_map(|c| c.as_deref())
                .filter(|c| !c.trim().is_empty())
                .collect();
            if non_empty.is_empty() {
                return false;
            }
            let numeric_in_first = non_empty
                .iter()
                .filter(|c| !matches!(classify_value(Some(c)), ValueType::Text))
                .count();
            let first_numeric_ratio = numeric_in_first as f64 / non_empty.len() as f64;
            if first_numeric_ratio > 0.4 {
                return false;
            }
            if rows.len() < 2 {
                // Single row: treat text-only rows as a header only when
                // there is nothing else to inspect. Safer to keep the data.
                return false;
            }
            let second = &rows[1];
            let second_non_empty: Vec<&str> = second
                .iter()
                .filter_map(|c| c.as_deref())
                .filter(|c| !c.trim().is_empty())
                .collect();
            if second_non_empty.is_empty() {
                return true;
            }
            let numeric_in_second = second_non_empty
                .iter()
                .filter(|c| !matches!(classify_value(Some(c)), ValueType::Text))
                .count();
            let second_numeric_ratio = numeric_in_second as f64 / second_non_empty.len() as f64;
            second_numeric_ratio > first_numeric_ratio || first_numeric_ratio == 0.0
        }
    }
}

/// Infer a column type from sampled values.
pub fn infer_column_type(values: &[Option<String>]) -> ValueType {
    let mut counts: std::collections::HashMap<&'static str, usize> =
        std::collections::HashMap::new();
    let mut total = 0usize;
    for v in values {
        let t = classify_value(v.as_deref());
        if t != ValueType::Null {
            total += 1;
            *counts.entry(t.as_str()).or_insert(0) += 1;
        }
    }
    if total == 0 {
        return ValueType::Text;
    }
    let (best, count) = counts
        .iter()
        .max_by_key(|(_, c)| *c)
        .map(|(k, c)| (*k, *c))
        .unwrap_or(("text", 0));
    if count * 100 / total >= 90 {
        ValueType::from_str_lossy(best)
    } else {
        ValueType::Text
    }
}

pub fn make_field_headers(
    labels: &[String],
    sampled_columns: &[Vec<Option<String>>],
    detect_types: bool,
) -> Vec<FieldHeader> {
    let keys = unique_keys(labels);
    labels
        .iter()
        .enumerate()
        .map(|(i, label)| FieldHeader {
            key: keys[i].clone(),
            label: display_label(label, i),
            value_type: if detect_types {
                sampled_columns
                    .get(i)
                    .map(|col| infer_column_type(col))
                    .unwrap_or(ValueType::Text)
            } else {
                ValueType::Text
            },
        })
        .collect()
}

/// Field headers when the caller already knows stable keys (e.g. vCard
/// property names). Keys are preserved verbatim (only de-duplicated), so
/// write-back adapters can map fields back to the source representation.
pub fn make_field_headers_with_keys(
    pairs: &[(String, String)],
    sampled_columns: &[Vec<Option<String>>],
    detect_types: bool,
) -> Vec<FieldHeader> {
    let mut used = std::collections::HashSet::new();
    pairs
        .iter()
        .enumerate()
        .map(|(i, (key, label))| {
            let mut k = key.clone();
            let base = k.clone();
            let mut n = 2;
            while used.contains(&k) {
                k = format!("{base}_{n}");
                n += 1;
            }
            used.insert(k.clone());
            FieldHeader {
                key: k,
                label: label.clone(),
                value_type: if detect_types {
                    sampled_columns
                        .get(i)
                        .map(|col| infer_column_type(col))
                        .unwrap_or(ValueType::Text)
                } else {
                    ValueType::Text
                },
            }
        })
        .collect()
}

pub fn transpose_sample(rows: &[Vec<Option<String>>], width: usize) -> Vec<Vec<Option<String>>> {
    let mut cols: Vec<Vec<Option<String>>> = vec![Vec::new(); width];
    for row in rows {
        for i in 0..width {
            cols[i].push(row.get(i).cloned().flatten());
        }
    }
    cols
}

pub fn normalize_cell(raw: &str, trim: bool) -> Option<String> {
    let t = if trim { raw.trim() } else { raw };
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

pub fn base_analysis(path: &Path, format: datanest_core::DataFormat) -> FileAnalysis {
    FileAnalysis {
        path: path.to_string_lossy().to_string(),
        file_name: path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file")
            .to_string(),
        format,
        size_bytes: file_size(path),
        encoding: None,
        delimiter: None,
        header_detected: false,
        sheets: vec![],
        json_paths: vec![],
        xml_record_nodes: vec![],
        sample_rows: vec![],
        total_rows: 0,
        total_columns: 0,
        warnings: vec![],
        can_import: false,
        error: None,
    }
}

pub fn invalid(msg: impl Into<String>) -> DataNestError {
    DataNestError::InvalidInput(msg.into())
}

/// Read-only file wrapper that strips a UTF-8 BOM.
pub struct StripBom<R: Read> {
    inner: R,
    checked: bool,
    buffer: Vec<u8>,
    pos: usize,
}

impl<R: Read> StripBom<R> {
    pub fn new(inner: R) -> Self {
        Self {
            inner,
            checked: false,
            buffer: Vec::new(),
            pos: 0,
        }
    }
}

impl<R: Read> Read for StripBom<R> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if !self.checked {
            self.checked = true;
            let mut prefix = [0u8; 3];
            let mut n = 0;
            while n < 3 {
                match self.inner.read(&mut prefix[n..3]) {
                    Ok(0) => break,
                    Ok(k) => n += k,
                    Err(e) => return Err(e),
                }
            }
            if n == 3 && prefix == [0xEF, 0xBB, 0xBF] {
                // BOM consumed.
            } else {
                self.buffer.extend_from_slice(&prefix[..n]);
            }
        }
        if self.pos < self.buffer.len() {
            let avail = &self.buffer[self.pos..];
            let take = avail.len().min(out.len());
            out[..take].copy_from_slice(&avail[..take]);
            self.pos += take;
            if self.pos >= self.buffer.len() {
                self.buffer.clear();
                self.pos = 0;
            }
            return Ok(take);
        }
        self.inner.read(out)
    }
}
